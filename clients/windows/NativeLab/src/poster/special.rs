// 赛博故障、霓虹管、终端与黑胶弧形铭标的轮廓绘制。
use super::{
    catalog::WordmarkTemplateSpec,
    geometry::{
        build_sculpted_line, contours_to_d2d_geometry,
        extract_char_glyph, Contour,
    },
    mood::lerp_rgb,
    render::{
        fit_text_size_px, rotate_matrix, translate_matrix, RenderCtx, WordmarkRenderPalette,
    },
};
use crate::paint::rect;
use std::f32::consts::PI;
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::*,
};
use windows_numerics::Vector2;

/// 赛博故障双色错位（Audiowide + 斜切字形轮廓 + 青/品红 RGB 色差 + 多段水平切片 + 遥测刻度线）。
#[allow(clippy::too_many_arguments)]
pub fn draw_cyber_glitch_text(
    ctx: &RenderCtx<'_>,
    text: &str,
    cx: f32,
    baseline_y: f32,
    size_px: f32,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let sculpted = build_sculpted_line(ctx.fonts, text, cx, baseline_y, spec, size_px, seed_hash);
    if sculpted.contours.is_empty() {
        return Ok(());
    }
    let geo = contours_to_d2d_geometry(ctx.d2d_factory, &sculpted.contours)?;
    let b = sculpted.bounds;
    let shift = (size_px * 0.048).max(2.2);

    let cyan = ctx.solid(0x00F0FF, 0.82)?;
    ctx.with_transform(translate_matrix(-shift, -0.8), || {
        unsafe { ctx.dc.FillGeometry(&geo, &cyan, None) };
        Ok(())
    })?;
    let magenta = ctx.solid(0xFF2079, 0.82)?;
    ctx.with_transform(translate_matrix(shift, 0.9), || {
        unsafe { ctx.dc.FillGeometry(&geo, &magenta, None) };
        Ok(())
    })?;

    let core_bot = if palette.accent_linked {
        lerp_rgb(0xFFFFFF, palette.accent_color, 0.36)
    } else {
        0xE8FAFF
    };
    let core = ctx.linear_grad(
        Vector2 { X: cx, Y: b.top },
        Vector2 { X: cx, Y: b.bottom },
        &[(0.0, 0xFFFFFF, 1.0), (1.0, core_bot, 1.0)],
    )?;
    unsafe { ctx.dc.FillGeometry(&geo, &core, None) };

    let h = (b.bottom - b.top).max(1.0);
    for (y_frac, h_frac, dx) in [(0.24f32, 0.11f32, -shift * 1.3), (0.58f32, 0.12f32, shift * 1.5)] {
        let clip_r = rect(b.left - 16.0, b.top + h * y_frac, (b.right - b.left) + 32.0, (h * h_frac).max(2.2));
        unsafe { ctx.dc.PushAxisAlignedClip(&clip_r, D2D1_ANTIALIAS_MODE_ALIASED) };
        let res = ctx.with_transform(translate_matrix(dx, 0.0), || {
            unsafe { ctx.dc.FillGeometry(&geo, &core, None) };
            Ok(())
        });
        unsafe { ctx.dc.PopAxisAlignedClip() };
        res?;
    }

    let tick_col = if palette.accent_linked { palette.accent_color } else { 0x00F0FF };
    let half_w = ((b.right - b.left) * 0.48).min(cx * 0.84);
    let bar_y = b.bottom + 6.5;
    ctx.draw_line(cx - half_w, bar_y, cx - half_w * 0.18, bar_y, tick_col, 0.85, 1.4)?;
    ctx.draw_line(cx + half_w * 0.14, bar_y, cx + half_w * 0.78, bar_y, tick_col, 0.85, 1.4)?;
    ctx.fill_circle(cx + half_w * 0.92, bar_y, 1.6, tick_col, 0.90)
}

/// 冷阴极玻璃霓虹灯管（基于 Monoton / 强性格字形真实矢量轮廓描边：外扩散冷晕 + 暗管腔 + 饱和管壁 + 白炽灯丝）。
#[allow(clippy::too_many_arguments)]
pub fn draw_neon_tube_text(
    ctx: &RenderCtx<'_>,
    text: &str,
    cx: f32,
    baseline_y: f32,
    size_px: f32,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let sculpted = build_sculpted_line(ctx.fonts, text, cx, baseline_y, spec, size_px, seed_hash);
    if sculpted.contours.is_empty() {
        return Ok(());
    }
    let geo = contours_to_d2d_geometry(ctx.d2d_factory, &sculpted.contours)?;
    let round = ctx.round_stroke()?;
    let neon = palette.accent_color;

    let ambient = ctx.solid(neon, 0.13)?;
    let halo = ctx.solid(neon, 0.30)?;
    let cavity = ctx.solid(lerp_rgb(palette.canvas_backdrop, neon, 0.22), 0.92)?;
    let wall = ctx.solid(neon, 0.96)?;
    let filament = ctx.solid(lerp_rgb(0xFFFFFF, neon, 0.16), 1.0)?;

    unsafe {
        ctx.dc.DrawGeometry(&geo, &ambient, 9.2, &round);
        ctx.dc.DrawGeometry(&geo, &halo, 4.6, &round);
        ctx.dc.FillGeometry(&geo, &cavity, None);
        ctx.dc.DrawGeometry(&geo, &wall, 2.3, &round);
        ctx.dc.DrawGeometry(&geo, &filament, 0.95, &round);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub fn draw_cyber_hud_text(
    ctx: &RenderCtx<'_>,
    text: &str,
    cx: f32,
    baseline_y: f32,
    size_px: f32,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let sculpted = build_sculpted_line(ctx.fonts, text, cx, baseline_y, spec, size_px, seed_hash);
    if sculpted.contours.is_empty() {
        return Ok(());
    }
    let geo = contours_to_d2d_geometry(ctx.d2d_factory, &sculpted.contours)?;
    let hud_ink = if palette.accent_linked { palette.accent_color } else { 0x6EF7FF };
    let glow = ctx.solid(hud_ink, 0.26)?;
    let main = ctx.solid(lerp_rgb(0xFFFFFF, hud_ink, 0.42), 0.98)?;
    unsafe {
        ctx.dc.DrawGeometry(&geo, &glow, 2.8, None);
        ctx.dc.FillGeometry(&geo, &main, None);
    }
    let b = sculpted.bounds;
    let step = (size_px * 0.09).max(2.8);
    let mut y = b.top;
    while y < b.bottom {
        ctx.draw_line(b.left - 4.0, y, b.right + 4.0, y, palette.canvas_backdrop, 0.36, 0.9)?;
        y += step;
    }
    Ok(())
}

/// 黑胶唱片半弧顶拱徽章 + 同心微光音轨弧线。
pub fn draw_arch_crest_wordmark(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    title: &str,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
) -> Result<()> {
    let cx = width * 0.5;
    let arch_r = (width * 0.44).min(height * 1.48).max(112.0);
    let center_y = height * 0.24 + arch_r;
    let ink = if palette.accent_linked { palette.accent_color } else { palette.primary_ink };

    let span_rad = 98.0f32.to_radians();
    let arc_len = arch_r * span_rad;
    let size_px = fit_text_size_px(ctx.fonts, title, spec, arc_len * 0.88, 18.0, 34.0);
    let glyphs: Vec<_> = title
        .chars()
        .map(|ch| extract_char_glyph(ctx.fonts, ch, spec, size_px))
        .collect();
    let total_adv: f32 = glyphs.iter().map(|g| g.advance).sum::<f32>().max(1.0);
    let used_span = (total_adv / arch_r).min(span_rad);
    let start_theta = -PI * 0.5 - used_span * 0.5;

    let fill = ctx.solid(ink, 0.99)?;
    let shadow = ctx.solid(0x000000, 0.42)?;
    let mut acc = 0.0f32;
    for g in glyphs {
        let mid = acc + g.advance * 0.5;
        let theta = start_theta + (mid / total_adv) * used_span;
        if !g.contours.is_empty() {
            let geo = contours_to_d2d_geometry(ctx.d2d_factory, &g.contours)?;
            let gx = cx + arch_r * theta.cos();
            let gy = center_y + arch_r * theta.sin();
            let local = translate_matrix(-g.advance * 0.5, size_px * 0.24)
                * rotate_matrix(theta + PI * 0.5)
                * translate_matrix(gx, gy);
            ctx.with_transform(local * translate_matrix(0.0, 1.8), || {
                unsafe { ctx.dc.FillGeometry(&geo, &shadow, None) };
                Ok(())
            })?;
            ctx.with_transform(local, || {
                unsafe { ctx.dc.FillGeometry(&geo, &fill, None) };
                Ok(())
            })?;
        }
        acc += g.advance;
    }

    // 同心黑胶微光音轨弧线 + 居中圆点。
    for dr in [size_px * 0.52, size_px * 0.72, size_px * 0.92] {
        let ir = (arch_r - dr).max(40.0);
        let mut pts = Vec::with_capacity(25);
        for s in 0..=24 {
            let a = (-90.0 - 34.0 + 68.0 * (s as f32 / 24.0)).to_radians();
            pts.push([cx + ir * a.cos(), center_y + ir * a.sin()]);
        }
        let arc_geo = contours_to_d2d_geometry(
            ctx.d2d_factory,
            &[Contour { points: pts, closed: false }],
        )?;
        let groove = ctx.linear_grad(
            Vector2 { X: cx - ir * 0.6, Y: center_y - ir },
            Vector2 { X: cx + ir * 0.6, Y: center_y - ir },
            &[(0.0, ink, 0.08), (0.5, ink, 0.56), (1.0, ink, 0.08)],
        )?;
        unsafe { ctx.dc.DrawGeometry(&arc_geo, &groove, 0.95, None) };
    }
    ctx.fill_circle(cx, center_y - arch_r + size_px * 1.10, 2.2, ink, 0.78)
}
