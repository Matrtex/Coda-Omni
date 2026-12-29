// 艺术字模板确定性评分匹配与克制点缀色联动决策器（同一对象稳定一致，不同对象千人千面）。
use super::{
    catalog::{
        wordmark_spec, AccentLinkagePolicy, ArtisticWordmarkId, WordmarkLayout, WordmarkSurface,
        WordmarkTemplateSpec, ARTISTIC_WORDMARK_CATALOG,
    },
    mood::{
        analyze_title_text, fnv1a64, positive_index, CoverMoodAnalysis, CoverVisualMood,
        DetailEntityKind, TitleScript, TitleTextProfile,
    },
};

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct ResolvedWordmarkPlan {
    pub template: &'static WordmarkTemplateSpec,
    pub text_profile: TitleTextProfile,
    pub accent_linked: bool,
    pub seed_hash: u64,
}

/// 结合封面视觉情绪、名称语种长度与实体唯一键，确定性匹配海报级艺术字模板与点缀色联动策略。
pub fn resolve_artistic_wordmark(
    title: &str,
    entity_key: &str,
    kind: DetailEntityKind,
    mood_analysis: &CoverMoodAnalysis,
) -> ResolvedWordmarkPlan {
    let profile = analyze_title_text(title);
    let canonical_seed = format!(
        "{}:{}:{}",
        kind.as_str(),
        entity_key.trim().to_lowercase(),
        profile.normalized.to_lowercase()
    );
    let seed_hash = fnv1a64(&canonical_seed);

    let mut scored: Vec<(&'static WordmarkTemplateSpec, i32)> = ARTISTIC_WORDMARK_CATALOG
        .iter()
        .filter_map(|spec| {
            let s = score_template(spec, &profile, kind, mood_analysis);
            (s > 0).then_some((spec, s))
        })
        .collect();

    let max_score = scored.iter().map(|(_, s)| *s).max().unwrap_or(1);
    scored.retain(|(_, s)| *s >= max_score - 22);
    scored.sort_by_key(|(spec, _)| spec.id);

    let chosen = if scored.is_empty() {
        wordmark_spec(ArtisticWordmarkId::RegalWideSerif)
    } else {
        scored[positive_index(seed_hash, scored.len())].0
    };
    let accent_linked = should_trigger_accent_linkage(chosen.linkage, mood_analysis.mood);

    ResolvedWordmarkPlan {
        template: chosen,
        text_profile: profile,
        accent_linked,
        seed_hash,
    }
}

/// 克制的点缀色联动判定：仅黑白高反差或赛博/暗黑精选模板触发，其余一律保持纯净反色播放键。
pub fn should_trigger_accent_linkage(policy: AccentLinkagePolicy, mood: CoverVisualMood) -> bool {
    match policy {
        AccentLinkagePolicy::RestrainedNeutral => false,
        AccentLinkagePolicy::MonochromeLink => matches!(
            mood,
            CoverVisualMood::MonochromeHighContrast | CoverVisualMood::MonochromeSoft
        ),
        AccentLinkagePolicy::CyberOrDarkLink => matches!(
            mood,
            CoverVisualMood::NeonCyber
                | CoverVisualMood::DarkDramatic
                | CoverVisualMood::MonochromeHighContrast
        ),
    }
}

fn score_template(
    spec: &WordmarkTemplateSpec,
    profile: &TitleTextProfile,
    kind: DetailEntityKind,
    mood_analysis: &CoverMoodAnalysis,
) -> i32 {
    if spec.layout == WordmarkLayout::VerticalCjkSeal && !profile.vertical_cjk_friendly {
        return 0;
    }
    if spec.layout == WordmarkLayout::CircularEmblem && !profile.badge_friendly {
        return 0;
    }
    if spec.layout == WordmarkLayout::DualLineStack && !profile.dual_line_friendly {
        return 0;
    }
    if spec.layout == WordmarkLayout::AsymmetricGrid && !profile.dual_line_friendly {
        return 0;
    }
    if spec.cjk_focused && profile.script == TitleScript::Latin {
        return 0;
    }
    if spec.latin_focused && profile.script == TitleScript::Cjk {
        return 0;
    }

    let mut score = 40;
    let norm_len = profile.normalized.chars().count();
    match profile.script {
        TitleScript::Cjk => {
            if spec.cjk_focused {
                score += 34;
            }
            if spec.layout == WordmarkLayout::VerticalCjkSeal && profile.vertical_cjk_friendly {
                score += 12;
            }
        }
        TitleScript::Latin => {
            if spec.latin_focused {
                score += 14;
            }
            if profile.has_slash_or_symbol && spec.id == ArtisticWordmarkId::AcDcWarmBevel3d {
                score += 26;
            }
            if profile.word_count == 1
                && (4..=8).contains(&norm_len)
                && spec.id == ArtisticWordmarkId::NirvanaTallSerif
            {
                score += 12;
            }
            if profile.word_count == 1
                && (3..=6).contains(&norm_len)
                && spec.id == ArtisticWordmarkId::KornScratchDark
            {
                score += 12;
            }
        }
        TitleScript::Mixed => {
            if spec.cjk_focused && spec.layout != WordmarkLayout::VerticalCjkSeal {
                score += 16;
            }
            if !spec.latin_focused {
                score += 10;
            }
        }
        TitleScript::Other => score += 6,
    }

    if (spec.preferred_moods & mood_analysis.mood.bit()) != 0 {
        score += 36;
    }
    if spec.layout == WordmarkLayout::CircularEmblem && profile.badge_friendly {
        score += 14;
    }
    if spec.layout == WordmarkLayout::DualLineStack && profile.dual_line_friendly {
        score += 12;
    }
    if spec.layout == WordmarkLayout::StaggeredDropCap
        && (5.0..=18.0).contains(&profile.visual_length)
    {
        score += 10;
    }
    if spec.layout == WordmarkLayout::ArchCrest && (6.0..=22.0).contains(&profile.visual_length) {
        score += 8;
    }
    if spec.layout == WordmarkLayout::FramedCinema
        && (4.0..=22.0).contains(&profile.visual_length)
    {
        score += 8;
    }

    match kind {
        DetailEntityKind::Artist => {
            if matches!(
                spec.layout,
                WordmarkLayout::SingleLine
                    | WordmarkLayout::DualLineStack
                    | WordmarkLayout::CircularEmblem
                    | WordmarkLayout::VerticalCjkSeal
            ) {
                score += 6;
            }
        }
        DetailEntityKind::Album => {
            if matches!(
                spec.layout,
                WordmarkLayout::FramedCinema
                    | WordmarkLayout::ArchCrest
                    | WordmarkLayout::StaggeredDropCap
            ) || matches!(
                spec.surface,
                WordmarkSurface::Bevel3dWarm | WordmarkSurface::LiquidChrome
            ) {
                score += 6;
            }
        }
        DetailEntityKind::Playlist => {
            if matches!(
                spec.layout,
                WordmarkLayout::AsymmetricGrid
                    | WordmarkLayout::DualLineStack
                    | WordmarkLayout::FramedCinema
                    | WordmarkLayout::CutoutBlocks
            ) || spec.surface == WordmarkSurface::NeonTubeGlow
            {
                score += 6;
            }
        }
    }
    score
}
