// 录制一次可见卡片，按滚动位置羽化，并复用 D2D 高斯模糊效果与遮罩画刷。
use super::*;
use std::mem::ManuallyDrop;
use windows::{
    core::Interface,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};

pub(crate) struct Cache {
    blur: ID2D1Effect,
    output: ID2D1Image,
    strip_stops: ID2D1GradientStopCollection,
    fade_stops: [ID2D1GradientStopCollection; 3],
}

impl Cache {
    pub fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        unsafe {
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(10_f32 / 3.).to_ne_bytes(),
            )?;
            let output = blur.GetOutput()?;
            let rt: &ID2D1RenderTarget = dc;
            let make_stops = |pts: &[(f32, f32)]| -> Result<ID2D1GradientStopCollection> {
                let items: Vec<_> = pts
                    .iter()
                    .map(|&(position, a)| D2D1_GRADIENT_STOP {
                        position,
                        color: rgba(0, a),
                    })
                    .collect();
                rt.CreateGradientStopCollection(&items, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
            };
            let strip_stops = make_stops(&[(0., 0.), (0.46, 0.92 * 168. / 255.), (1., 0.)])?;
            // 0: 仅左羽化，1: 仅右羽化，2: 左右同时羽化。
            let fade_stops = [
                make_stops(&[(0., 0.), (0.04, 1.), (1., 1.)])?,
                make_stops(&[
                    (0., 1.),
                    (0.89, 1.),
                    (0.95, 136. / 255.),
                    (1., 0.),
                ])?,
                make_stops(&[
                    (0., 0.),
                    (0.04, 1.),
                    (0.89, 1.),
                    (0.95, 136. / 255.),
                    (1., 0.),
                ])?,
            ];
            Ok(Self {
                blur,
                output,
                strip_stops,
                fade_stops,
            })
        }
    }
}

fn mask_with_stops(p: &Paint, b: Rect, stops: &ID2D1GradientStopCollection) -> Result<()> {
    unsafe {
        let brush = p.dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: b.left,
                    Y: b.top,
                },
                endPoint: Vector2 {
                    X: b.right,
                    Y: b.top,
                },
            },
            None,
            stops,
        )?;
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: b,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.,
            opacityBrush: ManuallyDrop::new(Some(brush.cast()?)),
            ..Default::default()
        };
        p.dc.PushLayer(&params, None);
        ManuallyDrop::drop(&mut params.opacityBrush);
    }
    Ok(())
}
fn gradient<const N: usize>(
    p: &Paint,
    b: Rect,
    points: [(f32, f32); N],
    vertical: bool,
) -> Result<ID2D1LinearGradientBrush> {
    let stops = points.map(|(position, a)| D2D1_GRADIENT_STOP {
        position,
        color: rgba(if vertical { 0x090a0e } else { 0 }, a),
    });
    unsafe {
        let rt: &ID2D1RenderTarget = &p.dc;
        let coll =
            rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        p.dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: b.left,
                    Y: b.top,
                },
                endPoint: if vertical {
                    Vector2 {
                        X: b.left,
                        Y: b.bottom,
                    }
                } else {
                    Vector2 {
                        X: b.right,
                        Y: b.top,
                    }
                },
            },
            None,
            &coll,
        )
    }
}

pub(super) fn shade(p: &Paint, r: Rect) -> Result<()> {
    let strip = Rect {
        top: r.bottom - 106.,
        ..r
    };
    let brush = gradient(
        p,
        strip,
        [(0., 0.), (0.52, 158. / 255.), (1., 235. / 255.)],
        true,
    )?;
    p.layer(r, 15., 1.)?;
    unsafe {
        p.dc.FillRectangle(&strip, &brush);
    }
    p.pop();
    Ok(())
}

/// 对应原版 LiquidHeroCardStyle 卡片投影，柔和托起精选大卡。
pub(super) fn hero_shadow(p: &Paint, r: Rect, light: bool) {
    let plate = Rect {
        left: r.left + 1.5,
        top: r.top + 6.5,
        right: r.right - 1.5,
        bottom: r.bottom + 8.5,
    };
    p.fill(plate, 15., 0x000000, if light { 0.10 } else { 0.20 });
}

/// 对应原版 LiquidHeroCardStyle 的 LiquidRim：悬停时浮现斜向高光折射描边与柔和顶光。
pub(super) fn hero_rim(p: &Paint, r: Rect, hover: f32) -> Result<()> {
    let hover = hover.clamp(0., 1.);
    if hover <= 0.01 {
        return Ok(());
    }
    let fill_stops = [
        (0., 34. / 255. * hover),
        (0.45, 0.),
        (1., 14. / 255. * hover),
    ]
    .map(|(position, a)| D2D1_GRADIENT_STOP {
        position,
        color: rgba(0xffffff, a),
    });
    let rim_stops = [
        (0., 114. / 255. * hover),
        (0.48, 28. / 255. * hover),
        (1., 72. / 255. * hover),
    ]
    .map(|(position, a)| D2D1_GRADIENT_STOP {
        position,
        color: rgba(0xffffff, a),
    });
    let shape = p.squircle(r, 15.)?;
    let inset = 0.5;
    let inner = Rect {
        left: r.left + inset,
        top: r.top + inset,
        right: r.right - inset,
        bottom: r.bottom - inset,
    };
    let rim_shape = p.squircle(inner, 14.5)?;
    unsafe {
        let rt: &ID2D1RenderTarget = &p.dc;
        let fill_coll =
            rt.CreateGradientStopCollection(&fill_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let fill_brush = p.dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                endPoint: Vector2 {
                    X: r.left + (r.right - r.left) * 0.8,
                    Y: r.bottom,
                },
            },
            None,
            &fill_coll,
        )?;
        p.dc.FillGeometry(&shape, &fill_brush, None);

        let rim_coll =
            rt.CreateGradientStopCollection(&rim_stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let rim_brush = p.dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: inner.left,
                    Y: inner.top,
                },
                endPoint: Vector2 {
                    X: inner.right,
                    Y: inner.bottom,
                },
            },
            None,
            &rim_coll,
        )?;
        p.dc.DrawGeometry(&rim_shape, &rim_brush, 1., None);
    }
    Ok(())
}
pub(super) fn edges(offset: f32, max: f32) -> (bool, bool) {
    (max > 2. && offset > 3., max > 2. && offset < max - 3.)
}
pub(super) fn draw(
    p: &Paint,
    b: Rect,
    (left, right): (bool, bool),
    render: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let cache = &p.carousel_optics;
    let safe_zone = (
        if left { b.left + 44. } else { f32::NEG_INFINITY },
        if right { b.right - 112. } else { f32::INFINITY },
    );
    let prev_zone = p.set_wave_safe_x(safe_zone);
    if !right {
        if left {
            mask_with_stops(p, b, &cache.fade_stops[0])?;
        } else {
            p.clip(b);
        }
        let result = render();
        if left {
            p.pop();
        } else {
            p.unclip();
        }
        p.set_wave_safe_x(prev_zone);
        return result;
    }
    let fade_stops = &cache.fade_stops[if left { 2 } else { 1 }];
    unsafe {
        let dc = &p.dc;
        let list = dc.CreateCommandList()?;
        let original = dc.GetTarget()?;
        dc.SetTarget(&list);
        let result = mask_with_stops(p, b, fade_stops).and_then(|_| {
            let result = render();
            p.pop();
            result
        });
        dc.SetTarget(&original);
        p.set_wave_safe_x(prev_zone);
        list.Close()?;
        result?;
        let draw_img = |image: &ID2D1Image, r: Rect| {
            let at = Vector2 {
                X: r.left,
                Y: r.top,
            };
            dc.DrawImage(
                image,
                Some(&at),
                Some(&r),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
        };
        draw_img(&list, b);
        let strip = Rect {
            left: (b.right - 72.).max(b.left),
            ..b
        };
        cache.blur.SetInput(0, &list, true);
        let strip_res = mask_with_stops(p, strip, &cache.strip_stops).map(|()| {
            draw_img(&cache.output, strip);
            p.pop();
        });
        // 及时解绑输入，避免缓存的高斯模糊效果持有临时 CommandList。
        cache.blur.SetInput(0, None, true);
        strip_res?;
    }
    Ok(())
}
