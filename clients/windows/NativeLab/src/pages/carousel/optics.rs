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
    blur_output: ID2D1Image,
    strip_mask: ID2D1LinearGradientBrush,
    fade_stops: [ID2D1GradientStopCollection; 3],
}

fn alpha_stops<const N: usize>(
    dc: &ID2D1DeviceContext,
    points: [(f32, f32); N],
) -> Result<ID2D1GradientStopCollection> {
    let stops = points.map(|(position, a)| D2D1_GRADIENT_STOP {
        position,
        color: rgba(0, a),
    });
    unsafe {
        let rt: &ID2D1RenderTarget = dc;
        rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
    }
}

impl Cache {
    pub(crate) fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        unsafe {
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(10_f32 / 3.).to_ne_bytes(),
            )?;
            let blur_output = blur.GetOutput()?;
            let strip_stops = alpha_stops(dc, [(0., 0.), (0.46, 0.92 * 168. / 255.), (1., 0.)])?;
            let strip_mask = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 0., Y: 0. },
                    endPoint: Vector2 { X: 1., Y: 0. },
                },
                None,
                &strip_stops,
            )?;
            let fade_stops = [
                alpha_stops(
                    dc,
                    [
                        (0., 1.),
                        (0.04, 1.),
                        (0.89, 1.),
                        (0.95, 136. / 255.),
                        (1., 0.),
                    ],
                )?,
                alpha_stops(dc, [(0., 0.), (0.04, 1.), (0.89, 1.), (0.95, 1.), (1., 1.)])?,
                alpha_stops(
                    dc,
                    [
                        (0., 0.),
                        (0.04, 1.),
                        (0.89, 1.),
                        (0.95, 136. / 255.),
                        (1., 0.),
                    ],
                )?,
            ];
            Ok(Self {
                blur,
                blur_output,
                strip_mask,
                fade_stops,
            })
        }
    }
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

fn push_mask_brush(p: &Paint, b: Rect, brush: &ID2D1LinearGradientBrush) -> Result<()> {
    unsafe {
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

// CommandList 延迟回放期间会读取画刷端点，每行使用缓存止点创建独立端点画刷避免串行。
fn fade_mask(p: &Paint, b: Rect, left: bool, right: bool) -> Result<()> {
    let slot = match (left, right) {
        (false, true) => 0,
        (true, false) => 1,
        _ => 2,
    };
    let brush = unsafe {
        p.dc.CreateLinearGradientBrush(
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
            &p.carousel_optics.fade_stops[slot],
        )?
    };
    push_mask_brush(p, b, &brush)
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
    if !right {
        if left {
            fade_mask(p, b, true, false)?
        } else {
            p.clip(b)
        }
        let result = render();
        if left {
            p.pop()
        } else {
            p.unclip()
        }
        return result;
    }
    unsafe {
        let dc = &p.dc;
        let list = dc.CreateCommandList()?;
        let original = dc.GetTarget()?;
        dc.SetTarget(&list);
        let result = fade_mask(p, b, left, true).and_then(|_| {
            let result = render();
            p.pop();
            result
        });
        dc.SetTarget(&original);
        list.Close()?;
        result?;
        let draw = |image: &ID2D1Image, r: Rect| {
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
        draw(&list, b);
        let strip = Rect {
            left: (b.right - 72.).max(b.left),
            ..b
        };
        let optics = &p.carousel_optics;
        optics.blur.SetInput(0, &list, true);
        optics.strip_mask.SetStartPoint(Vector2 {
            X: strip.left,
            Y: strip.top,
        });
        optics.strip_mask.SetEndPoint(Vector2 {
            X: strip.right,
            Y: strip.top,
        });
        push_mask_brush(p, strip, &optics.strip_mask)?;
        draw(&optics.blur_output, strip);
        p.pop();
        optics.blur.SetInput(0, None::<&ID2D1Image>, true);
    }
    Ok(())
}
