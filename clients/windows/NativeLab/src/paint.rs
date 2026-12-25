// Direct2D 画笔、连续圆角裁切、DirectWrite 字形与逐字高亮。
use crate::{art, depth::Depth, motion};
use std::{cell::RefCell, collections::HashMap, mem::ManuallyDrop};
use unicode_segmentation::UnicodeSegmentation;
use windows::{
    core::{w, Interface, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

pub type Rect = D2D_RECT_F;
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.left && y >= r.top && x < r.right && y < r.bottom
}
pub fn rgba(v: u32, a: f32) -> D2D1_COLOR_F {
    let c = |s: u32| ((v >> s) & 255) as f32 / 255.;
    D2D1_COLOR_F {
        r: c(16),
        g: c(8),
        b: c(0),
        a,
    }
}
pub fn transform(scale: f32, x: f32, y: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: scale,
        M22: scale,
        M31: x,
        M32: y,
        ..Default::default()
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    Text,
    Bold,
    Center,
    Icon,
}
type LayoutKey = (String, Font, u32, u32, u32);
pub struct Paint {
    pub dc: ID2D1DeviceContext,
    pub albums: crate::album::Albums,
    pub(crate) flow: crate::flow::Materials,
    logos: RefCell<HashMap<(bool, bool), ID2D1Bitmap1>>,
    icons: crate::glyphs::Icons,
    pub local_theme: Option<bool>,
    pub(crate) depth: Depth,
    brush: ID2D1SolidColorBrush,
    factory: IDWriteFactory,
    cache: RefCell<HashMap<LayoutKey, IDWriteTextLayout>>,
    pub(crate) art: RefCell<HashMap<(usize, bool), ID2D1Bitmap1>>,
    pub(crate) ramp: Vec<ID2D1SolidColorBrush>,
}

impl Paint {
    pub fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        unsafe {
            let factory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let mut ramp = Vec::new();
            for i in 0..=16 {
                ramp.push(
                    dc.CreateSolidColorBrush(&rgba(0xffffff, 0.43 + 0.57 * i as f32 / 16.), None)?,
                );
            }
            Ok(Self {
                depth: Depth::new(dc)?,
                dc: dc.clone(),
                logos: Default::default(),
                icons: crate::glyphs::Icons::new(dc)?,
                albums: Default::default(),
                flow: Default::default(),
                local_theme: None,
                brush: dc.CreateSolidColorBrush(&rgba(0, 1.), None)?,
                factory,
                cache: RefCell::default(),
                art: RefCell::default(),
                ramp,
            })
        }
    }

    pub fn fill(&self, r: Rect, radius: f32, col: u32, a: f32) {
        unsafe {
            self.brush.SetColor(&rgba(col, a));
            self.dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: radius,
                    radiusY: radius,
                },
                &self.brush,
            );
        }
    }
    pub fn edge(&self, r: Rect, radius: f32, col: u32, a: f32) {
        unsafe {
            self.brush.SetColor(&rgba(col, a));
            self.dc.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: radius,
                    radiusY: radius,
                },
                &self.brush,
                0.8,
                None,
            );
        }
    }
    pub fn poster_grain(&self, r: Rect, light: bool, opacity: f32) {
        self.icons.poster(&self.dc, r, light, opacity)
    }
    pub fn clip(&self, r: Rect) {
        unsafe { self.dc.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_ALIASED) }
    }
    pub fn unclip(&self) {
        unsafe { self.dc.PopAxisAlignedClip() }
    }
    pub fn matrix(&self, m: Matrix3x2) {
        unsafe { self.dc.SetTransform(&m) }
    }
    fn layout(&self, s: &str, font: Font, size: f32, r: Rect) -> Result<IDWriteTextLayout> {
        let width = (r.right - r.left).max(1.);
        let height = (r.bottom - r.top).max(1.);
        let key = (
            s.to_string(),
            font,
            size.to_bits(),
            width.to_bits(),
            height.to_bits(),
        );
        if let Some(v) = self.cache.borrow().get(&key) {
            return Ok(v.clone());
        }
        unsafe {
            let family = if font == Font::Icon {
                w!("Segoe MDL2 Assets")
            } else {
                w!("Microsoft YaHei UI")
            };
            let weight = if font == Font::Bold {
                DWRITE_FONT_WEIGHT_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let fmt = self.factory.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-CN"),
            )?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if matches!(font, Font::Icon | Font::Center) {
                fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?
            }
            let text: Vec<_> = s.encode_utf16().collect();
            let v = self.factory.CreateTextLayout(&text, &fmt, width, height)?;
            let mut cache = self.cache.borrow_mut();
            if cache.len() >= 320 {
                cache.clear();
            }
            cache.insert(key, v.clone());
            Ok(v)
        }
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, font: Font, col: u32, a: f32) -> Result<()> {
        if s.is_empty() || r.right <= r.left {
            return Ok(());
        }
        if font == Font::Icon && self.icons.draw(&self.dc, s, r, size, rgba(col, a))? {
            return Ok(());
        }
        let layout = self.layout(s, font, size, r)?;
        unsafe {
            self.brush.SetColor(&rgba(col, a));
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }
    pub fn wrapped(&self, s: &str, r: Rect, size: f32, col: u32, a: f32) -> Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        let layout = self.layout(s, Font::Text, size, r)?;
        unsafe {
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            self.brush.SetColor(&rgba(col, a));
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        }
        Ok(())
    }
    pub fn faded(&self, s: &str, r: Rect, opacity: f32, blur: f32) -> Result<()> {
        let layout = self.layout(s, Font::Bold, 26.5, r)?;
        self.depth.draw(&layout, r, opacity, blur)
    }
    pub fn lyrics(&self, s: &str, r: Rect, cursor: f32) -> Result<()> {
        let layout = self.layout(s, Font::Bold, 26.5, r)?;
        let mut index = 0;
        unsafe {
            for (i, ch) in s.graphemes(true).enumerate() {
                let shade = (motion::illumination(i, cursor).clamp(0., 1.) * 16.).round() as usize;
                let len = ch.encode_utf16().count() as u32;
                layout.SetDrawingEffect(
                    &self.ramp[shade],
                    DWRITE_TEXT_RANGE {
                        startPosition: index,
                        length: len,
                    },
                )?;
                index += len;
            }
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &layout,
                &self.ramp[0],
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            layout.SetDrawingEffect(
                None,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: index,
                },
            )?;
        }
        Ok(())
    }

    pub fn image(
        &self,
        id: usize,
        r: Rect,
        radius: f32,
        backdrop: bool,
        opacity: f32,
    ) -> Result<()> {
        // 本地文件缺图时显示中性占位材质，避免把演示插画误认为内嵌封面。
        if let Some(light) = self
            .local_theme
            .filter(|_| self.albums.bitmap(id, backdrop).is_none())
        {
            let tint = if backdrop {
                0x171920
            } else if light {
                0xe1e3ea
            } else {
                0x27282e
            };
            self.fill(r, radius, tint, opacity);
            if !backdrop {
                self.text(
                    "\u{e8d6}",
                    r,
                    ((r.right - r.left) * 0.36).max(10.),
                    Font::Icon,
                    if light { 0x40404c } else { 0xffffff },
                    0.54 * opacity,
                )?;
            }
            return Ok(());
        }
        let key = (id % 6, backdrop);
        let mut images = self.art.borrow_mut();
        let bitmap = if let Some(image) = self.albums.bitmap(id, backdrop) {
            image
        } else {
            match images.entry(key) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(art::texture(&self.dc, id, backdrop)?)
                }
                std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
            }
        };
        unsafe {
            if radius > 0. {
                self.layer(r, radius, 1.)?;
            }
            self.dc.DrawBitmap(
                bitmap,
                Some(&r),
                opacity,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
            if radius > 0. {
                self.dc.PopLayer();
            }
        }
        Ok(())
    }

    pub fn layer(&self, r: Rect, radius: f32, opacity: f32) -> Result<()> {
        let mask = if radius > 0. {
            Some(self.squircle(r, radius)?)
        } else {
            None
        };
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r,
            opacity,
            geometricMask: ManuallyDrop::new(mask),
            maskTransform: Matrix3x2::identity(),
            ..Default::default()
        };
        unsafe {
            self.dc.PushLayer(&params, None);
            // PushLayer 已引用几何对象，释放参数中由本次调用持有的引用。
            ManuallyDrop::drop(&mut params.geometricMask);
        }
        Ok(())
    }
    pub fn pop(&self) {
        unsafe { self.dc.PopLayer() }
    }
    pub(crate) fn squircle(&self, r: Rect, radius: f32) -> Result<ID2D1Geometry> {
        let half = 0.5 * (r.right - r.left).min(r.bottom - r.top);
        let t = radius.min(half);
        let k = ((half / t - 1.) / 0.6).clamp(0., 1.);
        let lerp = |a: f32, b: f32| t * (a + (b - a) * k);
        let e = lerp(1., 1.6);
        let a = lerp(0.82446337, 1.2076608);
        let b = lerp(0.6520192, 0.8834478);
        let c = lerp(0.04620626, 0.);
        let d = lerp(0.5, 0.618);
        let f = lerp(0.1339746, 0.094);
        let g = lerp(0.3479808, 0.35747746);
        let h = lerp(0.22174293, 0.18625587);
        unsafe {
            let path = self.dc.GetFactory()?.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(
                Vector2 {
                    X: r.left + e,
                    Y: r.top,
                },
                D2D1_FIGURE_BEGIN_FILLED,
            );
            for side in 0..4 {
                let p = |x: f32, y: f32| match side {
                    0 => Vector2 {
                        X: r.right - x,
                        Y: r.top + y,
                    },
                    1 => Vector2 {
                        X: r.right - y,
                        Y: r.bottom - x,
                    },
                    2 => Vector2 {
                        X: r.left + x,
                        Y: r.bottom - y,
                    },
                    _ => Vector2 {
                        X: r.left + y,
                        Y: r.top + x,
                    },
                };
                sink.AddLine(p(e, 0.));
                for [point1, point2, point3] in [
                    [p(a, 0.), p(b, c), p(d, f)],
                    [p(g, h), p(h, g), p(f, d)],
                    [p(c, b), p(0., a), p(0., e)],
                ] {
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1,
                        point2,
                        point3,
                    });
                }
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            path.cast()
        }
    }
}

impl Paint {
    pub fn logo(&self, r: Rect, light: bool) -> Result<()> {
        self.brand(r, light, false)
    }
    pub fn brand(&self, r: Rect, light: bool, full: bool) -> Result<()> {
        use windows::Win32::{Graphics::Imaging::*, System::Com::*};
        let mut cache = self.logos.borrow_mut();
        unsafe {
            if let std::collections::hash_map::Entry::Vacant(slot) = cache.entry((light, full)) {
                let bytes: &[u8] = if full && light {
                    include_bytes!("../../CodaOmni.Windows/Assets/logo-light.png")
                } else if full {
                    include_bytes!("../../CodaOmni.Windows/Assets/logo-dark.png")
                } else if light {
                    include_bytes!("../../CodaOmni.Windows/Assets/logo-mark-light.png")
                } else {
                    include_bytes!("../../CodaOmni.Windows/Assets/logo-mark-dark.png")
                };
                let wic: IWICImagingFactory =
                    CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
                if let Some(pixels) = crate::covers::decode(&wic, bytes) {
                    slot.insert(crate::album::upload(&self.dc, &pixels)?);
                }
            }
            if let Some(b) = cache.get(&(light, full)) {
                self.dc
                    .DrawBitmap(b, Some(&r), 1., D2D1_INTERPOLATION_MODE_LINEAR, None, None);
            }
        }
        Ok(())
    }
}
