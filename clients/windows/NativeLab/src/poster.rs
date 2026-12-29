// 智能海报艺术字引擎与封面色彩情绪适配入口（歌手/专辑/歌单详情页统一主色融底、自动反色与克制点缀联动）。
pub mod cache;
pub mod catalog;
pub mod color_math;
pub mod ctx;
pub mod effects;
pub mod fonts;
pub mod geometry;
pub mod mood;
pub mod render;
pub mod resolver;
pub mod special;
#[cfg(test)]
mod tests;

pub use cache::WordmarkCache;
pub use catalog::preferred_wordmark_height;
pub use color_math::compute_relative_luminance;
pub use mood::{
    analyze_cover_grid, analyze_title_text, CoverGrid, CoverMoodAnalysis, CoverVisualMood,
    DetailEntityKind,
};
pub use resolver::{resolve_artistic_wordmark, ResolvedWordmarkPlan};

use color_math::{hsl_to_rgb, lerp_rgb, tune_accent_for_backdrop};

/// 亮底切换阈值：与 Android/全端 AdaptiveContrast 对齐，高于该相对亮度自动切换深色墨字。
pub const BRIGHT_BACKDROP_THRESHOLD: f32 = 0.50;

/// 歌手/专辑/歌单详情页统一封面调色板、自动反色文字令牌与克制点缀色联动结果。
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct DetailTonePalette {
    pub canvas_top: u32,
    pub canvas_bottom: u32,
    pub is_bright_backdrop: bool,
    pub ink_primary: u32,
    pub ink_primary_a: f32,
    pub ink_secondary: u32,
    pub ink_secondary_a: f32,
    pub ink_tertiary: u32,
    pub ink_tertiary_a: f32,
    pub divider: u32,
    pub divider_a: f32,
    pub hover: u32,
    pub hover_a: f32,
    pub badge: u32,
    pub badge_a: f32,
    pub input: u32,
    pub input_a: f32,
    pub primary_button_bg: u32,
    pub primary_button_fg: u32,
    pub side_orb_icon_tint: u32,
    pub artistic_primary: u32,
    pub artistic_secondary: u32,
    pub accent_color: u32,
    pub accent_linked: bool,
    pub mood: CoverVisualMood,
    pub plan: ResolvedWordmarkPlan,
    pub top_luminance: f32,
    pub canvas_luminance: f32,
}

/// 判定当前标题是否默认启用海报级艺术字（涵盖单字与常见中英文艺人/专辑/歌单名，仅超长标题回落清晰粗体）。
pub fn should_enable_artistic_title(title: &str) -> bool {
    let trimmed = title.trim();
    let len = trimmed.chars().count();
    if !(1..=44).contains(&len) {
        return false;
    }
    let profile = analyze_title_text(trimmed);
    (1.0..=44.0).contains(&profile.visual_length)
}

/// 基于封面 24×24 像素情绪分析与名称特征，构建主色融底画布、自动反色对比度与克制点缀联动色板。
pub fn build_detail_tone_palette(
    grid: Option<&CoverGrid>,
    entity_key: &str,
    title: &str,
    kind: DetailEntityKind,
    is_light: bool,
) -> DetailTonePalette {
    let seed = format!("{}:{entity_key}", kind.as_str());
    let analysis = analyze_cover_grid(grid, &seed, is_light);
    build_tone_palette_from_analysis(&analysis, entity_key, title, kind, is_light)
}

pub fn build_tone_palette_from_analysis(
    analysis: &CoverMoodAnalysis,
    entity_key: &str,
    title: &str,
    kind: DetailEntityKind,
    is_light: bool,
) -> DetailTonePalette {
    let base_h = analysis.dominant_hue;
    let base_s = analysis.dominant_sat;
    let base_l = analysis.dominant_light;

    // 黑白低饱和封面呈现电影级石墨灰/黑曜石底色（对齐 Korn/Nirvana/RHCP）；彩色封面呈现饱满通透主色铺底（对齐 Bowie/Green Day）。
    let canvas_top = if base_s < 0.11 {
        let tuned_l = if analysis.overall_luminance <= 0.16 {
            0.06
        } else if analysis.mood == CoverVisualMood::MonochromeHighContrast {
            base_l.clamp(0.18, 0.42)
        } else {
            base_l.clamp(0.12, if is_light { 0.72 } else { 0.30 })
        };
        hsl_to_rgb(base_h, base_s * 0.42, tuned_l)
    } else if matches!(
        analysis.mood,
        CoverVisualMood::NeonCyber | CoverVisualMood::DarkDramatic
    ) {
        hsl_to_rgb(base_h, (base_s * 0.78).clamp(0.18, 0.54), base_l.clamp(0.10, 0.28))
    } else {
        let tuned_s = (base_s * 0.88).clamp(0.22, 0.62);
        let tuned_l = base_l.clamp(0.22, 0.68);
        hsl_to_rgb(base_h, tuned_s, tuned_l)
    };

    let canvas_lum = compute_relative_luminance(canvas_top);
    let canvas_bottom = lerp_rgb(
        canvas_top,
        0x090B10,
        if canvas_lum > 0.52 { 0.18 } else { 0.36 },
    );
    let is_bright = canvas_lum >= BRIGHT_BACKDROP_THRESHOLD;

    let plan = resolve_artistic_wordmark(title, entity_key, kind, analysis);
    let tuned_accent = tune_accent_for_backdrop(analysis.accent_color, canvas_top, 3.6);
    let accent_linked = plan.accent_linked;

    let (ink_primary, ink_primary_a, ink_secondary, ink_secondary_a, ink_tertiary, ink_tertiary_a) =
        if is_bright {
            (0x141518, 0.95, 0x1A1B1F, 0.70, 0x1A1B1F, 0.48)
        } else {
            (0xFFFFFF, 0.97, 0xFFFFFF, 0.72, 0xFFFFFF, 0.46)
        };
    let (divider, divider_a, hover, hover_a, badge, badge_a, input, input_a) = if is_bright {
        (0x000000, 0.09, 0x000000, 0.06, 0x000000, 0.08, 0x000000, 0.07)
    } else {
        (0xFFFFFF, 0.11, 0xFFFFFF, 0.09, 0xFFFFFF, 0.12, 0xFFFFFF, 0.10)
    };

    // 克制的点缀色联动：仅黑白高反差或赛博/暗黑精选模板触发彩色联动，其余保持纯净高反差按钮。
    let neutral_play_bg = if is_bright { 0x141620 } else { 0xFFFFFF };
    let neutral_play_fg = if is_bright {
        0xFFFFFF
    } else {
        lerp_rgb(0x101218, canvas_top, 0.42)
    };

    let (primary_button_bg, primary_button_fg, side_orb_icon_tint, artistic_primary) =
        if accent_linked {
            let accent_lum = compute_relative_luminance(tuned_accent);
            let fg = if accent_lum >= 0.42 {
                0x14161D
            } else {
                0xFFFFFF
            };
            (tuned_accent, fg, tuned_accent, tuned_accent)
        } else {
            (neutral_play_bg, neutral_play_fg, ink_primary, ink_primary)
        };

    let artistic_secondary = lerp_rgb(artistic_primary, canvas_top, 0.18);

    DetailTonePalette {
        canvas_top,
        canvas_bottom,
        is_bright_backdrop: is_bright,
        ink_primary,
        ink_primary_a,
        ink_secondary,
        ink_secondary_a,
        ink_tertiary,
        ink_tertiary_a,
        divider,
        divider_a,
        hover,
        hover_a,
        badge,
        badge_a,
        input,
        input_a,
        primary_button_bg,
        primary_button_fg,
        side_orb_icon_tint,
        artistic_primary,
        artistic_secondary,
        accent_color: tuned_accent,
        accent_linked,
        mood: analysis.mood,
        plan,
        top_luminance: analysis.top_luminance,
        canvas_luminance: canvas_lum,
    }
}
