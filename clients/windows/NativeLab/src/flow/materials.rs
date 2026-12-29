// 复用 384 DIP的连续圆角唱片和轻柔短距模糊倒影，按明暗主题统一台面轻雾与视口羽化。
use crate::{
    art,
    paint::{rect, rgba, Paint, Rect},
};
use std::{collections::VecDeque, mem::ManuallyDrop};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StagePalette {
    pub(super) glow_opacity: f32,
    pub(super) floor_rgb: u32,
    pub(super) floor_stops: [(f32, u8); 4],
    pub(super) horizon_alpha: f32,
    pub(super) mist_rgb: u32,
    pub(super) mist_peak: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FallbackPalette {
    pub(super) bg_start: u32,
    pub(super) bg_end: u32,
    pub(super) mark_rgb: u32,
    pub(super) border_alpha: f32,
    pub(super) ring_alpha: f32,
    pub(super) dot_alpha: f32,
}

/// 封面流 90° 镜面台面、中心底辉与轻雾的深浅主题配色（零硬分割线）。
pub(super) const fn stage_palette(light: bool) -> StagePalette {
    if light {
        StagePalette {
            glow_opacity: 0.10,
            floor_rgb: 0x141518,
            floor_stops: [(0., 0), (0.22, 7), (0.58, 2), (1., 0)],
            horizon_alpha: 0.,
            mist_rgb: 0xfafafb,
            mist_peak: 175,
        }
    } else {
        StagePalette {
            glow_opacity: 0.16,
            floor_rgb: 0xffffff,
            floor_stops: [(0., 0), (0.22, 16), (0.58, 5), (1., 0)],
            horizon_alpha: 0.,
            mist_rgb: 0x0b0b0d,
            mist_peak: 168,
        }
    }
}

/// 轻薄短距倒影的指数渐隐梯度：30px 附近自然淡化并融入台面轻雾，避免深重长拖尾。
pub(super) const fn reflection_fade_stops(light: bool) -> [(f32, u8); 8] {
    if light {
        [
            (0.00, 0),
            (0.83, 0),
            (0.87, 3),
            (0.905, 10),
            (0.935, 20),
            (0.956, 28),
            (0.964, 33),
            (1.00, 33),
        ]
    } else {
        [
            (0.00, 0),
            (0.81, 0),
            (0.855, 4),
            (0.895, 13),
            (0.93, 27),
            (0.955, 39),
            (0.964, 45),
            (1.00, 45),
        ]
    }
}

/// 封面加载前的克制中性占位材质配色，与正式端 CoverFlowTextureBuilder.cs 对齐。
pub(super) const fn fallback_palette(light: bool) -> FallbackPalette {
    if light {
        FallbackPalette {
            bg_start: 0xeceef2,
            bg_end: 0xe1e4ea,
            mark_rgb: 0x000000,
            border_alpha: 0x16 as f32 / 255.,
            ring_alpha: 0x1c as f32 / 255.,
            dot_alpha: 0x14 as f32 / 255.,
        }
    } else {
        FallbackPalette {
            bg_start: 0x181a20,
            bg_end: 0x12141a,
            mark_rgb: 0xffffff,
            border_alpha: 0x16 as f32 / 255.,
            ring_alpha: 0x1a as f32 / 255.,
            dot_alpha: 0x12 as f32 / 255.,
        }
    }
}

fn v(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn stops(
    dc: &ID2D1DeviceContext,
    values: &[(f32, u32, u8)],
) -> Result<ID2D1GradientStopCollection> {
    let data: Vec<_> = values
        .iter()
        .map(|&(position, col, a)| D2D1_GRADIENT_STOP {
            position,
            color: rgba(col, a as f32 / 255.),
        })
        .collect();
    unsafe {
        let rt: &ID2D1RenderTarget = dc;
        rt.CreateGradientStopCollection(&data, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
    }
}

fn linear(
    dc: &ID2D1DeviceContext,
    a: Vector2,
    b: Vector2,
    values: &[(f32, u32, u8)],
) -> Result<ID2D1LinearGradientBrush> {
    unsafe {
        dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: a,
                endPoint: b,
            },
            None,
            &stops(dc, values)?,
        )
    }
}

fn mask(dc: &ID2D1DeviceContext, bounds: Rect, brush: &ID2D1LinearGradientBrush) -> Result<()> {
    unsafe {
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: bounds,
            opacity: 1.,
            opacityBrush: ManuallyDrop::new(Some(brush.cast()?)),
            maskTransform: Matrix3x2::identity(),
            ..Default::default()
        };
        dc.PushLayer(&layer, None);
        ManuallyDrop::drop(&mut layer.opacityBrush);
    }
    Ok(())
}

pub(super) struct Stage {
    rect: Rect,
    light: bool,
    glow: ID2D1RadialGradientBrush,
    floor: ID2D1LinearGradientBrush,
    fade: ID2D1LinearGradientBrush,
    mist: ID2D1LinearGradientBrush,
}

impl Stage {
    fn new(dc: &ID2D1DeviceContext, area: Rect, light: bool) -> Result<Self> {
        let pal = stage_palette(light);
        let mid = v((area.left + area.right) * 0.5, area.bottom * 0.5 + 64.);
        let glow = unsafe {
            dc.CreateRadialGradientBrush(
                &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                    center: mid,
                    radiusX: 340.,
                    radiusY: 190.,
                    gradientOriginOffset: Vector2::default(),
                },
                None,
                &stops(
                    dc,
                    &[(0., 0x5e9eff, 0x88), (0.52, 0xfa2d48, 0x44), (1., 0, 0)],
                )?,
            )?
        };
        unsafe {
            glow.SetOpacity(pal.glow_opacity);
        }
        let floor_stops = pal
            .floor_stops
            .map(|(pos, alpha)| (pos, pal.floor_rgb, alpha));
        let floor = linear(
            dc,
            v(0., area.bottom - 148.),
            v(0., area.bottom),
            &floor_stops,
        )?;
        let fade = linear(
            dc,
            v(area.left, 0.),
            v(area.right, 0.),
            &[
                (0., 0, 0),
                (0.045, 0, 136),
                (0.12, 0, 255),
                (0.88, 0, 255),
                (0.955, 0, 136),
                (1., 0, 0),
            ],
        )?;
        let mid_alpha = ((pal.mist_peak as f32) * 0.55) as u8;
        let mist = linear(
            dc,
            v(0., 0.),
            v(0., 1.),
            &[
                (0., pal.mist_rgb, 0),
                (0.38, pal.mist_rgb, mid_alpha),
                (0.76, pal.mist_rgb, pal.mist_peak),
                (1., pal.mist_rgb, 0),
            ],
        )?;
        Ok(Self {
            rect: area,
            light,
            glow,
            floor,
            fade,
            mist,
        })
    }

    fn begin(&self, dc: &ID2D1DeviceContext) -> Result<()> {
        unsafe {
            dc.FillRectangle(&self.rect, &self.glow);
            let floor_top = self.rect.bottom - 148.;
            dc.FillRectangle(
                &Rect {
                    top: floor_top,
                    ..self.rect
                },
                &self.floor,
            );
        }
        mask(dc, self.rect, &self.fade)
    }

    /// 在主唱片底边下方铺设轻薄空气雾幕，柔化倒影末端并自然融入背景。
    fn draw_mist(&self, dc: &ID2D1DeviceContext, seam_y: f32) {
        let top = (seam_y + 6.).clamp(self.rect.top, self.rect.bottom);
        let bottom = (top + 66.).min(self.rect.bottom);
        if bottom <= top + 1. {
            return;
        }
        unsafe {
            self.mist.SetStartPoint(v(self.rect.left, top));
            self.mist.SetEndPoint(v(self.rect.left, bottom));
            dc.FillRectangle(
                &Rect {
                    left: self.rect.left,
                    top,
                    right: self.rect.right,
                    bottom,
                },
                &self.mist,
            );
        }
    }
}

#[derive(Default)]
pub(super) struct Materials {
    entries: VecDeque<Pair>,
    texture_dpi: u32,
    offscreen: Option<ID2D1DeviceContext>,
    stage: Option<Stage>,
}

pub(super) struct Pair {
    original: Option<ID2D1Bitmap1>,
    light: bool,
    pub(super) cover: ID2D1Bitmap1,
    pub(super) reflection: ID2D1Bitmap1,
}

impl Materials {
    pub(super) fn begin(&mut self, p: &Paint, area: Rect, light: bool) -> Result<()> {
        unsafe {
            if self.offscreen.is_none() {
                let device = p.dc.GetDevice()?;
                let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
                self.offscreen = Some(dc);
            }
            // 只在投影所需像素跨档时重建唱片，保持投影和倒影接缝的逻辑尺寸。
            let mut x = 96.;
            let mut y = 96.;
            p.dc.GetDpi(&mut x, &mut y);
            let span = super::projection_span(area);
            let dpi = ((span * x / 96. * 0.337 / 356.).ceil() as u32).clamp(1, 2) * 96;
            if self.texture_dpi != dpi {
                self.texture_dpi = dpi;
                self.entries.clear();
                self.offscreen.as_ref().unwrap().SetDpi(dpi as f32, dpi as f32);
            }
            if self
                .stage
                .as_ref()
                .is_none_or(|s| s.rect != area || s.light != light)
            {
                self.stage = Some(Stage::new(&p.dc, area, light)?);
            }
        }
        self.stage.as_ref().unwrap().begin(&p.dc)
    }

    pub(super) fn finish_mist(&self, p: &Paint, seam_y: f32) {
        if let Some(stage) = &self.stage {
            stage.draw_mist(&p.dc, seam_y);
        }
    }

    pub(super) fn pair(&mut self, p: &Paint, id: Option<usize>, light: bool) -> Result<&Pair> {
        let mut original = id.and_then(|i| p.albums.bitmap(i, false)).cloned();
        if let Some(i) = id.filter(|_| p.local_theme.is_none() && original.is_none()) {
            use std::collections::hash_map::Entry;
            let mut art = p.art.borrow_mut();
            original = Some(match art.entry((i % 6, false)) {
                Entry::Occupied(e) => e.get().clone(),
                Entry::Vacant(e) => e.insert(art::texture(&p.dc, i, false)?).clone(),
            });
        }
        let entry = if let Some(i) = self
            .entries
            .iter()
            .position(|pair| pair.original == original && pair.light == light)
        {
            self.entries.remove(i).unwrap()
        } else {
            Pair::build(self.offscreen.as_ref().unwrap(), p, original, light)?
        };
        let capacity = if self.texture_dpi > 96 { 12 } else { 24 };
        if self.entries.len() >= capacity {
            self.entries.pop_back();
        }
        self.entries.push_front(entry);
        Ok(&self.entries[0])
    }
}

fn target(dc: &ID2D1DeviceContext) -> Result<ID2D1Bitmap1> {
    unsafe {
        let mut dpi_x = 96.;
        let mut dpi_y = 96.;
        dc.GetDpi(&mut dpi_x, &mut dpi_y);
        dc.CreateBitmap(
            D2D_SIZE_U {
                width: (4. * dpi_x) as u32,
                height: (4. * dpi_y) as u32,
            },
            None,
            0,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi_x,
                dpiY: dpi_y,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            },
        )
    }
}

impl Pair {
    fn build(
        dc: &ID2D1DeviceContext,
        p: &Paint,
        original: Option<ID2D1Bitmap1>,
        light: bool,
    ) -> Result<Self> {
        let cover = target(dc)?;
        let reflection = target(dc)?;
        let inner = rect(14., 14., 356., 356.);
        let bounds = rect(0., 0., 384., 384.);
        let shape = p.squircle(inner, 28.)?;
        let pal = fallback_palette(light);
        let bg = linear(
            dc,
            v(14., 14.),
            v(370., 370.),
            &[(0., pal.bg_start, 255), (1., pal.bg_end, 255)],
        )?;
        let fade_stops = reflection_fade_stops(light).map(|(pos, alpha)| (pos, 0u32, alpha));
        let fade = linear(dc, v(0., 0.), v(0., 384.), &fade_stops)?;
        let contact_alpha = if light { 14 } else { 24 };
        let contact = linear(
            dc,
            v(0., 364.),
            v(0., 370.),
            &[(0., 0, 0), (1., 0, contact_alpha)],
        )?;
        unsafe {
            let border = dc.CreateSolidColorBrush(&rgba(pal.mark_rgb, pal.border_alpha), None)?;
            let ring_brush = dc.CreateSolidColorBrush(&rgba(pal.mark_rgb, pal.ring_alpha), None)?;
            let dot_brush = dc.CreateSolidColorBrush(&rgba(pal.mark_rgb, pal.dot_alpha), None)?;
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &2.6f32.to_ne_bytes(),
            )?;
            dc.SetTarget(&cover);
            dc.BeginDraw();
            dc.Clear(None);
            let mut layer = D2D1_LAYER_PARAMETERS1 {
                contentBounds: bounds,
                opacity: 1.,
                geometricMask: ManuallyDrop::new(Some(shape.clone())),
                maskTransform: Matrix3x2::identity(),
                ..Default::default()
            };
            dc.PushLayer(&layer, None);
            ManuallyDrop::drop(&mut layer.geometricMask);
            if let Some(source) = original.as_ref() {
                dc.DrawBitmap(
                    source,
                    Some(&inner),
                    1.,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            } else {
                dc.FillRectangle(&inner, &bg);
                dc.DrawGeometry(&shape, &border, 1.5, None);
                let ring = |r| D2D1_ELLIPSE {
                    point: v(192., 192.),
                    radiusX: r,
                    radiusY: r,
                };
                dc.DrawEllipse(&ring(44.), &ring_brush, 2.5, None);
                dc.FillEllipse(&ring(11.), &dot_brush);
            }
            dc.PopLayer();
            dc.EndDraw(None, None)?;
            dc.SetTarget(&reflection);
            blur.SetInput(0, &cover, true);
            let output = blur.GetOutput()?;
            dc.BeginDraw();
            dc.Clear(None);
            mask(dc, bounds, &fade)?;
            dc.DrawImage(
                &output,
                Some(&Vector2::default()),
                Some(&bounds),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            dc.PopLayer();
            dc.FillRectangle(&rect(24., 364., 336., 6.), &contact);
            dc.EndDraw(None, None)?;
            dc.SetTarget(None);
        }
        Ok(Self {
            original,
            light,
            cover,
            reflection,
        })
    }
}
