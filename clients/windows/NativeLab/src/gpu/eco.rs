// 节能玻璃模式：使用纯 Direct2D 轻量半透明磨砂层替代多通道实时折射模糊，零 D3D11 模糊通道与管线切换。
use crate::{
    glass::Variant,
    paint::{rgba, squircle_inset, squircle_path, Rect},
};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::Vector2;

pub(super) fn draw(
    dc: &ID2D1DeviceContext,
    rect: Rect,
    radius: f32,
    light: bool,
    opacity: f32,
    variant: Variant,
    press: f32,
) -> Result<()> {
    let opacity = opacity.clamp(0.0, 1.0);
    let w = rect.right - rect.left;
    let h = rect.bottom - rect.top;
    if opacity <= 0.001 || w <= 0.5 || h <= 0.5 {
        return Ok(());
    }
    let press = press.clamp(0.0, 1.0);
    let r = if radius < 0.0 {
        0.5 * w.min(h)
    } else {
        radius.min(0.5 * w.min(h))
    };
    unsafe {
        let factory = dc.GetFactory()?;
        let shape = squircle_path(&factory, rect, r)?;
        let rt: &ID2D1RenderTarget = dc;

        if variant == Variant::FeatheredNav {
            draw_feathered_nav(dc, rt, &shape, rect, light, opacity, press)?;
            return Ok(());
        }

        // 1. 轻量柔和外投影（两层叠影，零高斯模糊通道）。
        let shadow_alpha = if light { 0.085 } else { 0.24 } * opacity;
        let depth = match variant {
            Variant::Panel => 5.0,
            Variant::Pill => 3.5,
            _ => 2.2,
        };
        let outer_shadow = Rect {
            left: rect.left - 1.5,
            top: rect.top + depth * 0.6,
            right: rect.right + 1.5,
            bottom: rect.bottom + depth + 2.0,
        };
        let inner_shadow = Rect {
            left: rect.left - 0.3,
            top: rect.top + depth * 0.35,
            right: rect.right + 0.3,
            bottom: rect.bottom + depth * 0.65,
        };
        let shadow_brush = dc.CreateSolidColorBrush(&rgba(0x000000, shadow_alpha * 0.45), None)?;
        let outer_geo = squircle_path(&factory, outer_shadow, r + 1.5)?;
        dc.FillGeometry(&outer_geo, &shadow_brush, None);
        shadow_brush.SetColor(&rgba(0x000000, shadow_alpha * 0.72));
        let inner_geo = squircle_path(&factory, inner_shadow, r + 0.4)?;
        dc.FillGeometry(&inner_geo, &shadow_brush, None);

        // 2. 通透半透明磨砂底色（纵向微渐变呈现柔和玻璃质感）。
        let (top_col, top_a, bot_col, bot_a) = match (light, variant) {
            (true, Variant::Panel) => (0xf8fafd, 0.94, 0xf0f3f8, 0.90),
            (true, Variant::Pill) => (0xf9fbfe, 0.91, 0xedf1f7, 0.86),
            (true, _) => (0xfbfcfe, 0.94, 0xf1f4f9, 0.89),
            (false, Variant::Panel) => (0x20222a, 0.93, 0x16181f, 0.90),
            (false, Variant::Pill) => (0x23252e, 0.89, 0x171921, 0.85),
            (false, _) => (0x242630, 0.90, 0x1a1c24, 0.86),
        };
        let face_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: rgba(top_col, top_a * opacity),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: rgba(bot_col, bot_a * opacity),
            },
        ];
        let face_coll =
            rt.CreateGradientStopCollection(&face_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let face_brush = dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: rect.left,
                    Y: rect.top,
                },
                endPoint: Vector2 {
                    X: rect.left,
                    Y: rect.bottom,
                },
            },
            None,
            &face_coll,
        )?;
        dc.FillGeometry(&shape, &face_brush, None);

        // 3. 顶部柔光光泽带与悬停/按压提亮。
        let gloss_a = (if light { 0.36 } else { 0.09 } + 0.08 * press) * opacity;
        let gloss_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: rgba(0xffffff, gloss_a),
            },
            D2D1_GRADIENT_STOP {
                position: 0.48,
                color: rgba(0xffffff, gloss_a * 0.16),
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: rgba(0xffffff, 0.0),
            },
        ];
        let gloss_coll =
            rt.CreateGradientStopCollection(&gloss_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let gloss_brush = dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: rect.left,
                    Y: rect.top,
                },
                endPoint: Vector2 {
                    X: rect.left,
                    Y: rect.bottom,
                },
            },
            None,
            &gloss_coll,
        )?;
        dc.FillGeometry(&shape, &gloss_brush, None);

        // 4. 细锐内描边（保持连续曲率边缘清晰度）。
        let rim_geo = squircle_inset(&factory, rect, r, 0.45)?;
        let (rim_top, rim_bot) = if light {
            (rgba(0xffffff, 0.85 * opacity), rgba(0x161a24, 0.11 * opacity))
        } else {
            (rgba(0xffffff, 0.18 * opacity), rgba(0xffffff, 0.06 * opacity))
        };
        let rim_stops = [
            D2D1_GRADIENT_STOP {
                position: 0.0,
                color: rim_top,
            },
            D2D1_GRADIENT_STOP {
                position: 1.0,
                color: rim_bot,
            },
        ];
        let rim_coll =
            rt.CreateGradientStopCollection(&rim_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let rim_brush = dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: rect.left,
                    Y: rect.top,
                },
                endPoint: Vector2 {
                    X: rect.left,
                    Y: rect.bottom,
                },
            },
            None,
            &rim_coll,
        )?;
        dc.DrawGeometry(&rim_geo, &rim_brush, 0.85, None);
    }
    Ok(())
}

unsafe fn draw_feathered_nav(
    dc: &ID2D1DeviceContext,
    rt: &ID2D1RenderTarget,
    shape: &ID2D1Geometry,
    rect: Rect,
    light: bool,
    opacity: f32,
    press: f32,
) -> Result<()> {
    let stops_data = if light {
        [
            (0.0, rgba(0xffffff, 0.92 * opacity)),
            (0.42, rgba(0xf8fafe, 0.82 * opacity)),
            (0.76, rgba(0xf4f6fb, 0.40 * opacity)),
            (1.0, rgba(0xffffff, 0.0)),
        ]
    } else {
        [
            (0.0, rgba(0x1e2028, (0.90 + 0.06 * press) * opacity)),
            (0.44, rgba(0x191b22, 0.76 * opacity)),
            (0.78, rgba(0x14151b, 0.30 * opacity)),
            (1.0, rgba(0x0b0b0e, 0.0)),
        ]
    }
    .map(|(position, color)| D2D1_GRADIENT_STOP { position, color });
    let coll = rt.CreateGradientStopCollection(
        &stops_data,
        D2D1_GAMMA_2_2,
        D2D1_EXTEND_MODE_CLAMP,
    )?;
    let brush = dc.CreateLinearGradientBrush(
        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: Vector2 {
                X: rect.left,
                Y: (rect.top + rect.bottom) * 0.5,
            },
            endPoint: Vector2 {
                X: rect.right,
                Y: (rect.top + rect.bottom) * 0.5,
            },
        },
        None,
        &coll,
    )?;
    dc.FillGeometry(shape, &brush, None);
    Ok(())
}
