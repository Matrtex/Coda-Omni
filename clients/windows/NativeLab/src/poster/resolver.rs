// 仅以真实歌手肖像、结构化曲风与归属于歌手的简介判定海报模板。
use super::{
    catalog::{AccentLinkagePolicy, ArtisticWordmarkId as Id, Tier, WordmarkTemplateSpec, ARTISTIC_WORDMARK_CATALOG},
    mood::{analyze_title_text, fnv1a64, CoverMoodAnalysis, CoverVisualMood as Mood,
        DetailEntityKind, TitleScript, TitleTextProfile},
};
use serde_json::Value;

#[derive(Clone, Debug)]
pub struct ResolvedWordmarkPlan {
    pub template: &'static WordmarkTemplateSpec,
    pub text_profile: TitleTextProfile,
    pub accent_linked: bool,
    pub seed_hash: u64,
}

#[derive(Clone, Default, Debug, PartialEq, Eq, Hash)]
pub struct ArtistEvidence {
    pub genres: Vec<String>,
    pub bio: String,
}

fn contains(text: &str, term: &str) -> bool {
    text.match_indices(term).any(|(i, _)| {
        !term.is_ascii() || (!text[..i].ends_with(|c: char| c.is_ascii_alphanumeric())
            && !text[i+term.len()..].starts_with(|c: char| c.is_ascii_alphanumeric()))
    })
}

fn has(text: &str, terms: &[&str]) -> bool {
    terms.iter().any(|t| contains(text, t))
}

const NEGATIVE: &[&str] = &["不", "非", "无", "未", "拒绝", "告别", "no", "not", "never", "without", "former", "unlike", "isn't", "isn’t"];
const AMBIGUOUS: &[&str] = &["《", "》", "“", "”", "\"", "合作", "翻唱", "影响", "类似", "相比", "致敬", "like", "inspired", "cover", "tribute", "influenced", "collaboration"];
const ATTRIBUTION: &[&str] = &["擅长", "主打", "风格", "专注", "代表", "歌手", "音乐人", "乐队", "演奏", "创作", "主题", "流派", "作品融合", "制作人",
    "is", "are", "play", "plays", "makes", "creates", "known for", "band", "artist", "producer", "duo", "musician", "act"];
const PROTECTED: &[&str] = &["民谣", "民謠", "抒情", "原声", "木吉他", "指弹", "轻音乐", "钢琴独奏", "治愈", "儿歌", "摇篮曲", "国风", "古风", "戏曲",
    "folk", "acoustic", "singer-songwriter", "ballad", "lullaby", "children's music", "solo piano"];

impl ArtistEvidence {
    pub fn merge(&mut self, new: &Self) -> bool {
        let mut changed = false;
        if !new.genres.is_empty() && self.genres != new.genres {
            self.genres.clone_from(&new.genres);
            changed = true;
        }
        if !new.bio.is_empty() && self.bio != new.bio {
            self.bio.clone_from(&new.bio);
            changed = true;
        }
        changed
    }

    pub fn for_shelf(kind: &str, item: &Value) -> Self {
        if kind == "artist" { Self::from_metadata(item) } else { Self::default() }
    }

    pub fn from_metadata(item: &Value) -> Self {
        let mut genres = Vec::new();
        for key in ["genres", "genre", "musicGenres"] {
            let raw = &item[key];
            for v in raw.as_array().map_or(std::slice::from_ref(raw), Vec::as_slice).iter().take(32) {
                let value = v.as_str().or_else(|| v["name"].as_str()).unwrap_or("");
                for tag in value.split([',', '，', ';', '、', '|', '\n']).take(16) {
                    let tag = tag.trim();
                    if !tag.is_empty() && tag.len() <= 96 && genres.len() < 32 {
                        genres.push(tag.to_ascii_lowercase());
                    }
                }
            }
        }
        let bio = ["description", "briefDesc", "bio"].iter().filter_map(|k| item[*k].as_str())
            .find(|s| !s.trim().is_empty()).unwrap_or("").chars().take(4097).collect::<String>().to_ascii_lowercase();
        Self { genres, bio }
    }

    fn strength(&self, terms: &[&str]) -> f32 {
        let mut best = 0_f32;
        for term in terms {
            let tagged = self.genres.iter().any(|s| s == term);
            let mut attributed = false;
            let mut negated = false;
            for clause in self.bio.split(['。','！','？','!','?',';','\n','.', '，', ',']) {
                if !contains(clause, term) { continue; }
                negated |= has(clause, NEGATIVE);
                attributed |= has(clause, ATTRIBUTION) && !has(clause, AMBIGUOUS);
            }
            if !negated {
                best = best.max(match (tagged, attributed) {
                    (true, true) => 0.976,
                    (true, false) => 0.90,
                    (false, true) => 0.76,
                    _ => 0.,
                });
            }
        }
        best
    }
}

fn artist_profile(title: &str) -> Option<TitleTextProfile> {
    if title.chars().any(char::is_control) || title.len() > 96 { return None; }
    let p = analyze_title_text(title);
    let name = &p.normalized;
    let lower = name.to_ascii_lowercase();
    let n = name.chars().filter(|c| *c != ' ').count();
    let latin = |c: char| c.is_ascii_alphabetic() || (c.is_alphabetic() && (0xc0..=0x24f).contains(&(c as u32)));
    if p.script != TitleScript::Latin || !(2..=18).contains(&n) || p.word_count > 4
        || !name.chars().all(|c| latin(c) || c.is_ascii_digit() || " '/’().&+-".contains(c))
        || name.chars().filter(|c| !c.is_alphanumeric() && *c != ' ').count() * 5 > n
        || name.chars().any(|c| c.to_uppercase().count() != 1)
        || matches!(lower.as_str(), "unknown" | "unknown artist" | "various artists" | "artist" | "null" | "n/a")
        || has(&lower, &["remix", "live", "feat", "ft", "featuring", "cover", "version", "instrumental", "edit", "demo", "karaoke"]) {
        return None;
    }
    if name.contains(['(', ')']) {
        let (before, tail) = name.split_once('(')?;
        let (middle, after) = tail.split_once(')')?;
        if middle.trim().is_empty() || [before, middle, after].iter().any(|s| s.contains(['(', ')']))
            || (middle.chars().filter(|c| *c != ' ').count() + 2) * 5 > n { return None; }
    }
    Some(p)
}

fn fits(spec: &WordmarkTemplateSpec, p: &TitleTextProfile) -> bool {
    let n = p.normalized.chars().filter(|c| *c != ' ').count();
    if !(spec.length.0..=spec.length.1).contains(&n)
        || (p.normalized.contains('(') && spec.id != Id::NirvanaTallSerif)
        || (spec.id == Id::BowieGeometricStack && p.word_count < 2)
        || (spec.id == Id::PunkCutoutRansom && p.word_count != 2) { return false; }
    if spec.tier == Tier::C {
        let mut chunks = p.words[0].split(['-', '/', '’', '\'']);
        if p.word_count > 2 || !chunks.by_ref().take(2).all(|s| !s.is_empty() && s.chars().all(char::is_alphanumeric))
            || chunks.next().is_some() || p.words.get(1).is_some_and(|s| !s.chars().all(char::is_alphanumeric)) { return false; }
    }
    true
}

pub fn resolve_artistic_wordmark(
    title: &str, entity_key: &str, kind: DetailEntityKind, art: &CoverMoodAnalysis,
    evidence: Option<&ArtistEvidence>,
) -> Option<ResolvedWordmarkPlan> {
    if kind != DetailEntityKind::Artist || !art.from_artwork || art.short_edge < 160 || art.quality < 0.65 { return None; }
    let evidence = evidence?;
    let profile = artist_profile(title)?;
    let veto = evidence.bio.chars().count() > 4096 || has(&evidence.bio, PROTECTED)
        || evidence.genres.iter().any(|s| has(s, PROTECTED) || has(s, NEGATIVE));
    let mut ranked = Vec::new();
    for spec in &ARTISTIC_WORDMARK_CATALOG {
        if !fits(spec, &profile) || spec.preferred_moods & art.mood.bit() == 0 { continue; }
        if spec.tier == Tier::C && (veto || art.short_edge < 256 || art.quality < 0.80) { continue; }
        if !spec.context.is_empty() && evidence.strength(spec.context) < 0.65 { continue; }
        let score = evidence.strength(spec.anchors);
        if score >= if spec.tier == Tier::C { 0.95 } else { 0.65 } {
            ranked.push((spec, score));
        }
    }
    // 高风险材质须明显领先。无可靠胜者时只考虑较克制的层级。
    ranked.sort_by(|a,b| b.1.total_cmp(&a.1));
    let &(best, score) = ranked.first()?;
    let by_tier = |tier| ranked.iter().find(|(s,_)| s.tier == tier);
    let chosen = if best.tier == Tier::C && ranked.get(1).is_none_or(|r| score >= r.1 + 0.10) {
        best
    } else {
        match (by_tier(Tier::A), by_tier(Tier::B)) {
            (Some((a,sa)), Some((b,sb))) => if *sb >= sa + 0.06 { *b } else { *a },
            (Some((a,_)), _) => *a,
            (_, Some((b,_))) => *b,
            _ => return None,
        }
    };
    Some(ResolvedWordmarkPlan {
        template: chosen,
        seed_hash: fnv1a64(&format!("ARTIST:{entity_key}:{}", profile.normalized)),
        text_profile: profile,
        accent_linked: should_trigger_accent_linkage(chosen.linkage, art.mood),
    })
}

pub fn should_trigger_accent_linkage(policy: AccentLinkagePolicy, mood: Mood) -> bool {
    match policy {
        AccentLinkagePolicy::RestrainedNeutral => false,
        AccentLinkagePolicy::MonochromeLink => mood == Mood::MonochromeHighContrast,
        AccentLinkagePolicy::CyberOrDarkLink => mood == Mood::NeonCyber,
    }
}
