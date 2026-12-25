// 录制一次可见卡片，按滚动位置羽化，并缓存右缘 72 DIP 模糊条带以避免每帧重复高斯模糊。
use super::*;
use std::{
    cell::{OnceCell, RefCell},
    mem::ManuallyDrop,
};
use windows::{
    core::Interface,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

const MAX_CACHED_STRIPS: usize = 8;

struct CachedStrip {
    key: u64,
    bitmap: ID2D1Bitmap1,
    src_rect: Rect,
}

pub(super) struct OpticsBrushes {
    pub(super) strip_stops: ID2D1GradientStopCollection,
    pub(super) fade_stops: [ID2D1GradientStopCollection; 3],
    // 动态滚动期间直接在主画布上叠加左右边缘背景渐变，避免逐帧 PushLayer / CommandList / GaussianBlur。
    pub(super) motion_left: [ID2D1LinearGradientBrush; 2],
    pub(super) motion_right: [ID2D1LinearGradientBrush; 2],
    pub(super) shade_brush: ID2D1LinearGradientBrush,
}

pub(crate) struct Cache {
    dc: ID2D1DeviceContext,
    blur_fx: OnceCell<(ID2D1Effect, ID2D1Image)>,
    brushes: OnceCell<OpticsBrushes>,
    strips: RefCell<Vec<CachedStrip>>,
    pub(crate) rows: super::row_cache::RowCache,
    pub(crate) hstrips: super::hstrip_cache::HStripCache,
}

impl Cache {
    pub fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        Ok(Self {
            dc: dc.clone(),
            blur_fx: OnceCell::new(),
            brushes: OnceCell::new(),
            strips: RefCell::new(Vec::new()),
            rows: super::row_cache::RowCache::default(),
            hstrips: super::hstrip_cache::HStripCache::default(),
        })
    }

    pub(super) fn brushes(&self) -> Result<&OpticsBrushes> {
        if let Some(b) = self.brushes.get() {
            return Ok(b);
        }
        let dc = &self.dc;
        let built = unsafe {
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
            let shade_stops = [(0., 0.), (0.52, 158. / 255.), (1., 235. / 255.)].map(
                |(position, a)| D2D1_GRADIENT_STOP {
                    position,
                    color: rgba(0x090a0e, a),
                },
            );
            let shade_coll = rt.CreateGradientStopCollection(
                &shade_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let shade_brush = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 { X: 0., Y: 0. },
                    endPoint: Vector2 { X: 0., Y: 106. },
                },
                None,
                &shade_coll,
            )?;
            let make_bg_brush =
                |color: u32, pts: &[(f32, f32)]| -> Result<ID2D1LinearGradientBrush> {
                    let items: Vec<_> = pts
                        .iter()
                        .map(|&(position, a)| D2D1_GRADIENT_STOP {
                            position,
                            color: rgba(color, a),
                        })
                        .collect();
                    let coll = rt.CreateGradientStopCollection(
                        &items,
                        D2D1_GAMMA_2_2,
                        D2D1_EXTEND_MODE_CLAMP,
                    )?;
                    dc.CreateLinearGradientBrush(
                        &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                            startPoint: Vector2 { X: 0., Y: 0. },
                            endPoint: Vector2 { X: 1., Y: 0. },
                        },
                        None,
                        &coll,
                    )
                };
            // 下标 0=暗色主题底色，1=浅色主题底色；渐隐曲线与 fade_stops 的左右羽化区间对齐。
            let motion_left = [
                make_bg_brush(0x0b0b0d, &[(0., 1.), (1., 0.)])?,
                make_bg_brush(0xfafafb, &[(0., 1.), (1., 0.)])?,
            ];
            let motion_right = [
                make_bg_brush(0x0b0b0d, &[(0., 0.), (0.545, 119. / 255.), (1., 1.)])?,
                make_bg_brush(0xfafafb, &[(0., 0.), (0.545, 119. / 255.), (1., 1.)])?,
            ];
            OpticsBrushes {
                strip_stops,
                fade_stops,
                motion_left,
                motion_right,
                shade_brush,
            }
        };
        let _ = self.brushes.set(built);
        Ok(self.brushes.get().expect("carousel brushes initialized"))
    }

    fn blur_fx(&self) -> Result<&(ID2D1Effect, ID2D1Image)> {
        if let Some(fx) = self.blur_fx.get() {
            return Ok(fx);
        }
        let fx = unsafe {
            let blur = self.dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(10_f32 / 3.).to_ne_bytes(),
            )?;
            let output = blur.GetOutput()?;
            (blur, output)
        };
        let _ = self.blur_fx.set(fx);
        Ok(self.blur_fx.get().expect("carousel blur initialized"))
    }

    pub fn clear_strips(&self) {
        self.strips.borrow_mut().clear();
        self.rows.clear();
        self.hstrips.clear();
    }

    pub(super) fn has_strip(&self, key: u64) -> bool {
        self.strips.borrow().iter().any(|s| s.key == key)
    }
}

fn mask_with_stops(p: &Paint, b: Rect, stops: &ID2D1GradientStopCollection) -> Result<()> {
    p.note_push_layer();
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

pub(super) fn shade(p: &Paint, r: Rect) -> Result<()> {
    let w = (r.right - r.left).max(0.);
    let h = (r.bottom - r.top).max(0.);
    if w <= 0.01 || h <= 0.01 {
        return Ok(());
    }
    // 复用原点连续圆角几何与缓存渐变画刷，彻底省去每张精选大卡的 PushLayer 与每帧画刷创建。
    let shape = p.squircle_origin(w, h, 15.)?;
    let brush = &p.carousel_optics.brushes()?.shade_brush;
    unsafe {
        brush.SetStartPoint(Vector2 {
            X: 0.,
            Y: (h - 106.).max(0.),
        });
        brush.SetEndPoint(Vector2 { X: 0., Y: h });
        let mut old = Matrix3x2::default();
        p.dc.GetTransform(&mut old);
        p.dc.SetTransform(&(transform(1., r.left, r.top) * old));
        p.dc.FillGeometry(&shape, brush, None);
        p.dc.SetTransform(&old);
    }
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
#[cfg(test)]
pub(super) fn draw(
    p: &Paint,
    b: Rect,
    edges: (bool, bool),
    render: impl FnOnce() -> Result<()>,
) -> Result<()> {
    draw_cached(p, b, edges, None, render)
}

struct BlurInputGuard<'a>(&'a ID2D1Effect);

impl Drop for BlurInputGuard<'_> {
    fn drop(&mut self) {
        // 无论正常结束还是中途出错返回，均及时解绑输入，避免缓存效果持有临时 CommandList。
        unsafe {
            self.0.SetInput(0, None, true);
        }
    }
}

/// 活跃横向/纵向滚动未命中行缓存时的零 PushLayer 快速路径：硬件裁剪绘制卡片后叠加轻量左右羽化遮罩，停稳后再还原右缘高斯柔焦。
pub(super) fn draw_fast_fade(
    p: &Paint,
    b: Rect,
    (left, right): (bool, bool),
    light: bool,
    render: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let safe_zone = (
        if left { b.left + 44. } else { f32::NEG_INFINITY },
        if right { b.right - 112. } else { f32::INFINITY },
    );
    let prev_zone = p.set_wave_safe_x(safe_zone);
    p.clip(b);
    let result = render();
    if result.is_ok() {
        let w = (b.right - b.left).max(0.);
        let idx = usize::from(light);
        let brushes = p.carousel_optics.brushes()?;
        unsafe {
            if left && w > 1. {
                let lw = (w * 0.04).max(24.).min(w);
                let brush = &brushes.motion_left[idx];
                brush.SetStartPoint(Vector2 { X: b.left, Y: b.top });
                brush.SetEndPoint(Vector2 {
                    X: b.left + lw,
                    Y: b.top,
                });
                p.dc.FillRectangle(
                    &Rect {
                        left: b.left,
                        top: b.top,
                        right: b.left + lw,
                        bottom: b.bottom,
                    },
                    brush,
                );
            }
            if right && w > 1. {
                let rw = (w * 0.11).max(64.).min(w);
                let x0 = (b.right - rw).max(b.left);
                let brush = &brushes.motion_right[idx];
                brush.SetStartPoint(Vector2 { X: x0, Y: b.top });
                brush.SetEndPoint(Vector2 {
                    X: b.right,
                    Y: b.top,
                });
                p.dc.FillRectangle(
                    &Rect {
                        left: x0,
                        top: b.top,
                        right: b.right,
                        bottom: b.bottom,
                    },
                    brush,
                );
            }
        }
    }
    p.unclip();
    p.set_wave_safe_x(prev_zone);
    result
}

pub(super) fn draw_cached(
    p: &Paint,
    b: Rect,
    (left, right): (bool, bool),
    strip_key: Option<u64>,
    render: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let cache = &p.carousel_optics;
    let brushes = cache.brushes()?;
    let safe_zone = (
        if left { b.left + 44. } else { f32::NEG_INFINITY },
        if right { b.right - 112. } else { f32::INFINITY },
    );
    let prev_zone = p.set_wave_safe_x(safe_zone);
    if !right {
        if left {
            mask_with_stops(p, b, &brushes.fade_stops[0])?;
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
    let fade_stops = &brushes.fade_stops[if left { 2 } else { 1 }];
    let strip = Rect {
        left: (b.right - 72.).max(b.left),
        ..b
    };
    // 命中右缘模糊缓存时，直接向主目标绘制羽化行并贴附已模糊条带，省去 CommandList 与 GaussianBlur。
    if let Some(key) = strip_key {
        let hit = cache
            .strips
            .borrow()
            .iter()
            .find(|s| s.key == key)
            .map(|s| (s.bitmap.clone(), s.src_rect));
        if let Some((bitmap, src_rect)) = hit {
            let result = mask_with_stops(p, b, fade_stops).and_then(|_| {
                let result = render();
                p.pop();
                result
            });
            p.set_wave_safe_x(prev_zone);
            result?;
            unsafe {
                p.dc.DrawBitmap(
                    &bitmap,
                    Some(&strip),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&src_rect),
                    None,
                );
            }
            return Ok(());
        }
    }
    unsafe {
        let dc = &p.dc;
        let list = dc.CreateCommandList()?;
        let original = dc.GetTarget()?;
        let mut prior_transform = Matrix3x2::identity();
        dc.GetTransform(&mut prior_transform);
        dc.SetTarget(&list);
        dc.SetTransform(&Matrix3x2::identity());
        let result = mask_with_stops(p, b, fade_stops).and_then(|_| {
            let result = render();
            p.pop();
            result
        });
        dc.SetTarget(&original);
        dc.SetTransform(&prior_transform);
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
        let (blur, output) = cache.blur_fx()?;
        blur.SetInput(0, &list, true);
        let _blur_guard = BlurInputGuard(blur);
        let strip_w = (strip.right - strip.left).max(0.);
        let strip_h = (strip.bottom - strip.top).max(0.);
        let strip_res = if let Some(key) = strip_key.filter(|_| strip_w > 1. && strip_h > 1.) {
            let mut dpi_x = 96.0f32;
            let mut dpi_y = 96.0f32;
            dc.GetDpi(&mut dpi_x, &mut dpi_y);
            let scale_x = (dpi_x / 96.0).max(1.0);
            let scale_y = (dpi_y / 96.0).max(1.0);
            let bmp_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi_x,
                dpiY: dpi_y,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            };
            let bmp_size = D2D_SIZE_U {
                width: (strip_w * scale_x).ceil().max(1.0) as u32,
                height: (strip_h * scale_y).ceil().max(1.0) as u32,
            };
            let bitmap = dc.CreateBitmap(bmp_size, None, 0, &bmp_props)?;
            let mut prev_transform = Matrix3x2::identity();
            dc.GetTransform(&mut prev_transform);
            dc.SetTarget(&bitmap);
            dc.SetTransform(&Matrix3x2 {
                M11: 1.0,
                M22: 1.0,
                M31: -strip.left,
                M32: -strip.top,
                ..Default::default()
            });
            dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            let baked = mask_with_stops(p, strip, &brushes.strip_stops).map(|()| {
                draw_img(output, strip);
                p.pop();
            });
            dc.SetTarget(&original);
            dc.SetTransform(&prev_transform);
            baked?;
            let src_rect = rect(0., 0., strip_w, strip_h);
            dc.DrawBitmap(
                &bitmap,
                Some(&strip),
                1.0,
                D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&src_rect),
                None,
            );
            let mut strips = cache.strips.borrow_mut();
            if strips.len() >= MAX_CACHED_STRIPS {
                strips.remove(0);
            }
            strips.push(CachedStrip {
                key,
                bitmap,
                src_rect,
            });
            Ok(())
        } else {
            mask_with_stops(p, strip, &brushes.strip_stops).map(|()| {
                draw_img(output, strip);
                p.pop();
            })
        };
        drop(_blur_guard);
        strip_res?;
    }
    Ok(())
}
