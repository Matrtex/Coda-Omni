// 歌手艺术字单行、双行、半弧、电影字幕与双词拼贴构图。
pub use super::ctx::{rotate_matrix, scale_matrix, translate_matrix, RenderCtx, WordmarkRenderPalette};
use super::{
    catalog::{WordmarkGlyphStyle, WordmarkLayout, WordmarkSurface, WordmarkTemplateSpec},
    effects::draw_styled_line,
    fonts::PosterFontBank,
    geometry::{build_sculpted_line, contours_to_d2d_geometry, measure_line_width},
    mood::fnv1a64,
    resolver::ResolvedWordmarkPlan,
    special::draw_arch_crest_wordmark,
};
use crate::paint::rect;
use windows::core::Result;

pub fn format_wordmark_text(raw: &str, spec: &WordmarkTemplateSpec) -> String {
    let clean: String = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if spec.uppercase {
        clean.to_uppercase()
    } else {
        clean
    }
}

/// 二分求最大适配字号，保证任意长度标题完整落入安全区不裁切。
pub fn fit_text_size_px(
    fonts: &PosterFontBank,
    text: &str,
    spec: &WordmarkTemplateSpec,
    max_width: f32,
    min_size: f32,
    max_size: f32,
) -> f32 {
    if text.is_empty() || max_width <= 4.0 {
        return min_size;
    }
    if measure_line_width(fonts, text, spec, max_size) <= max_width {
        return max_size;
    }
    let mut lo = min_size;
    let mut hi = max_size;
    for _ in 0..10 {
        let mid = (lo + hi) * 0.5;
        if measure_line_width(fonts, text, spec, mid) <= max_width {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

/// 将标题按视觉平衡智能拆为两行（对齐 David Bowie 几何双行叠排）。
pub fn split_balanced_two_lines(text: &str) -> (String, String) {
    let words: Vec<&str> = text.split(' ').filter(|s| !s.is_empty()).collect();
    if words.len() == 2 {
        return (words[0].to_owned(), words[1].to_owned());
    }
    if words.len() > 2 {
        let mut best_idx = 1usize;
        let mut best_diff = usize::MAX;
        for i in 1..words.len() {
            let l_len = words[..i].join(" ").chars().count();
            let r_len = words[i..].join(" ").chars().count();
            let diff = l_len.abs_diff(r_len);
            if diff < best_diff {
                best_diff = diff;
                best_idx = i;
            }
        }
        return (words[..best_idx].join(" "), words[best_idx..].join(" "));
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() >= 4 {
        let mid = chars.len().div_ceil(2);
        return (
            chars[..mid].iter().collect(),
            chars[mid..].iter().collect(),
        );
    }
    (text.to_owned(), String::new())
}

/// 统一艺术字绘制入口（写入离线缓存位图时仅调用一次）。
pub fn draw_wordmark(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    title: &str,
    plan: &ResolvedWordmarkPlan,
    palette: WordmarkRenderPalette,
) -> Result<()> {
    if width <= 4.0 || height <= 4.0 || title.trim().is_empty() {
        return Ok(());
    }
    let spec = plan.template;
    let display = format_wordmark_text(title, spec);
    let safe_w = width * 0.90;

    match spec.layout {
        WordmarkLayout::ArchCrest => {
            draw_arch_crest_wordmark(ctx, width, height, &display, spec, palette)
        }
        WordmarkLayout::DualLineStack => {
            draw_dual_line_stack(ctx, width, height, safe_w, &display, spec, palette, plan.seed_hash)
        }
        WordmarkLayout::FramedCinema => {
            draw_editorial_accented(ctx, width, height, safe_w, &display, spec, palette, plan.seed_hash)
        }
        WordmarkLayout::CutoutBlocks => {
            draw_zine_cutout_blocks(ctx, width, height, safe_w, &display, spec, palette, plan.seed_hash)
        }
        WordmarkLayout::SingleLine => {
            draw_single_line(ctx, width, height, safe_w, &display, spec, palette, plan.seed_hash)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_single_line(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    safe_w: f32,
    display: &str,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let cx = width * 0.5;
    let max_base = ((height * 0.72) / spec.scale_y.max(1.0)).clamp(24.0, 56.0);
    let final_size = fit_text_size_px(ctx.fonts, display, spec, safe_w, 18.0, max_base);
    let baseline_y = final_size * 0.34;

    let transform = scale_matrix(1.0, spec.scale_y) * translate_matrix(cx, height * 0.5);
    ctx.with_transform(transform, || {
        draw_styled_line(ctx, display, 0.0, baseline_y, final_size, spec, palette, seed_hash)
    })?;

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_dual_line_stack(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    safe_w: f32,
    display: &str,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let (line1, line2) = split_balanced_two_lines(display);
    if line2.is_empty() {
        return draw_single_line(ctx, width, height, safe_w, &line1, spec, palette, seed_hash);
    }
    let cx = width * 0.5;
    let max_line = (height * 0.44).clamp(20.0, 44.0);
    let s1 = fit_text_size_px(ctx.fonts, &line1, spec, safe_w * 0.86, 16.0, max_line);
    let s2 = fit_text_size_px(ctx.fonts, &line2, spec, safe_w * 0.86, 16.0, max_line);
    let unified = s1.min(s2);
    let step = unified * 0.96;
    let y1 = height * 0.5 - step * 0.14;
    let y2 = y1 + step;

    draw_styled_line(ctx, &line1, cx, y1, unified, spec, palette, seed_hash)?;
    draw_styled_line(ctx, &line2, cx, y2, unified, spec, palette, seed_hash ^ 0x5A5A_5A5A)
}

#[allow(clippy::too_many_arguments)]
fn draw_editorial_accented(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    safe_w: f32,
    display: &str,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let cx = width * 0.5;
    let max_h = height * 0.46;
    let fitted = fit_text_size_px(ctx.fonts, display, spec, safe_w * 0.84, 16.0, max_h);
    let text_w = measure_line_width(ctx.fonts, display, spec, fitted).min(safe_w * 0.84);
    let accent_ink = if palette.accent_linked {
        palette.accent_color
    } else {
        palette.primary_ink
    };

    match spec.surface {
        WordmarkSurface::CyberHudScan => {
            let half_w = (width * 0.46).min((text_w * 0.5 + 20.0).max(86.0));
            let (l, r, t, b, c) = (cx - half_w, cx + half_w, height * 0.16, height * 0.84, 11.0);
            for (x0, y0, x1, y1) in [
                (l, t, l + c, t), (l, t, l, t + c),
                (r, t, r - c, t), (r, t, r, t + c),
                (l, b, l + c, b), (l, b, l, b - c),
                (r, b, r - c, b), (r, b, r, b - c),
            ] {
                ctx.draw_line(x0, y0, x1, y1, accent_ink, 0.80, 1.4)?;
            }
            for k in -2..=2 {
                let tx = cx + k as f32 * 14.0;
                ctx.draw_line(tx, t, tx, t + 3.5, accent_ink, 0.40, 0.9)?;
            }
        }
        WordmarkSurface::VintageHalation => {
            let half_r = (width * 0.42).min((text_w * 0.56).max(94.0));
            ctx.draw_line(cx - half_r, height * 0.20, cx + half_r, height * 0.20, palette.primary_ink, 0.28, 0.8)?;
            ctx.draw_line(cx - half_r, height * 0.80, cx + half_r, height * 0.80, palette.primary_ink, 0.28, 0.8)?;
            for sx in [cx - half_r - 6.0, cx + half_r + 3.5] {
                ctx.fill_rect(rect(sx, height * 0.36, 2.5, height * 0.10), palette.primary_ink, 0.34)?;
                ctx.fill_rect(rect(sx, height * 0.54, 2.5, height * 0.10), palette.primary_ink, 0.34)?;
            }
        }
        _ => unreachable!(),
    }

    draw_styled_line(ctx, display, cx, height * 0.5 + fitted * 0.34, fitted, spec, palette, seed_hash)
}

#[allow(clippy::too_many_arguments)]
fn draw_zine_cutout_blocks(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    safe_w: f32,
    display: &str,
    spec: &WordmarkTemplateSpec,
    _palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let raw_words: Vec<&str> = display.split(' ').filter(|s| !s.is_empty()).collect();
    let tokens: Vec<String> = if raw_words.len() >= 2 {
        raw_words.into_iter().take(4).map(str::to_owned).collect()
    } else {
        let chars: Vec<char> = display.chars().collect();
        if chars.len() >= 4 {
            let mid = chars.len().div_ceil(2);
            vec![chars[..mid].iter().collect(), chars[mid..].iter().collect()]
        } else {
            vec![display.to_owned()]
        }
    };
    let joined = tokens.join("  ");
    let fitted = fit_text_size_px(ctx.fonts, &joined, spec, safe_w * 0.82, 16.0, height * 0.42);
    let pad_x = 11.0;
    let gap = 7.5;
    let widths: Vec<f32> = tokens
        .iter()
        .map(|t| measure_line_width(ctx.fonts, t, spec, fitted) + pad_x * 2.0)
        .collect();
    let total_w: f32 = widths.iter().sum::<f32>() + gap * tokens.len().saturating_sub(1) as f32;
    let mut cursor_x = width * 0.5 - total_w * 0.5;
    let cy = height * 0.52;
    let box_h = fitted * 1.24;

    for (idx, token) in tokens.iter().enumerate() {
        let bw = widths[idx];
        let h = fnv1a64(&format!("cutout:{seed_hash}:{idx}:{token}"));
        let deg = (((h & 0xFF) as f32 / 255.0) - 0.5) * 7.2;
        let dy = ((((h >> 8) & 0xFF) as f32 / 255.0) - 0.5) * 4.8;
        let inverted = idx % 2 == 0;
        let (bg, fg) = if inverted { (0xF4EFE6, 0x14151B) } else { (0x121318, 0xF4EFE6) };
        let j1 = ((((h >> 12) & 0x1F) as f32 / 31.0) - 0.5) * 3.0;
        let j2 = ((((h >> 18) & 0x1F) as f32 / 31.0) - 0.5) * 3.0;

        let tf = rotate_matrix(deg.to_radians()) * translate_matrix(cursor_x + bw * 0.5, cy + dy);
        ctx.with_transform(tf, || {
            let shadow_pts = [
                [-bw * 0.5 + j1 + 1.5, -box_h * 0.5 + 2.5],
                [bw * 0.5 + 1.5, -box_h * 0.5 + j2 + 2.5],
                [bw * 0.5 - j1 + 1.5, box_h * 0.5 + 2.5],
                [-bw * 0.5 + 1.5, box_h * 0.5 - j2 + 2.5],
            ];
            ctx.fill_polygon(&shadow_pts, 0x000000, 0.38)?;
            let paper = [
                [-bw * 0.5 + j1, -box_h * 0.5],
                [bw * 0.5, -box_h * 0.5 + j2],
                [bw * 0.5 - j1, box_h * 0.5],
                [-bw * 0.5, box_h * 0.5 - j2],
            ];
            ctx.fill_polygon(&paper, bg, 0.96)?;
            let mut token_spec = *spec;
            token_spec.glyph = if inverted {
                WordmarkGlyphStyle::HeavyPoster
            } else {
                WordmarkGlyphStyle::TallSerif
            };
            let sculpted = build_sculpted_line(ctx.fonts, token, 0.0, fitted * 0.34, &token_spec, fitted, seed_hash ^ idx as u64);
            let geo = contours_to_d2d_geometry(ctx.d2d_factory, &sculpted.contours)?;
            let b = ctx.solid(fg, 0.98)?;
            unsafe { ctx.dc.FillGeometry(&geo, &b, None) };
            Ok(())
        })?;
        cursor_x += bw + gap;
    }
    Ok(())
}
