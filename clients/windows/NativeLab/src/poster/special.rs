// 海报级艺术字专项雕刻绘制：Korn 狂草撕裂、Green Day 做旧海报、赛博故障/镂空切面/冷阴极霓虹、RHCP 环形徽章、黑胶半弧与中文竖排朱砂印章。
use super::{
    catalog::WordmarkTemplateSpec,
    geometry::{
        apply_contour_deformation, build_sculpted_line, contours_to_d2d_geometry,
        extract_char_glyph, measure_line_width, Contour,
    },
    mood::{fnv1a64, lerp_rgb},
    render::{
        fit_text_size_px, rotate_matrix, translate_matrix, RenderCtx, WordmarkRenderPalette,
    },
};
use crate::paint::rect;
use std::{f32::consts::PI, mem::ManuallyDrop};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::*,
};
use windows_numerics::{Matrix3x2, Vector2};

/// 致敬参考图 1（Korn 狂草撕裂刻痕）：SedgwickAve 涂鸦笔刷 + 真实顶点锯齿撕裂变形 + 粗犷外缘干墨描边。
#[allow(clippy::too_many_arguments)]
pub fn draw_scratch_hand_text(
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
    let ink = if palette.accent_linked {
        palette.accent_color
    } else {
        palette.primary_ink
    };

    // 1. 粗犷干墨偏移残影（强化手写撕裂质感）。
    let rough = ctx.solid(ink, 0.72)?;
    let miter = ctx.miter_stroke()?;
    ctx.with_transform(translate_matrix(0.7, 0.6), || {
        unsafe { ctx.dc.DrawGeometry(&geo, &rough, 1.5, &miter) };
        Ok(())
    })?;

    // 2. 主体填充 + 锐利粗糙锯齿边沿。
    let fill = ctx.solid(ink, 0.99)?;
    unsafe {
        ctx.dc.FillGeometry(&geo, &fill, None);
        ctx.dc.DrawGeometry(&geo, &fill, 1.15, &miter);
    }

    let b = sculpted.bounds;
    let (w, h) = ((b.right - b.left).max(1.0), (b.bottom - b.top).max(1.0));
    for i in 0..5 {
        let hh = fnv1a64(&format!("korn:{seed_hash}:{i}"));
        let x0 = b.left + ((hh & 0xFF) as f32 / 255.0) * w;
        let y0 = b.top + (((hh >> 8) & 0xFF) as f32 / 255.0) * h;
        let dx = ((((hh >> 16) & 0xFF) as f32 / 255.0) - 0.5) * 9.0;
        let dy = ((((hh >> 24) & 0xFF) as f32 / 255.0) - 0.5) * 7.0;
        ctx.draw_line(x0, y0, x0 + dx, y0 + dy, palette.canvas_backdrop, 0.42, 0.9)?;
    }
    Ok(())
}

/// 致敬参考图 4（Green Day 粗犷做旧摇滚海报）：粗重模板块字 + 真实轮廓咬墨抖动 + 丝网印刷裂纹与飞白肌理。
#[allow(clippy::too_many_arguments)]
pub fn draw_distressed_grunge_text(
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
    let ink = if palette.accent_linked {
        palette.accent_color
    } else {
        palette.primary_ink
    };

    let sh = ctx.solid(0x000000, 0.34)?;
    ctx.with_transform(translate_matrix(0.0, 2.0), || {
        unsafe { ctx.dc.FillGeometry(&geo, &sh, None) };
        Ok(())
    })?;

    let fill = ctx.solid(ink, 0.99)?;
    unsafe { ctx.dc.FillGeometry(&geo, &fill, None) };

    // 在字形遮罩内部刻出丝网印刷飞白颗粒与斜向裂纹（仅落于字内，绝不弄脏封面背景！）。
    let b = sculpted.bounds;
    let w = (b.right - b.left).max(1.0);
    let h = (b.bottom - b.top).max(1.0);
    unsafe {
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: b,
            geometricMask: ManuallyDrop::new(Some(geo.into())),
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        ctx.dc.PushLayer(&params, None);
        ManuallyDrop::drop(&mut params.geometricMask);

        for i in 0..38 {
            let hh = fnv1a64(&format!("grunge_dot:{seed_hash}:{i}"));
            let px = b.left + ((hh & 0x3FF) as f32 / 1023.0) * w;
            let py = b.top + (((hh >> 10) & 0x3FF) as f32 / 1023.0) * h;
            let r = 0.75 + (((hh >> 20) & 0x3F) as f32 / 63.0) * 1.65;
            let _ = ctx.fill_circle(px, py, r, palette.canvas_backdrop, 0.76);
        }
        for i in 0..10 {
            let hh = fnv1a64(&format!("grunge_crack:{seed_hash}:{i}"));
            let x0 = b.left + ((hh & 0x3FF) as f32 / 1023.0) * w;
            let y0 = b.top + (((hh >> 10) & 0x3FF) as f32 / 1023.0) * h;
            let len = 8.0 + (((hh >> 20) & 0xFF) as f32 / 255.0) * 18.0;
            let ang = ((((hh >> 28) & 0xFF) as f32 / 255.0) - 0.5) * 1.2;
            let (s, c) = ang.sin_cos();
            let _ = ctx.draw_line(x0, y0, x0 + c * len, y0 + s * len, palette.canvas_backdrop, 0.72, 1.15);
        }
        ctx.dc.PopLayer();
    }
    Ok(())
}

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

/// 新东京赛博镂空切面：背后矢量镂空线框叠影 + 斜切位错断层 + 激光切缝线 + 对角十字准星。
#[allow(clippy::too_many_arguments)]
pub fn draw_cyber_wireframe_slice_text(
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
    let accent = palette.accent_color;
    let miter = ctx.miter_stroke()?;

    // 1. 背后精密矢量镂空线框叠影。
    let wire = ctx.solid(accent, 0.64)?;
    ctx.with_transform(translate_matrix(4.8, 3.8), || {
        unsafe { ctx.dc.DrawGeometry(&geo, &wire, 1.15, &miter) };
        Ok(())
    })?;

    // 2. 前景高反差冷白斜切错层。
    let h = (b.bottom - b.top).max(1.0);
    let cut_l = b.top + h * 0.54;
    let cut_r = b.top + h * 0.40;
    let top_mask = contours_to_d2d_geometry(
        ctx.d2d_factory,
        &[Contour {
            points: vec![
                [b.left - 36.0, b.top - 36.0],
                [b.right + 36.0, b.top - 36.0],
                [b.right + 36.0, cut_r],
                [b.left - 36.0, cut_l],
            ],
            closed: true,
        }],
    )?;
    let bot_mask = contours_to_d2d_geometry(
        ctx.d2d_factory,
        &[Contour {
            points: vec![
                [b.left - 36.0, cut_l + 1.5],
                [b.right + 36.0, cut_r + 1.5],
                [b.right + 36.0, b.bottom + 36.0],
                [b.left - 36.0, b.bottom + 36.0],
            ],
            closed: true,
        }],
    )?;
    let core = ctx.linear_grad(
        Vector2 { X: cx, Y: b.top },
        Vector2 { X: cx, Y: b.bottom },
        &[(0.0, 0xFFFFFF, 1.0), (1.0, lerp_rgb(0xFFFFFF, accent, 0.25), 1.0)],
    )?;
    for (mask, dx) in [(top_mask, 2.8f32), (bot_mask, -2.1f32)] {
        unsafe {
            let mut params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: rect(b.left - 40.0, b.top - 40.0, (b.right - b.left) + 80.0, h + 80.0),
                geometricMask: ManuallyDrop::new(Some(mask.into())),
                maskTransform: Matrix3x2::identity(),
                opacity: 1.0,
                ..Default::default()
            };
            ctx.dc.PushLayer(&params, None);
            ManuallyDrop::drop(&mut params.geometricMask);
            let _ = ctx.with_transform(translate_matrix(dx, 0.0), || {
                ctx.dc.FillGeometry(&geo, &core, None);
                Ok(())
            });
            ctx.dc.PopLayer();
        }
    }

    // 3. 锐利激光切缝线 + 工业十字准星。
    ctx.draw_line(b.left - 11.0, cut_l + 0.8, b.right + 11.0, cut_r + 0.8, accent, 0.94, 1.3)?;
    for (px, py) in [(b.left - 12.0, b.top + 3.0), (b.right + 12.0, b.bottom - 2.0)] {
        ctx.draw_line(px - 3.8, py, px + 3.8, py, accent, 0.78, 1.0)?;
        ctx.draw_line(px, py - 3.8, px, py + 3.8, accent, 0.78, 1.0)?;
    }
    Ok(())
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

/// 致敬参考图 5（RHCP 环形徽章图腾）：逐字沿圆周切线精准排布 + 中央锐利几何八芒星徽章。
pub fn draw_circular_emblem_wordmark(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    title: &str,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
) -> Result<()> {
    let cx = width * 0.5;
    let cy = height * 0.5;
    let ink = if palette.accent_linked { palette.accent_color } else { palette.primary_ink };
    let outer_r = (width * 0.24).min(height * 0.44).max(38.0);
    let text_r = outer_r * 0.74;
    let badge = format!("{}  ·  ", title.to_uppercase());

    let circumference = 2.0 * PI * text_r;
    let mut size_px = (outer_r * 0.34).clamp(11.0, 19.0);
    let measured = measure_line_width(ctx.fonts, &badge, spec, size_px).max(1.0);
    if measured > circumference * 0.92 {
        size_px *= (circumference * 0.92) / measured;
    }
    let glyphs: Vec<_> = badge
        .chars()
        .map(|ch| extract_char_glyph(ctx.fonts, ch, spec, size_px))
        .collect();
    let total_adv: f32 = glyphs.iter().map(|g| g.advance).sum::<f32>().max(1.0);
    let angle_scale = (2.0 * PI) / total_adv;

    let fill = ctx.solid(ink, 0.99)?;
    let shadow = ctx.solid(0x000000, 0.44)?;
    let mut acc_adv = 0.0f32;
    for g in glyphs {
        let mid_adv = acc_adv + g.advance * 0.5;
        let theta = -PI * 0.5 + mid_adv * angle_scale;
        if !g.contours.is_empty() {
            let geo = contours_to_d2d_geometry(ctx.d2d_factory, &g.contours)?;
            let gx = cx + text_r * theta.cos();
            let gy = cy + text_r * theta.sin();
            let local = translate_matrix(-g.advance * 0.5, size_px * 0.32)
                * rotate_matrix(theta + PI * 0.5)
                * translate_matrix(gx, gy);
            ctx.with_transform(local * translate_matrix(0.0, 1.4), || {
                unsafe { ctx.dc.FillGeometry(&geo, &shadow, None) };
                Ok(())
            })?;
            ctx.with_transform(local, || {
                unsafe { ctx.dc.FillGeometry(&geo, &fill, None) };
                Ok(())
            })?;
        }
        acc_adv += g.advance;
    }

    // 中央几何八芒星图腾。
    let arm_len = outer_r * 0.48;
    let arm_w = (outer_r * 0.145).clamp(4.5, 8.5);
    for k in 0..4 {
        let rad = (k as f32 * 45.0).to_radians();
        let (dx, dy) = (rad.cos() * arm_len, rad.sin() * arm_len);
        ctx.draw_line(cx - dx, cy - dy, cx + dx, cy + dy, ink, 0.99, arm_w)?;
    }
    ctx.fill_circle(cx, cy, arm_w * 0.72, ink, 0.99)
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

/// 东方美学：中文竖排行楷/碑刻 + 极细左翼宣纸界线 + 雕石毛边朱砂方印章。
pub fn draw_vertical_cjk_seal_wordmark(
    ctx: &RenderCtx<'_>,
    width: f32,
    height: f32,
    title: &str,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    let chars: Vec<char> = title.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.is_empty() {
        return Ok(());
    }
    let cx = width * 0.5;
    let ink = if palette.accent_linked { palette.accent_color } else { palette.primary_ink };
    let two_cols = chars.len() >= 5;
    let split = chars.len().div_ceil(2);
    let col1 = if two_cols { &chars[..split] } else { &chars[..] };
    let col2: &[char] = if two_cols { &chars[split..] } else { &[] };
    let max_rows = col1.len().max(col2.len()).max(1);

    let char_size = ((height * 0.86) / (max_rows as f32 * 1.16)).clamp(18.0, 30.0);
    let row_step = char_size * 1.14;
    let col_gap = char_size * 1.48;

    let draw_col = |items: &[char], col_x: f32, y_off: f32| -> Result<()> {
        let col_h = items.len() as f32 * row_step;
        let start_y = (height - col_h) * 0.5 + char_size * 0.84 + y_off;
        for (idx, &ch) in items.iter().enumerate() {
            let sz = if idx == 0 { char_size * 1.10 } else { char_size };
            let sculpted = build_sculpted_line(ctx.fonts, &ch.to_string(), col_x, start_y + idx as f32 * row_step, spec, sz, seed_hash ^ idx as u64);
            if sculpted.contours.is_empty() {
                continue;
            }
            let geo = contours_to_d2d_geometry(ctx.d2d_factory, &sculpted.contours)?;
            let sh = ctx.solid(0x000000, 0.44)?;
            ctx.with_transform(translate_matrix(0.0, 1.8), || {
                unsafe { ctx.dc.FillGeometry(&geo, &sh, None) };
                Ok(())
            })?;
            let fill = ctx.solid(ink, 0.99)?;
            unsafe { ctx.dc.FillGeometry(&geo, &fill, None) };
        }
        Ok(())
    };

    if !two_cols {
        draw_col(col1, cx, 0.0)?;
    } else {
        draw_col(col1, cx + col_gap * 0.46, -3.0)?;
        draw_col(col2, cx - col_gap * 0.46, 5.0)?;
    }

    let guide_x = if two_cols {
        cx - col_gap * 0.46 - char_size * 0.82
    } else {
        cx - char_size * 0.86
    };
    let guide_h = max_rows as f32 * row_step * 0.72;
    ctx.draw_line(guide_x, height * 0.5 - guide_h * 0.5, guide_x, height * 0.5 + guide_h * 0.5, ink, 0.25, 0.8)?;

    // 雕石粗糙朱砂方印章（真实边界微残石刻变形）。
    let seal_s = (char_size * 0.64).clamp(15.0, 21.0);
    let seal_l = if two_cols {
        cx + col_gap * 0.46 + char_size * 0.72
    } else {
        cx + char_size * 0.76
    };
    let seal_t = height * 0.5 + (max_rows as f32 * row_step * 0.5) - seal_s * 1.15;
    let mut seal_box = vec![Contour {
        points: vec![
            [seal_l, seal_t],
            [seal_l + seal_s, seal_t],
            [seal_l + seal_s, seal_t + seal_s],
            [seal_l, seal_t + seal_s],
        ],
        closed: true,
    }];
    apply_contour_deformation(
        &mut seal_box,
        rect(seal_l, seal_t, seal_s, seal_s),
        super::catalog::GlyphDeform::DistressedGrunge,
        seal_s * 0.7,
        seed_hash ^ 0x5EA1,
    );
    let seal_geo = contours_to_d2d_geometry(ctx.d2d_factory, &seal_box)?;
    let seal_brush = ctx.solid(0xD1362A, 0.96)?;
    unsafe { ctx.dc.FillGeometry(&seal_geo, &seal_brush, None) };

    let inner = rect(seal_l + 1.8, seal_t + 1.8, seal_s - 3.6, seal_s - 3.6);
    let border = ctx.solid(0xFFF2EC, 0.88)?;
    unsafe { ctx.dc.DrawRectangle(&inner, &border, 0.85, None) };

    let glyph = build_sculpted_line(ctx.fonts, "乐", seal_l + seal_s * 0.5, seal_t + seal_s * 0.72, spec, seal_s * 0.58, seed_hash);
    if !glyph.contours.is_empty() {
        let g = contours_to_d2d_geometry(ctx.d2d_factory, &glyph.contours)?;
        let gb = ctx.solid(0xFDF5EE, 0.98)?;
        unsafe { ctx.dc.FillGeometry(&g, &gb, None) };
    }
    Ok(())
}
