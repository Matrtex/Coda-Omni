// 海报级艺术字 16 种雕刻材质管线：精雕哥特熔金 3D 棱面、液态银铬、巴洛克烫金、干笔扫墨、黑曜石阴刻与打凹压印。
use super::{
    catalog::{ArtisticWordmarkId, WordmarkSurface, WordmarkTemplateSpec},
    geometry::{
        build_lightning_bolt_contour, build_sculpted_line, compute_bounds,
        contours_to_d2d_geometry, measure_line_width, Contour,
    },
    mood::{fnv1a64, lerp_rgb},
    render::{translate_matrix, RenderCtx, WordmarkRenderPalette},
    special::{
        draw_cyber_glitch_text, draw_cyber_hud_text, draw_cyber_wireframe_slice_text,
        draw_distressed_grunge_text, draw_neon_tube_text, draw_scratch_hand_text,
    },
};
use std::mem::ManuallyDrop;
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::*,
};
use windows_numerics::{Matrix3x2, Vector2};

/// 单行艺术字特效分发入口：所有材质均作用在真实变形后的字形矢量几何上。
#[allow(clippy::too_many_arguments)]
pub fn draw_styled_line(
    ctx: &RenderCtx<'_>,
    text: &str,
    cx: f32,
    baseline_y: f32,
    size_px: f32,
    spec: &WordmarkTemplateSpec,
    palette: WordmarkRenderPalette,
    seed_hash: u64,
) -> Result<()> {
    if text.trim().is_empty() {
        return Ok(());
    }
    match spec.surface {
        WordmarkSurface::Bevel3dWarm => {
            draw_chiseled_bevel_3d_warm(ctx, text, cx, baseline_y, size_px, spec, seed_hash)
        }
        WordmarkSurface::LiquidChrome => {
            draw_liquid_chrome(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::GoldLeafEmboss => {
            draw_gold_leaf_emboss(ctx, text, cx, baseline_y, size_px, spec, seed_hash)
        }
        WordmarkSurface::CyberGlitchRgb => {
            draw_cyber_glitch_text(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::CyberWireframeSlice => {
            draw_cyber_wireframe_slice_text(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::NeonTubeGlow => {
            draw_neon_tube_text(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::CyberHudScan => {
            draw_cyber_hud_text(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::ScratchDark => {
            draw_scratch_hand_text(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::DistressedGrunge => {
            draw_distressed_grunge_text(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::InkBrushSlash => {
            draw_ink_brush_slash(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::VintageHalation => {
            draw_vintage_silver_film(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::LetterpressObi => {
            draw_letterpress_deboss(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::ObsidianCarved => {
            draw_obsidian_carved(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::VerticalSheen => {
            draw_vertical_sheen(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
        WordmarkSurface::CleanMatte | WordmarkSurface::CassetteIndex => {
            draw_clean_matte(ctx, text, cx, baseline_y, size_px, spec, palette, seed_hash)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_clean_matte(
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
    let (sh_col, sh_a) = if palette.is_bright_backdrop {
        (0xFFFFFF, 0.42)
    } else {
        (0x000000, 0.48)
    };
    let sh = ctx.solid(sh_col, sh_a)?;
    ctx.with_transform(translate_matrix(0.0, 2.0), || {
        unsafe { ctx.dc.FillGeometry(&geo, &sh, None) };
        Ok(())
    })?;
    let ink = if palette.accent_linked {
        palette.accent_color
    } else {
        palette.primary_ink
    };
    let fill = ctx.solid(ink, 0.99)?;
    unsafe { ctx.dc.FillGeometry(&geo, &fill, None) };
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_vertical_sheen(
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
    let sh_col = if palette.is_bright_backdrop { 0xFFFFFF } else { 0x000000 };
    let sh = ctx.solid(sh_col, if palette.is_bright_backdrop { 0.34 } else { 0.46 })?;
    ctx.with_transform(translate_matrix(0.0, 1.8), || {
        unsafe { ctx.dc.FillGeometry(&geo, &sh, None) };
        Ok(())
    })?;

    let top_col = if palette.accent_linked {
        lerp_rgb(palette.accent_color, 0xFFFFFF, 0.24)
    } else {
        palette.primary_ink
    };
    let bot_col = if palette.accent_linked {
        palette.accent_color
    } else {
        palette.secondary_ink
    };
    let grad = ctx.linear_grad(
        Vector2 { X: cx, Y: sculpted.bounds.top },
        Vector2 { X: cx, Y: sculpted.bounds.bottom },
        &[(0.0, top_col, 1.0), (1.0, bot_col, 1.0)],
    )?;
    unsafe { ctx.dc.FillGeometry(&geo, &grad, None) };
    Ok(())
}

/// 致敬参考图 2（AC/DC 哥特棱面熔金 3D 浮雕）：PirataOne 锐角哥特字形 + 几何闪电 `/` + 4 层斜切铸铜壁 + 硬切受光棱面。
fn draw_chiseled_bevel_3d_warm(
    ctx: &RenderCtx<'_>,
    text: &str,
    cx: f32,
    baseline_y: f32,
    size_px: f32,
    spec: &WordmarkTemplateSpec,
    seed_hash: u64,
) -> Result<()> {
    let mut contours: Vec<Contour> = Vec::new();
    if text.contains('/') && text.chars().count() <= 12 {
        let mut parts = text.splitn(2, '/');
        let left_txt = parts.next().unwrap_or("").trim();
        let right_txt = parts.next().unwrap_or("").trim();
        let left_w = measure_line_width(ctx.fonts, left_txt, spec, size_px);
        let right_w = measure_line_width(ctx.fonts, right_txt, spec, size_px);
        let bolt_w = size_px * 0.38;
        let gap = size_px * 0.06;
        let total_w = left_w + right_w + bolt_w + gap * 2.0;
        let start_x = cx - total_w * 0.5;

        let left_g = build_sculpted_line(ctx.fonts, left_txt, start_x + left_w * 0.5, baseline_y, spec, size_px, seed_hash);
        let right_g = build_sculpted_line(
            ctx.fonts,
            right_txt,
            start_x + left_w + bolt_w + gap * 2.0 + right_w * 0.5,
            baseline_y,
            spec,
            size_px,
            seed_hash ^ 0x55,
        );
        contours.extend(left_g.contours);
        contours.push(build_lightning_bolt_contour(start_x + left_w + gap + bolt_w * 0.5, baseline_y, size_px));
        contours.extend(right_g.contours);
    } else {
        contours = build_sculpted_line(ctx.fonts, text, cx, baseline_y, spec, size_px, seed_hash).contours;
    }
    if contours.is_empty() {
        return Ok(());
    }

    let bounds = compute_bounds(&contours);
    let geo = contours_to_d2d_geometry(ctx.d2d_factory, &contours)?;
    let miter = ctx.miter_stroke()?;

    // 1. 紧凑深铜铸铁投影。
    let cast = ctx.solid(0x0A0402, 0.52)?;
    ctx.with_transform(translate_matrix(3.0, 4.2), || {
        unsafe { ctx.dc.FillGeometry(&geo, &cast, None) };
        Ok(())
    })?;

    // 2. 锐角 3D 金属铸壁（5 层斜切熔岩暗青铜）。
    for step in (1..=5).rev() {
        let t = step as f32 / 5.0;
        let wall = ctx.solid(lerp_rgb(0x9C2504, 0x3A0B02, t), 1.0)?;
        ctx.with_transform(translate_matrix(step as f32 * 0.58, step as f32 * 0.78), || {
            unsafe {
                ctx.dc.FillGeometry(&geo, &wall, None);
                ctx.dc.DrawGeometry(&geo, &wall, 1.8, &miter);
            }
            Ok(())
        })?;
    }

    // 3. 下半暗焰金属底面。
    let lower_face = ctx.linear_grad(
        Vector2 { X: bounds.left, Y: bounds.top },
        Vector2 { X: bounds.left + (bounds.right - bounds.left) * 0.25, Y: bounds.bottom },
        &[(0.0, 0xFF7A1A, 1.0), (0.52, 0xE03E09, 1.0), (1.0, 0x9E1F03, 1.0)],
    )?;
    unsafe { ctx.dc.FillGeometry(&geo, &lower_face, None) };

    // 4. 字形内几何遮罩硬切出上斜棱面明亮熔金受光区 + 棱脊镜面高光线。
    let h = (bounds.bottom - bounds.top).max(1.0);
    let ridge_y = bounds.top + h * 0.48;
    let upper_poly = contours_to_d2d_geometry(
        ctx.d2d_factory,
        &[Contour {
            points: vec![
                [bounds.left - 24.0, bounds.top - 24.0],
                [bounds.right + 24.0, bounds.top - 24.0],
                [bounds.right + 24.0, ridge_y - h * 0.08],
                [bounds.left - 24.0, ridge_y + h * 0.12],
            ],
            closed: true,
        }],
    )?;
    let upper_grad = ctx.linear_grad(
        Vector2 { X: bounds.left, Y: bounds.top },
        Vector2 { X: bounds.left, Y: ridge_y + h * 0.12 },
        &[(0.0, 0xFFF3A8, 1.0), (0.48, 0xFFB224, 1.0), (1.0, 0xFF6D14, 1.0)],
    )?;
    let inner_spec = ctx.solid(0xFFF6C2, 0.84)?;
    unsafe {
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: bounds,
            geometricMask: ManuallyDrop::new(Some(geo.clone().into())),
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        ctx.dc.PushLayer(&params, None);
        ManuallyDrop::drop(&mut params.geometricMask);
        ctx.dc.FillGeometry(&upper_poly, &upper_grad, None);
        let _ = ctx.draw_line(
            bounds.left - 12.0,
            ridge_y + h * 0.12,
            bounds.right + 12.0,
            ridge_y - h * 0.08,
            0xFFF9D6,
            0.70,
            1.1,
        );
        let _ = ctx.with_transform(translate_matrix(0.8, 0.8), || {
            ctx.dc.DrawGeometry(&geo, &inner_spec, 1.6, &miter);
            Ok(())
        });
        ctx.dc.PopLayer();
    }

    // 5. 外缘锐利金属精修边线。
    let crisp_rim = ctx.linear_grad(
        Vector2 { X: bounds.left, Y: bounds.top },
        Vector2 { X: bounds.left, Y: bounds.bottom },
        &[(0.0, 0xFFF5B3, 1.0), (0.50, 0xFF981A, 1.0), (1.0, 0x7D1B03, 1.0)],
    )?;
    unsafe { ctx.dc.DrawGeometry(&geo, &crisp_rim, 1.0, &miter) };
    Ok(())
}

/// 液态银铬 / 合成波地平线金属浮雕（叠加真实波浪字形轮廓变形 + 四芒星点高光）。
#[allow(clippy::too_many_arguments)]
fn draw_liquid_chrome(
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
    let is_synth = spec.id == ArtisticWordmarkId::SynthwaveChrome;
    let b = sculpted.bounds;

    for step in (1..=5).rev() {
        let t = step as f32 / 5.0;
        let col = if is_synth {
            lerp_rgb(0x741F7E, 0x150624, t)
        } else {
            lerp_rgb(0x3A4960, 0x0C1018, t)
        };
        let ext = ctx.solid(col, 1.0)?;
        ctx.with_transform(translate_matrix(step as f32 * 0.45, step as f32 * 0.72), || {
            unsafe {
                ctx.dc.FillGeometry(&geo, &ext, None);
                ctx.dc.DrawGeometry(&geo, &ext, 1.1, None);
            }
            Ok(())
        })?;
    }

    let stops = if is_synth {
        [
            (0.00, 0xFFFFFF, 1.0),
            (0.36, 0x66F4FF, 1.0),
            (0.52, 0x1E0D3D, 1.0),
            (0.72, 0xFF4EC2, 1.0),
            (1.00, 0xFFEAB5, 1.0),
        ]
    } else {
        [
            (0.00, 0xFFFFFF, 1.0),
            (0.36, 0xDDE8F7, 1.0),
            (0.52, 0x232F42, 1.0),
            (0.72, lerp_rgb(0xC0D3EA, palette.accent_color, 0.24), 1.0),
            (1.00, 0xF6FAFF, 1.0),
        ]
    };
    let face = ctx.linear_grad(
        Vector2 { X: cx, Y: b.top },
        Vector2 { X: cx, Y: b.bottom },
        &stops,
    )?;
    let rim = ctx.solid(0xFFFFFF, 0.85)?;
    unsafe {
        ctx.dc.FillGeometry(&geo, &face, None);
        ctx.dc.DrawGeometry(&geo, &rim, 0.85, None);
    }

    let w = (b.right - b.left).max(1.0);
    let h = (b.bottom - b.top).max(1.0);
    draw_specular_glint(ctx, b.left + w * 0.14, b.top + h * 0.16, 6.8)?;
    draw_specular_glint(ctx, b.right - w * 0.16, b.top + h * 0.62, 5.0)
}

fn draw_specular_glint(ctx: &RenderCtx<'_>, x: f32, y: f32, r: f32) -> Result<()> {
    ctx.draw_line(x - r, y, x + r, y, 0xFFFFFF, 0.92, (r * 0.18).max(1.0))?;
    ctx.draw_line(x, y - r, x, y + r, 0xFFFFFF, 0.92, (r * 0.18).max(1.0))?;
    ctx.fill_circle(x, y, r * 0.24, 0xFFFFFF, 1.0)
}

fn draw_gold_leaf_emboss(
    ctx: &RenderCtx<'_>,
    text: &str,
    cx: f32,
    baseline_y: f32,
    size_px: f32,
    spec: &WordmarkTemplateSpec,
    seed_hash: u64,
) -> Result<()> {
    let sculpted = build_sculpted_line(ctx.fonts, text, cx, baseline_y, spec, size_px, seed_hash);
    if sculpted.contours.is_empty() {
        return Ok(());
    }
    let geo = contours_to_d2d_geometry(ctx.d2d_factory, &sculpted.contours)?;
    for step in (1..=3).rev() {
        let ext = ctx.solid(lerp_rgb(0x7D5818, 0x241604, step as f32 / 3.0), 1.0)?;
        ctx.with_transform(translate_matrix(step as f32 * 0.45, step as f32 * 0.65), || {
            unsafe { ctx.dc.FillGeometry(&geo, &ext, None) };
            Ok(())
        })?;
    }
    let gold = ctx.linear_grad(
        Vector2 { X: cx, Y: sculpted.bounds.top },
        Vector2 { X: cx, Y: sculpted.bounds.bottom },
        &[
            (0.00, 0xFFF8DC, 1.0),
            (0.36, 0xEDC258, 1.0),
            (0.66, 0xA06E1B, 1.0),
            (1.00, 0xF9DF8E, 1.0),
        ],
    )?;
    let rim = ctx.solid(0xFFF6CC, 0.52)?;
    unsafe {
        ctx.dc.FillGeometry(&geo, &gold, None);
        ctx.dc.DrawGeometry(&geo, &rim, 0.65, None);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_letterpress_deboss(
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
    let sh = ctx.solid(0x000000, if palette.is_bright_backdrop { 0.26 } else { 0.72 })?;
    ctx.with_transform(translate_matrix(-0.8, -1.0), || {
        unsafe { ctx.dc.FillGeometry(&geo, &sh, None) };
        Ok(())
    })?;
    let rim = ctx.solid(0xFFFFFF, if palette.is_bright_backdrop { 0.55 } else { 0.25 })?;
    ctx.with_transform(translate_matrix(0.7, 1.0), || {
        unsafe { ctx.dc.FillGeometry(&geo, &rim, None) };
        Ok(())
    })?;
    let (t_col, b_col) = if palette.is_bright_backdrop {
        (0x1F1B18, 0x3D352E)
    } else {
        (0xF4EFE6, 0xD6CEC0)
    };
    let face = ctx.linear_grad(
        Vector2 { X: cx, Y: sculpted.bounds.top },
        Vector2 { X: cx, Y: sculpted.bounds.bottom },
        &[(0.0, t_col, 1.0), (1.0, b_col, 1.0)],
    )?;
    unsafe { ctx.dc.FillGeometry(&geo, &face, None) };
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_ink_brush_slash(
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
    let text_w = (sculpted.bounds.right - sculpted.bounds.left).max(size_px);
    let ink_tone = lerp_rgb(palette.accent_color, 0xD63B2F, 0.36);
    let mid_y = (sculpted.bounds.top + sculpted.bounds.bottom) * 0.5;
    let half_w = text_w * 0.60;
    let band_h = size_px * 0.42;

    for (k, alpha) in [0.28f32, 0.20, 0.14].into_iter().enumerate() {
        let kf = k as f32;
        let dy = (kf - 1.0) * band_h * 0.24;
        ctx.fill_polygon(
            &[
                [cx - half_w * (1.02 - kf * 0.08), mid_y + dy - band_h * 0.30],
                [cx + half_w * (1.06 - kf * 0.05), mid_y + dy - band_h * 0.56],
                [cx + half_w * (0.94 + kf * 0.04), mid_y + dy + band_h * 0.38],
                [cx - half_w * (1.08 - kf * 0.06), mid_y + dy + band_h * 0.48],
            ],
            ink_tone,
            alpha,
        )?;
    }
    ctx.draw_line(cx - half_w * 1.14, mid_y + band_h * 0.26, cx + half_w * 1.12, mid_y - band_h * 0.46, ink_tone, 0.50, 1.2)?;
    ctx.draw_line(cx - half_w * 0.92, mid_y + band_h * 0.46, cx + half_w * 1.18, mid_y - band_h * 0.22, ink_tone, 0.44, 1.0)?;

    for i in 0..7 {
        let h = fnv1a64(&format!("ink:{seed_hash}:{i}"));
        let dx = (((h & 0xFF) as f32 / 255.0) - 0.5) * half_w * 2.25;
        let dy = ((((h >> 8) & 0xFF) as f32 / 255.0) - 0.5) * band_h * 1.85;
        let r = 0.9 + (((h >> 16) & 0x3F) as f32 / 63.0) * 1.7;
        ctx.fill_circle(cx + dx, mid_y + dy, r, ink_tone, 0.58)?;
    }

    let geo = contours_to_d2d_geometry(ctx.d2d_factory, &sculpted.contours)?;
    let sh = ctx.solid(0x000000, 0.48)?;
    ctx.with_transform(translate_matrix(0.0, 2.0), || {
        unsafe { ctx.dc.FillGeometry(&geo, &sh, None) };
        Ok(())
    })?;
    let fill = ctx.solid(palette.primary_ink, 0.99)?;
    unsafe { ctx.dc.FillGeometry(&geo, &fill, None) };
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_vintage_silver_film(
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
    let sh = ctx.solid(0x000000, 0.46)?;
    ctx.with_transform(translate_matrix(0.0, 1.5), || {
        unsafe { ctx.dc.FillGeometry(&geo, &sh, None) };
        Ok(())
    })?;
    let ivory = if palette.is_bright_backdrop { 0x261E17 } else { 0xFFF6E4 };
    let fill = ctx.solid(ivory, 0.98)?;
    unsafe { ctx.dc.FillGeometry(&geo, &fill, None) };
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_obsidian_carved(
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
    let deep = ctx.solid(0x000000, 0.78)?;
    ctx.with_transform(translate_matrix(-1.4, -1.4), || {
        unsafe { ctx.dc.FillGeometry(&geo, &deep, None) };
        Ok(())
    })?;
    let rim = ctx.solid(0xFFFFFF, 0.58)?;
    ctx.with_transform(translate_matrix(1.1, 1.1), || {
        unsafe { ctx.dc.FillGeometry(&geo, &rim, None) };
        Ok(())
    })?;
    let face = ctx.linear_grad(
        Vector2 { X: cx, Y: sculpted.bounds.top },
        Vector2 { X: cx, Y: sculpted.bounds.bottom },
        &[
            (0.0, lerp_rgb(palette.primary_ink, 0xC4CDDB, 0.30), 1.0),
            (1.0, lerp_rgb(palette.primary_ink, 0x5D6678, 0.54), 1.0),
        ],
    )?;
    unsafe { ctx.dc.FillGeometry(&geo, &face, None) };
    Ok(())
}
