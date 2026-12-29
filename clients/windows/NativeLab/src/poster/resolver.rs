// 仅为短歌手名匹配艺术字，装饰模板同时要求真实封面和对应的曲风语义。
use super::{
    catalog::{
        AccentLinkagePolicy, ArtisticWordmarkId as Id, WordmarkLayout as Layout,
        WordmarkTemplateSpec, ARTISTIC_WORDMARK_CATALOG,
    },
    mood::{
        analyze_title_text, fnv1a64, positive_index, CoverMoodAnalysis, CoverVisualMood as Mood,
        DetailEntityKind, TitleScript, TitleTextProfile,
    },
};

const EXPRESSIVE_MATCH: u8 = 3;

#[derive(Clone, Debug)]
pub struct ResolvedWordmarkPlan {
    pub template: &'static WordmarkTemplateSpec,
    pub text_profile: TitleTextProfile,
    pub accent_linked: bool,
    pub seed_hash: u64,
}

fn artist_profile(title: &str) -> Option<TitleTextProfile> {
    let name = title.trim();
    if name.is_empty()
        || name.chars().count() > 22
        || name.chars().any(char::is_control)
        || matches!(name, "歌手" | "未知" | "未知歌手" | "群星" | "佚名")
    {
        return None;
    }
    let p = analyze_title_text(name);
    let compatible = match p.script {
        // 只有纯汉字使用书刻字面。混排、假名、韩文等交给系统文本引擎整行塑形。
        TitleScript::Cjk => {
            name.chars().count() <= 6
                && name
                    .chars()
                    .all(|c| matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}'))
        }
        TitleScript::Latin => {
            p.word_count <= 4
                && p.visual_length <= 20.5
                && p.words.iter().all(|w| w.len() <= 14)
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " -'&./+".contains(c))
                && !matches!(
                    name.to_ascii_lowercase().as_str(),
                    "unknown" | "unknown artist" | "various artists" | "artist"
                )
                && !p.words.iter().any(|w| {
                    matches!(
                        w.trim_end_matches('.').to_ascii_lowercase().as_str(),
                        "feat" | "featuring" | "ft"
                    )
                })
        }
        TitleScript::Mixed | TitleScript::Other => false,
    };
    compatible.then_some(p)
}

#[derive(Default)]
struct StyleHints {
    electronic: bool,
    heavy: bool,
    punk: bool,
    retro: bool,
    classical: bool,
}

impl StyleHints {
    fn from_text(name: &str, bio: &str) -> Self {
        // 只读展示名称和简介开头，避免把平台 ID、URL 或长篇履历当成曲风。
        let text =
            format!("{name} {}", bio.chars().take(240).collect::<String>()).to_ascii_lowercase();
        let has = |en: &[&str], zh: &[&str]| {
            text.split(|c: char| !c.is_alphabetic())
                .any(|w| en.contains(&w))
                || zh.iter().any(|s| text.contains(s))
        };
        Self {
            electronic: has(
                &[
                    "electronic",
                    "techno",
                    "synthwave",
                    "cyberpunk",
                    "edm",
                    "synthpop",
                ],
                &["电子音乐", "电子乐", "电音", "合成波", "赛博朋克"],
            ),
            heavy: has(
                &["metal", "metalcore", "gothic", "darkwave", "deathcore"],
                &["重金属", "黑金属", "死亡金属", "哥特", "暗潮"],
            ),
            punk: has(
                &["punk", "grunge", "hardcore"],
                &["朋克", "垃圾摇滚", "硬核摇滚"],
            ),
            retro: has(
                &["retro", "vinyl", "disco", "funk", "jazz"],
                &["复古", "黑胶", "爵士", "迪斯科"],
            ),
            classical: has(
                &["classical", "baroque", "orchestra", "opera"],
                &["古典", "国风", "民乐", "戏曲", "交响"],
            ),
        }
    }
}

pub fn resolve_artistic_wordmark(
    title: &str,
    entity_key: &str,
    kind: DetailEntityKind,
    art: &CoverMoodAnalysis,
    artist_bio: &str,
) -> Option<ResolvedWordmarkPlan> {
    if kind != DetailEntityKind::Artist {
        return None;
    }
    let profile = artist_profile(title)?;
    let seed_hash = fnv1a64(&format!(
        "ARTIST:{}:{}",
        entity_key.trim().to_lowercase(),
        profile.normalized.to_lowercase()
    ));
    let hints = if art.from_artwork {
        StyleHints::from_text(&profile.normalized, artist_bio)
    } else {
        StyleHints::default()
    };
    let mut best = Vec::new();
    let mut highest = 0;
    for spec in &ARTISTIC_WORDMARK_CATALOG {
        let Some(score) = score_template(spec, &profile, art, &hints) else {
            continue;
        };
        if score > highest {
            highest = score;
            best.clear();
        }
        if score == highest {
            best.push(spec);
        }
    }
    let chosen = *best.get(positive_index(seed_hash, best.len()))?;
    let accent_linked =
        highest == EXPRESSIVE_MATCH && should_trigger_accent_linkage(chosen.linkage, art.mood);
    Some(ResolvedWordmarkPlan {
        template: chosen,
        text_profile: profile,
        accent_linked,
        seed_hash,
    })
}

pub fn should_trigger_accent_linkage(policy: AccentLinkagePolicy, mood: Mood) -> bool {
    match policy {
        AccentLinkagePolicy::RestrainedNeutral => false,
        AccentLinkagePolicy::MonochromeLink => mood == Mood::MonochromeHighContrast,
        AccentLinkagePolicy::CyberOrDarkLink => mood == Mood::NeonCyber,
    }
}

fn score_template(
    spec: &WordmarkTemplateSpec,
    p: &TitleTextProfile,
    art: &CoverMoodAnalysis,
    hints: &StyleHints,
) -> Option<u8> {
    let cjk = p.script == TitleScript::Cjk;
    if cjk != spec.cjk_focused || (cjk && spec.latin_focused) {
        return None;
    }
    let len = p.normalized.chars().count();
    let fits = match spec.layout {
        Layout::DualLineStack | Layout::AsymmetricGrid => {
            p.dual_line_friendly && p.words.iter().all(|w| w.len() <= 12)
        }
        Layout::CircularEmblem => p.badge_friendly && len <= 16,
        Layout::VerticalCjkSeal => p.vertical_cjk_friendly,
        Layout::StaggeredDropCap => {
            if cjk {
                (2..=4).contains(&len)
            } else {
                p.word_count == 2 && len <= 14
            }
        }
        Layout::FramedCinema | Layout::ArchCrest | Layout::CutoutBlocks => (3..=10).contains(&len),
        Layout::SingleLine => len <= 14,
    };
    if !fits {
        return None;
    }

    let matches_cover = art.from_artwork && spec.preferred_moods & art.mood.bit() != 0;
    // 先剔除不合适的模板再做稳定选择，避免随机种子绕过语义、语种和长度门槛。
    let expressive = match spec.id {
        Id::CyberGlitchSplit
        | Id::CyberNeonTube
        | Id::CyberHudTerminal
        | Id::SynthwaveChrome
        | Id::CjkNeonTokyoPop
        | Id::KineticSlantGrotesk
        | Id::ChromeLiquidMetal => hints.electronic && art.mood == Mood::NeonCyber,
        Id::KornScratchDark
        | Id::ObsidianCarvedEmboss
        | Id::InkBrushSlash
        | Id::MinimalMonolithCaps => {
            hints.heavy && matches!(art.mood, Mood::DarkDramatic | Mood::MonochromeHighContrast)
        }
        Id::GreenDayGrungePoster | Id::PunkCutoutRansom => hints.punk,
        Id::AcDcWarmBevel3d => hints.heavy && p.has_slash_or_symbol,
        Id::BaroqueGoldLeaf | Id::CjkVerticalSeal | Id::CjkRetroWoodblock => hints.classical,
        Id::RhcpCircularEmblem
        | Id::VinylArcCrest
        | Id::VintageFilm35mm
        | Id::RetroCassetteLabel => hints.retro,
        Id::NirvanaTallSerif
        | Id::VogueHairlineSerif
        | Id::RegalWideSerif
        | Id::UltraThinModern
        | Id::EditorialDropCap
        | Id::BowieGeometricStack
        | Id::SwissAsymmetricGrid
        | Id::CjkCalligraphySong
        | Id::CjkStaggeredPoetic => return Some(1 + u8::from(matches_cover)),
    };
    (matches_cover && expressive && len <= 12).then_some(EXPRESSIVE_MATCH)
}
