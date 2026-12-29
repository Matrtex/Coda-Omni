// 封面色彩与视觉情绪纯本地智能分析引擎：24×24 轻量采样提取主色、点睛色、明暗分布、7 类情绪与 FNV-1a 确定性映射。
pub use super::color_math::{
    circular_hue_distance, compute_contrast_ratio, compute_relative_luminance, hsl_to_rgb,
    lerp_rgb, pack_rgb, rgb_to_hsl, rgb_u32_to_hsl,
};
use crate::covers::Pixels;
use std::collections::HashMap;

pub const GRID_SIDE: usize = 24;
pub const GRID_PIXELS: usize = GRID_SIDE * GRID_SIDE;

/// 紧凑 24×24 RGB 封面采样网格（仅 ~1.7 KB），在后台解码线程顺手构建，渲染线程零磁盘/GPU 回读开销。
#[derive(Clone, Debug)]
pub struct CoverGrid {
    pub rgb: [[u8; 3]; GRID_PIXELS],
    pub hash: u64,
}

impl CoverGrid {
    /// 从已解码的 BGRA 预乘/直通道像素网格 O(576) 提取 24×24 RGB 样本并计算确定性哈希。
    pub fn from_pixels(p: &Pixels) -> Option<Self> {
        let w = p.width as usize;
        let h = p.height as usize;
        if w == 0 || h == 0 || p.bgra.len() < w * h * 4 {
            return None;
        }
        let mut rgb = [[0u8; 3]; GRID_PIXELS];
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut idx = 0usize;
        for gy in 0..GRID_SIDE {
            let py = (((gy as f32 + 0.5) / GRID_SIDE as f32) * h as f32) as usize;
            let py = py.min(h - 1);
            for gx in 0..GRID_SIDE {
                let px = (((gx as f32 + 0.5) / GRID_SIDE as f32) * w as f32) as usize;
                let px = px.min(w - 1);
                let off = (py * w + px) * 4;
                let b = p.bgra[off];
                let g = p.bgra[off + 1];
                let r = p.bgra[off + 2];
                let a = p.bgra[off + 3];
                let (r, g, b) = if a > 0 && a < 255 {
                    let scale = 255.0 / a as f32;
                    (
                        (r as f32 * scale).min(255.0) as u8,
                        (g as f32 * scale).min(255.0) as u8,
                        (b as f32 * scale).min(255.0) as u8,
                    )
                } else {
                    (r, g, b)
                };
                rgb[idx] = [r, g, b];
                hash = (hash ^ r as u64).wrapping_mul(0x0000_0100_0000_01b3);
                hash = (hash ^ g as u64).wrapping_mul(0x0000_0100_0000_01b3);
                hash = (hash ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
                idx += 1;
            }
        }
        Some(Self { rgb, hash })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DetailEntityKind {
    Artist,
    Album,
    Playlist,
}

impl DetailEntityKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Artist => "ARTIST",
            Self::Album => "ALBUM",
            Self::Playlist => "PLAYLIST",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum CoverVisualMood {
    MonochromeHighContrast = 0,
    MonochromeSoft = 1,
    WarmRetro = 2,
    NeonCyber = 3,
    CoolSerene = 4,
    VibrantPop = 5,
    DarkDramatic = 6,
}

impl CoverVisualMood {
    pub const ALL: [Self; 7] = [
        Self::MonochromeHighContrast,
        Self::MonochromeSoft,
        Self::WarmRetro,
        Self::NeonCyber,
        Self::CoolSerene,
        Self::VibrantPop,
        Self::DarkDramatic,
    ];

    pub const fn bit(self) -> u8 {
        1u8 << (self as u8)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TitleScript {
    Latin,
    Cjk,
    Mixed,
    Other,
}

#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct TitleTextProfile {
    pub normalized: String,
    pub script: TitleScript,
    pub visual_length: f32,
    pub word_count: usize,
    pub words: Vec<String>,
    pub has_slash_or_symbol: bool,
    pub badge_friendly: bool,
    pub dual_line_friendly: bool,
    pub vertical_cjk_friendly: bool,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug)]
pub struct CoverMoodAnalysis {
    pub dominant_color: u32,
    pub dominant_hue: f32,
    pub dominant_sat: f32,
    pub dominant_light: f32,
    pub accent_color: u32,
    pub accent_hue: f32,
    pub accent_sat: f32,
    pub top_luminance: f32,
    pub lower_luminance: f32,
    pub overall_luminance: f32,
    pub contrast_spread: f32,
    pub mean_saturation: f32,
    pub p85_saturation: f32,
    pub high_sat_ratio: f32,
    pub warm_ratio: f32,
    pub cool_ratio: f32,
    pub mood: CoverVisualMood,
    pub from_artwork: bool,
}

/// 黑白高反差与赛博场景下精选的克制编辑点睛色库（涵盖 Nirvana 琥珀金、电光青、品红霓虹、朱砂红、酸柠绿、钴蓝）。
const CURATED_MONO_ACCENTS: [u32; 8] = [
    0xF4C14B, 0x39E6FF, 0xFF4D6D, 0xFF7A45, 0xC8F34A, 0x6BA6FF, 0xE6A8FF, 0xFFD166,
];

/// 稳定 64 位 FNV-1a 哈希：跨进程与跨端确定性映射同一对象。
pub fn fnv1a64(input: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in input.as_bytes() {
        hash = (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

pub fn positive_index(hash: u64, size: usize) -> usize {
    if size <= 1 {
        return 0;
    }
    ((hash & 0x7fff_ffff_ffff_ffff) % size as u64) as usize
}

pub fn is_cjk_glyph(ch: char) -> bool {
    let code = ch as u32;
    (0x4E00..=0x9FFF).contains(&code)
        || (0x3400..=0x4DBF).contains(&code)
        || (0x3040..=0x30FF).contains(&code)
        || (0xAC00..=0xD7AF).contains(&code)
}

/// 分析标题语种、视觉宽度、词数与构图适配能力。
pub fn analyze_title_text(title: &str) -> TitleTextProfile {
    let normalized: String = title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if normalized.is_empty() {
        return TitleTextProfile {
            normalized,
            script: TitleScript::Other,
            visual_length: 0.0,
            word_count: 0,
            words: Vec::new(),
            has_slash_or_symbol: false,
            badge_friendly: false,
            dual_line_friendly: false,
            vertical_cjk_friendly: false,
        };
    }

    let mut latin_count = 0usize;
    let mut cjk_count = 0usize;
    let mut visual_length = 0.0f32;
    let mut has_symbol = false;
    let char_count = normalized.chars().count();

    for ch in normalized.chars() {
        if ch.is_ascii_alphabetic() {
            latin_count += 1;
            visual_length += 1.0;
        } else if is_cjk_glyph(ch) {
            cjk_count += 1;
            visual_length += 1.75;
        } else if ch.is_ascii_digit() {
            visual_length += 1.0;
        } else if matches!(ch, '/' | '&' | '+' | '!' | '-') {
            has_symbol = true;
            visual_length += 0.85;
        } else if ch.is_whitespace() {
            visual_length += 0.5;
        } else {
            visual_length += 1.0;
        }
    }

    let script = if cjk_count > 0 && latin_count >= 2 {
        TitleScript::Mixed
    } else if cjk_count > 0 {
        TitleScript::Cjk
    } else if latin_count > 0 {
        TitleScript::Latin
    } else {
        TitleScript::Other
    };

    let words: Vec<String> = normalized
        .split(' ')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    let word_count = words.len();

    let badge_friendly = match script {
        TitleScript::Latin => (7..=26).contains(&char_count) && (2..=4).contains(&word_count),
        TitleScript::Cjk => (4..=10).contains(&cjk_count),
        TitleScript::Mixed => (8.0..=24.0).contains(&visual_length),
        TitleScript::Other => false,
    };
    let dual_line_friendly = match script {
        TitleScript::Latin => (2..=4).contains(&word_count) && char_count <= 28,
        TitleScript::Cjk => (4..=10).contains(&cjk_count),
        TitleScript::Mixed => word_count >= 2 && visual_length <= 26.0,
        TitleScript::Other => word_count >= 2,
    };
    let vertical_cjk_friendly =
        script == TitleScript::Cjk && (2..=6).contains(&cjk_count) && char_count <= 7;

    TitleTextProfile {
        normalized,
        script,
        visual_length,
        word_count,
        words,
        has_slash_or_symbol: has_symbol,
        badge_friendly,
        dual_line_friendly,
        vertical_cjk_friendly,
    }
}

/// 从 24×24 封面采样网格提取主色调、点睛色与 7 类视觉情绪；缺图时退化为确定性种子情绪。
pub fn analyze_cover_grid(
    grid: Option<&CoverGrid>,
    seed_key: &str,
    is_light: bool,
) -> CoverMoodAnalysis {
    match grid {
        Some(g) => analyze_cover_pixels(&g.rgb, GRID_SIDE, GRID_SIDE, seed_key, is_light),
        None => seeded_cover_mood(seed_key, is_light),
    }
}

/// 纯像素网格分析入口（O(N) 轻量采样，便于单测直接注入合成封面矩阵验证）。
pub fn analyze_cover_pixels(
    pixels: &[[u8; 3]],
    width: usize,
    height: usize,
    seed_key: &str,
    is_light: bool,
) -> CoverMoodAnalysis {
    if pixels.is_empty() || width == 0 || height == 0 {
        return seeded_cover_mood(seed_key, is_light);
    }
    let total = pixels.len().min(width * height);

    let mut top_lum_sum = 0.0f64;
    let mut top_count = 0usize;
    let mut lower_lum_sum = 0.0f64;
    let mut lower_count = 0usize;
    let mut total_lum_sum = 0.0f64;
    let mut sat_sum = 0.0f64;
    let mut high_sat_count = 0usize;
    let mut chromatic_count = 0usize;
    let mut warm_count = 0usize;
    let mut cool_count = 0usize;

    let mut luma_values = Vec::with_capacity(total);
    let mut sat_values = Vec::with_capacity(total);
    let mut buckets: HashMap<u16, [f64; 5]> = HashMap::with_capacity(64);

    for (i, &[rb, gb, bb]) in pixels.iter().take(total).enumerate() {
        let gy = i / width;
        let (r, g, b) = (rb as f64, gb as f64, bb as f64);
        let lum = ((0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0) as f32;
        let [hue, sat, _] = rgb_to_hsl(r, g, b);

        luma_values.push(lum);
        sat_values.push(sat);
        total_lum_sum += lum as f64;
        sat_sum += sat as f64;
        if sat >= 0.52 {
            high_sat_count += 1;
        }
        if sat >= 0.16 {
            chromatic_count += 1;
            if hue <= 68.0 || hue >= 318.0 {
                warm_count += 1;
            } else if (148.0..=278.0).contains(&hue) {
                cool_count += 1;
            }
        }

        let y_ratio = gy as f32 / height.saturating_sub(1).max(1) as f32;
        if y_ratio < 0.24 {
            top_lum_sum += lum as f64;
            top_count += 1;
        }
        if y_ratio >= 0.56 {
            lower_lum_sum += lum as f64;
            lower_count += 1;
        }

        let lower_weight = if y_ratio >= 0.48 { 1.48 } else { 0.86 };
        let key = (((rb as u16) >> 4) << 8) | (((gb as u16) >> 4) << 4) | ((bb as u16) >> 4);
        let slot = buckets.entry(key).or_insert([0.0; 5]);
        slot[0] += r * lower_weight;
        slot[1] += g * lower_weight;
        slot[2] += b * lower_weight;
        slot[3] += lower_weight;
        slot[4] += 1.0;
    }

    luma_values.sort_by(|a, b| a.total_cmp(b));
    sat_values.sort_by(|a, b| a.total_cmp(b));
    let p10_lum = luma_values[((total as f32 * 0.10) as usize).min(total - 1)];
    let p90_lum = luma_values[((total as f32 * 0.90) as usize).min(total - 1)];
    let contrast_spread = (p90_lum - p10_lum).clamp(0.0, 1.0);
    let p85_sat = sat_values[((total as f32 * 0.85) as usize).min(total - 1)];
    let mean_sat = (sat_sum / total as f64) as f32;
    let high_sat_ratio = (high_sat_count as f32 / total as f32).clamp(0.0, 1.0);
    let overall_lum = ((total_lum_sum / total as f64) as f32).clamp(0.0, 1.0);
    let top_lum = if top_count > 0 {
        ((top_lum_sum / top_count as f64) as f32).clamp(0.0, 1.0)
    } else {
        overall_lum
    };
    let lower_lum = if lower_count > 0 {
        ((lower_lum_sum / lower_count as f64) as f32).clamp(0.0, 1.0)
    } else {
        overall_lum
    };
    let warm_ratio = if chromatic_count > 0 {
        warm_count as f32 / chromatic_count as f32
    } else {
        0.0
    };
    let cool_ratio = if chromatic_count > 0 {
        cool_count as f32 / chromatic_count as f32
    } else {
        0.0
    };

    struct ColorBucket {
        color: u32,
        hsl: [f32; 3],
        dom_score: f64,
        accent_score: f64,
    }

    let analyzed: Vec<ColorBucket> = buckets
        .values()
        .map(|arr| {
            let r = arr[0] / arr[3];
            let g = arr[1] / arr[3];
            let b = arr[2] / arr[3];
            let hsl = rgb_to_hsl(r, g, b);
            let sat = hsl[1];
            let light = hsl[2];
            let sat_boost = 0.44 + sat as f64 * 1.35;
            let mid_bias = (1.0 - (light - 0.45).abs() as f64 * 0.72).max(0.24);
            let dom_score = arr[3] * sat_boost * mid_bias;
            let accent_mid = (1.0 - (light - 0.54).abs() as f64 * 1.15).max(0.15);
            let accent_score = arr[4].powf(0.45) * (0.08 + (sat as f64).powf(1.6) * 3.8) * accent_mid;
            ColorBucket {
                color: pack_rgb(
                    r.round().clamp(0.0, 255.0) as u8,
                    g.round().clamp(0.0, 255.0) as u8,
                    b.round().clamp(0.0, 255.0) as u8,
                ),
                hsl,
                dom_score,
                accent_score,
            }
        })
        .collect();

    let Some(dominant) = analyzed
        .iter()
        .max_by(|a, b| a.dom_score.total_cmp(&b.dom_score))
    else {
        return seeded_cover_mood(seed_key, is_light);
    };

    let dom_hue = dominant.hsl[0];
    let vibrant_candidate = analyzed
        .iter()
        .filter(|b| b.hsl[1] >= 0.28 && (0.20..=0.82).contains(&b.hsl[2]))
        .max_by(|a, b| {
            let score = |x: &ColorBucket| {
                let gap = circular_hue_distance(x.hsl[0], dom_hue);
                let boost = if gap >= 35.0 { 1.35 } else { 0.92 };
                x.accent_score * boost
            };
            score(a).total_cmp(&score(b))
        });

    let is_monochrome = p85_sat < 0.14 && mean_sat < 0.09;
    let mood = classify_visual_mood(
        is_monochrome,
        contrast_spread,
        overall_lum,
        mean_sat,
        p85_sat,
        high_sat_ratio,
        warm_ratio,
        cool_ratio,
        dom_hue,
    );

    let seed_hash = fnv1a64(seed_key);
    let raw_accent = if is_monochrome {
        CURATED_MONO_ACCENTS[positive_index(seed_hash, CURATED_MONO_ACCENTS.len())]
    } else if let Some(v) = vibrant_candidate {
        hsl_to_rgb(
            v.hsl[0],
            v.hsl[1].clamp(0.62, 0.92),
            v.hsl[2].clamp(0.46, 0.68),
        )
    } else {
        hsl_to_rgb((dom_hue + 162.0) % 360.0, 0.72, 0.58)
    };
    let accent_hsl = rgb_u32_to_hsl(raw_accent);

    CoverMoodAnalysis {
        dominant_color: dominant.color,
        dominant_hue: dominant.hsl[0],
        dominant_sat: dominant.hsl[1],
        dominant_light: dominant.hsl[2],
        accent_color: raw_accent,
        accent_hue: accent_hsl[0],
        accent_sat: accent_hsl[1],
        top_luminance: top_lum,
        lower_luminance: lower_lum,
        overall_luminance: overall_lum,
        contrast_spread,
        mean_saturation: mean_sat.clamp(0.0, 1.0),
        p85_saturation: p85_sat.clamp(0.0, 1.0),
        high_sat_ratio,
        warm_ratio,
        cool_ratio,
        mood,
        from_artwork: true,
    }
}

#[allow(clippy::too_many_arguments)]
fn classify_visual_mood(
    is_monochrome: bool,
    contrast_spread: f32,
    overall_lum: f32,
    mean_sat: f32,
    p85_sat: f32,
    high_sat_ratio: f32,
    warm_ratio: f32,
    cool_ratio: f32,
    dominant_hue: f32,
) -> CoverVisualMood {
    if is_monochrome {
        return if contrast_spread >= 0.34 || overall_lum <= 0.24 {
            CoverVisualMood::MonochromeHighContrast
        } else {
            CoverVisualMood::MonochromeSoft
        };
    }
    if (p85_sat >= 0.62 || high_sat_ratio >= 0.16) && overall_lum <= 0.44 {
        return CoverVisualMood::NeonCyber;
    }
    if overall_lum <= 0.21 {
        return CoverVisualMood::DarkDramatic;
    }
    if warm_ratio >= 0.56
        || (dominant_hue <= 58.0 && (0.14..=0.62).contains(&mean_sat) && warm_ratio >= cool_ratio)
    {
        return CoverVisualMood::WarmRetro;
    }
    if cool_ratio >= 0.54 || ((155.0..=265.0).contains(&dominant_hue) && mean_sat <= 0.56) {
        return CoverVisualMood::CoolSerene;
    }
    CoverVisualMood::VibrantPop
}

pub fn seeded_cover_mood(seed_key: &str, is_light: bool) -> CoverMoodAnalysis {
    let hash = fnv1a64(seed_key);
    let hue = positive_index(hash, 360) as f32;
    let mood = CoverVisualMood::ALL[positive_index(hash >> 12, CoverVisualMood::ALL.len())];
    let sat = match mood {
        CoverVisualMood::MonochromeHighContrast | CoverVisualMood::MonochromeSoft => 0.04,
        CoverVisualMood::NeonCyber => 0.72,
        CoverVisualMood::WarmRetro => 0.38,
        CoverVisualMood::CoolSerene => 0.32,
        CoverVisualMood::VibrantPop => 0.52,
        CoverVisualMood::DarkDramatic => 0.24,
    };
    let light = match mood {
        CoverVisualMood::DarkDramatic => 0.16,
        CoverVisualMood::MonochromeHighContrast => if is_light { 0.34 } else { 0.18 },
        _ => if is_light { 0.44 } else { 0.24 },
    };
    let dom_color = hsl_to_rgb(hue, sat, light);
    let accent_color = if sat < 0.10 {
        CURATED_MONO_ACCENTS[positive_index(hash >> 5, CURATED_MONO_ACCENTS.len())]
    } else {
        hsl_to_rgb((hue + 158.0) % 360.0, 0.78, 0.60)
    };
    let accent_hsl = rgb_u32_to_hsl(accent_color);
    let lum = compute_relative_luminance(dom_color);
    CoverMoodAnalysis {
        dominant_color: dom_color,
        dominant_hue: hue,
        dominant_sat: sat,
        dominant_light: light,
        accent_color,
        accent_hue: accent_hsl[0],
        accent_sat: accent_hsl[1],
        top_luminance: lum,
        lower_luminance: lum,
        overall_luminance: lum,
        contrast_spread: if mood == CoverVisualMood::MonochromeHighContrast {
            0.56
        } else {
            0.30
        },
        mean_saturation: sat,
        p85_saturation: sat,
        high_sat_ratio: if mood == CoverVisualMood::NeonCyber {
            0.28
        } else {
            0.04
        },
        warm_ratio: if mood == CoverVisualMood::WarmRetro {
            0.72
        } else {
            0.25
        },
        cool_ratio: if mood == CoverVisualMood::CoolSerene {
            0.72
        } else {
            0.25
        },
        mood,
        from_artwork: false,
    }
}
