// 复用 384 像素的连续圆角唱片和独立模糊倒影，统一台面光照与视口渐隐。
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
    glow: ID2D1RadialGradientBrush,
    floor: ID2D1LinearGradientBrush,
    fade: ID2D1LinearGradientBrush,
}

impl Stage {
    fn new(dc: &ID2D1DeviceContext, area: Rect) -> Result<Self> {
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
            glow.SetOpacity(0.16);
        }
        let floor = linear(
            dc,
            v(0., area.bottom - 148.),
            v(0., area.bottom),
            &[
                (0., 0xffffff, 0),
                (0.22, 0xffffff, 18),
                (0.58, 0xffffff, 6),
                (1., 0, 0),
            ],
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
        Ok(Self {
            rect: area,
            glow,
            floor,
            fade,
        })
    }
    fn begin(&self, dc: &ID2D1DeviceContext) -> Result<()> {
        unsafe {
            dc.FillRectangle(&self.rect, &self.glow);
            dc.FillRectangle(
                &Rect {
                    top: self.rect.bottom - 148.,
                    ..self.rect
                },
                &self.floor,
            );
        }
        mask(dc, self.rect, &self.fade)
    }
}

#[derive(Default)]
pub(super) struct Materials {
    entries: VecDeque<Pair>,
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
    pub(super) fn begin(&mut self, p: &Paint, area: Rect) -> Result<()> {
        unsafe {
            if self.offscreen.is_none() {
                let device = p.dc.GetDevice()?;
                let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
                dc.SetDpi(96., 96.);
                self.offscreen = Some(dc);
            }
            if self.stage.as_ref().is_none_or(|s| s.rect != area) {
                self.stage = Some(Stage::new(&p.dc, area)?);
            }
        }
        self.stage.as_ref().unwrap().begin(&p.dc)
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
        let entry = if let Some(i) = self.entries.iter().position(|pair| {
            pair.original == original && (original.is_some() || pair.light == light)
        }) {
            self.entries.remove(i).unwrap()
        } else {
            Pair::build(self.offscreen.as_ref().unwrap(), p, original, light)?
        };
        if self.entries.len() >= 24 {
            self.entries.pop_back();
        }
        self.entries.push_front(entry);
        Ok(&self.entries[0])
    }
}

fn target(dc: &ID2D1DeviceContext) -> Result<ID2D1Bitmap1> {
    unsafe {
        dc.CreateBitmap(
            D2D_SIZE_U {
                width: 384,
                height: 384,
            },
            None,
            0,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.,
                dpiY: 96.,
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
        let bg = linear(
            dc,
            v(14., 14.),
            v(370., 370.),
            &[
                (0., if light { 0xeceef2 } else { 0x181a20 }, 255),
                (1., if light { 0xe1e4ea } else { 0x12141a }, 255),
            ],
        )?;
        let fade = linear(
            dc,
            v(0., 0.),
            v(0., 384.),
            &[
                (0., 0, 0),
                (0.62, 0, 0),
                (0.71, 0, 8),
                (0.80, 0, 24),
                (0.89, 0, 50),
                (0.95, 0, 72),
                (0.964, 0, 82),
                (1., 0, 82),
            ],
        )?;
        let contact = linear(dc, v(0., 363.), v(0., 370.), &[(0., 0, 0), (1., 0, 50)])?;
        unsafe {
            let mark =
                dc.CreateSolidColorBrush(&rgba(if light { 0 } else { 0xffffff }, 0.1), None)?;
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(5.0f32 / 3.).to_ne_bytes(),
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
                dc.DrawRectangle(&inner, &mark, 1.5, None);
                let ring = |r| D2D1_ELLIPSE {
                    point: v(192., 192.),
                    radiusX: r,
                    radiusY: r,
                };
                dc.DrawEllipse(&ring(44.), &mark, 2.5, None);
                mark.SetOpacity(0.75);
                dc.FillEllipse(&ring(11.), &mark);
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
            dc.FillRectangle(&rect(24., 363., 336., 7.), &contact);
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
