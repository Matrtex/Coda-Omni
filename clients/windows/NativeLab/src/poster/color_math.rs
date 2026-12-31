// 封面色彩空间与 WCAG 对比度数学原语：RGB/HSL 转换、相对亮度、对比度与点缀色背景自适应微调。

pub fn pack_rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

pub fn unpack_rgb(rgb: u32) -> (u8, u8, u8) {
    (
        ((rgb >> 16) & 0xff) as u8,
        ((rgb >> 8) & 0xff) as u8,
        (rgb & 0xff) as u8,
    )
}

pub fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let (ar, ag, ab) = unpack_rgb(a);
    let (br, bg, bb) = unpack_rgb(b);
    let mix = |x: u8, y: u8| {
        (x as f32 + (y as f32 - x as f32) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    pack_rgb(mix(ar, br), mix(ag, bg), mix(ab, bb))
}

/// 计算 WCAG 2.1 相对亮度（0.0 ~ 1.0）。
pub fn compute_relative_luminance(rgb: u32) -> f32 {
    let (r, g, b) = unpack_rgb(rgb);
    let lin = |c: u8| {
        let s = c as f32 / 255.0;
        if s <= 0.03928 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    (0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)).clamp(0.0, 1.0)
}

/// 计算 WCAG 相对亮度对比度（1.0 ~ 21.0）。
pub fn compute_contrast_ratio(a: u32, b: u32) -> f32 {
    let la = compute_relative_luminance(a);
    let lb = compute_relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// 微调点缀色明度以确保在画布背景上具备清晰对比度，同时保持鲜明色相。
pub fn tune_accent_for_backdrop(accent: u32, backdrop: u32, min_contrast: f32) -> u32 {
    if compute_contrast_ratio(accent, backdrop) >= min_contrast {
        return accent;
    }
    let hsl = rgb_u32_to_hsl(accent);
    let backdrop_lum = compute_relative_luminance(backdrop);
    let stepped = if backdrop_lum < 0.45 {
        hsl_to_rgb(hsl[0], hsl[1].clamp(0.68, 0.94), 0.66)
    } else {
        hsl_to_rgb(hsl[0], hsl[1].clamp(0.70, 0.92), 0.34)
    };
    if compute_contrast_ratio(stepped, backdrop) >= min_contrast {
        return stepped;
    }
    lerp_rgb(
        stepped,
        if backdrop_lum < 0.45 { 0xFFFFFF } else { 0x101218 },
        0.34,
    )
}

pub fn circular_hue_distance(h1: f32, h2: f32) -> f32 {
    let diff = (h1 - h2).abs() % 360.0;
    diff.min(360.0 - diff)
}

pub fn rgb_u32_to_hsl(rgb: u32) -> [f32; 3] {
    let (r, g, b) = unpack_rgb(rgb);
    rgb_to_hsl(r as f64, g as f64, b as f64)
}

pub fn rgb_to_hsl(r: f64, g: f64, b: f64) -> [f32; 3] {
    let rn = (r / 255.0) as f32;
    let gn = (g / 255.0) as f32;
    let bn = (b / 255.0) as f32;
    let max = rn.max(gn).max(bn);
    let min = rn.min(gn).min(bn);
    let l = (max + min) * 0.5;
    if (max - min).abs() < 1e-6 {
        return [0.0, 0.0, l];
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };
    let h = if (max - rn).abs() < 1e-6 {
        ((gn - bn) / d + if gn < bn { 6.0 } else { 0.0 }) * 60.0
    } else if (max - gn).abs() < 1e-6 {
        ((bn - rn) / d + 2.0) * 60.0
    } else {
        ((rn - gn) / d + 4.0) * 60.0
    };
    [h.rem_euclid(360.0), s.clamp(0.0, 1.0), l.clamp(0.0, 1.0)]
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> u32 {
    let h = h.rem_euclid(360.0);
    let s = s.clamp(0.0, 1.0);
    let l = l.clamp(0.0, 1.0);
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    pack_rgb(
        ((r1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b1 + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}
