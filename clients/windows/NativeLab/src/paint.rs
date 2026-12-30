// Direct2D 画笔、连续圆角裁切、DirectWrite 字形与逐字高亮。
mod brand;
mod contour;
mod surfaces;
mod text;
pub(crate) use contour::{squircle_inset, squircle_path, Contours};
pub(crate) mod lyrics;
pub(crate) mod lyrics_flow;
pub(crate) mod lyrics_verbatim;
use crate::{art, depth::Depth};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashMap,
    mem::ManuallyDrop,
};
use windows::{
    core::{Interface, Result},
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
pub fn workspace_color(light: bool) -> u32 {
    if light { 0xfafafb } else { 0x0b0b0d }
}
pub(crate) fn perceived_luma(r: u8, g: u8, b: u8) -> f64 {
    0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64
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
    Mono,
    Semi,
    Text,
    Bold,
    Center,
    CenterBold,
    DetailTitle,
    Paragraph,
    CardTitle,
    Icon,
}
pub struct Paint {
    pub dc: ID2D1DeviceContext,
    pub albums: crate::album::Albums,
    pub(crate) flow: crate::flow::Materials,
    logos: RefCell<HashMap<(bool, bool), ID2D1Bitmap1>>,
    brand_mark: OnceCell<ID2D1PathGeometry>,
    icons: crate::glyphs::Icons,
    pub local_theme: Option<bool>,
    pub(crate) depth: Depth,
    pub(crate) carousel_optics: crate::pages::carousel::optics::Cache,
    pub(crate) poster: crate::poster::WordmarkCache,
    wave_recording: Cell<bool>,
    wave_blocked: Cell<bool>,
    wave_safe_x: Cell<(f32, f32)>,
    wave_spots: RefCell<Vec<(Rect, D2D1_COLOR_F)>>,
    contours: Contours,
    brush: ID2D1SolidColorBrush,
    image_brush: ID2D1BitmapBrush1,
    surfaces: surfaces::Brushes,
    pub(crate) lyric_orbs: RefCell<HashMap<[u32; 3], ID2D1RadialGradientBrush>>,
    factory: IDWriteFactory,
    texts: text::TextCache,
    lyrics: lyrics::LyricsPaint,
    pub(crate) art: RefCell<HashMap<(usize, bool), ID2D1Bitmap1>>,
    ramp: OnceCell<Vec<ID2D1SolidColorBrush>>,
    push_layers: Cell<u32>,
}

impl Paint {
    pub fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let lyrics = lyrics::LyricsPaint::new();
            let image_brush = dc.CreateBitmapBrush(
                None,
                Some(&D2D1_BITMAP_BRUSH_PROPERTIES1 {
                    extendModeX: D2D1_EXTEND_MODE_CLAMP,
                    extendModeY: D2D1_EXTEND_MODE_CLAMP,
                    interpolationMode: D2D1_INTERPOLATION_MODE_LINEAR,
                }),
                None,
            )?;
            Ok(Self {
                depth: Depth::new(dc)?,
                carousel_optics: crate::pages::carousel::optics::Cache::new(dc)?,
                poster: crate::poster::WordmarkCache::default(),
                wave_recording: Cell::new(false),
                wave_blocked: Cell::new(false),
                wave_safe_x: Cell::new((f32::NEG_INFINITY, f32::INFINITY)),
                wave_spots: RefCell::new(Vec::new()),
                dc: dc.clone(),
                logos: Default::default(),
                brand_mark: OnceCell::new(),
                icons: crate::glyphs::Icons::new(dc)?,
                albums: Default::default(),
                flow: Default::default(),
                local_theme: None,
                contours: Contours::new(dc.GetFactory()?),
                brush: dc.CreateSolidColorBrush(&rgba(0, 1.), None)?,
                image_brush,
                surfaces: surfaces::Brushes::new(),
                lyric_orbs: RefCell::default(),
                texts: text::TextCache::new(factory.clone()),
                factory,
                lyrics,
                art: RefCell::default(),
                ramp: OnceCell::new(),
                push_layers: Cell::new(0),
            })
        }
    }

    pub(crate) fn dw_factory(&self) -> &IDWriteFactory {
        &self.factory
    }

    pub(crate) fn ramp(&self) -> Result<&[ID2D1SolidColorBrush]> {
        if let Some(r) = self.ramp.get() {
            return Ok(r);
        }
        let mut ramp = Vec::with_capacity(17);
        unsafe {
            for i in 0..=16 {
                ramp.push(self.dc.CreateSolidColorBrush(
                    &rgba(0xffffff, 0.43 + 0.57 * i as f32 / 16.),
                    None,
                )?);
            }
        }
        let _ = self.ramp.set(ramp);
        Ok(self.ramp.get().expect("lyric ramp initialized"))
    }

    pub(crate) fn stage_palette(&self, light: bool) -> Result<()> {
        let ramp = self.ramp()?;
        self.depth.palette(light, ramp);
        Ok(())
    }

    pub fn begin_wave_capture(&self, enabled: bool) {
        self.wave_recording.set(enabled);
        self.wave_blocked.set(false);
        self.wave_safe_x.set((f32::NEG_INFINITY, f32::INFINITY));
        self.wave_spots.borrow_mut().clear();
    }

    pub fn set_wave_safe_x(&self, range: (f32, f32)) -> (f32, f32) {
        self.wave_safe_x.replace(range)
    }

    pub fn wave_capture_blocked(&self) -> bool {
        self.wave_blocked.get()
    }

    pub fn finish_wave_capture(&self) -> Vec<(Rect, D2D1_COLOR_F)> {
        self.wave_recording.set(false);
        self.wave_spots.borrow().clone()
    }

    pub fn draw_or_record_wave(
        &self,
        r: Rect,
        playing: bool,
        phase: f32,
        color: D2D1_COLOR_F,
    ) -> Result<()> {
        if playing && self.wave_recording.get() {
            let (min_x, max_x) = self.wave_safe_x.get();
            if r.left >= min_x && r.right <= max_x {
                self.wave_spots.borrow_mut().push((r, color));
                return Ok(());
            }
            self.wave_blocked.set(true);
        }
        crate::glyphs::draw_wave_indicator(&self.dc, r, playing, phase, color)
    }

    pub fn fill(&self, r: Rect, radius: f32, col: u32, a: f32) {
        self.surface(r, radius, col, a, false)
    }
    pub fn edge(&self, r: Rect, radius: f32, col: u32, a: f32) {
        self.surface(r, radius, col, a, true)
    }
    fn surface(&self, r: Rect, radius: f32, col: u32, a: f32, edge: bool) {
        let half = 0.5 * (r.right - r.left).min(r.bottom - r.top);
        if half <= 0.005 || a <= 0. {
            return;
        }
        unsafe {
            self.brush.SetColor(&rgba(col, a));
            // 直角填充直走 FillRectangle 硬件快路径，避免 FillRoundedRectangle 额外细分开销。
            if radius <= 0.05 && !edge {
                self.dc.FillRectangle(&r, &self.brush);
            } else if radius <= 0.05 || radius >= half {
                let t = if radius <= 0.05 { 0. } else { half };
                let shape = D2D1_ROUNDED_RECT {
                    rect: r,
                    radiusX: t,
                    radiusY: t,
                };
                if edge {
                    self.dc.DrawRoundedRectangle(&shape, &self.brush, 0.8, None);
                } else {
                    self.dc.FillRoundedRectangle(&shape, &self.brush);
                }
            } else if let Ok(shape) =
                self.contours
                    .get_origin((r.right - r.left).max(0.), (r.bottom - r.top).max(0.), radius)
            {
                let mut old = Matrix3x2::default();
                self.dc.GetTransform(&mut old);
                self.dc.SetTransform(&(transform(1., r.left, r.top) * old));
                if edge {
                    self.dc.DrawGeometry(&shape, &self.brush, 0.8, None);
                } else {
                    self.dc.FillGeometry(&shape, &self.brush, None);
                }
                self.dc.SetTransform(&old);
            }
        }
    }
    pub fn clear(&self, col: u32, a: f32) {
        unsafe { self.dc.Clear(Some(&rgba(col, a))) }
    }
    pub(crate) fn lyric_marker(&self, x: f32, y: f32, moon: bool, color: u32) -> Result<()> {
        self.icons.lyric_marker(&self.dc, x, y, moon, rgba(color, 0.9))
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
    fn layout(&self, s: &str, font: Font, size: f32, r: Rect) -> Result<text::CachedLayout> {
        self.texts.layout(s, font, size, r)
    }
    pub fn measure_width(&self, s: &str, size: f32, font: Font) -> f32 {
        if s.is_empty() {
            return 0.;
        }
        let measure_font = if font == Font::CardTitle {
            Font::Bold
        } else {
            font
        };
        let Ok(cached) = self.layout(s, measure_font, size, rect(0., 0., 8192., size * 2.)) else {
            return 0.;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if unsafe { cached.layout.GetMetrics(&mut metrics) }.is_ok() {
            metrics.widthIncludingTrailingWhitespace
        } else {
            0.
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn marquee_text(
        &self,
        s: &str,
        r: Rect,
        size: f32,
        font: Font,
        col: u32,
        a: f32,
        offset: f32,
        no_trim: bool,
    ) -> Result<()> {
        if offset <= 0.05 && !no_trim {
            return self.text(s, r, size, font, col, a);
        }
        let draw_font = if font == Font::CardTitle {
            Font::Bold
        } else {
            font
        };
        let cached = self.layout(
            s,
            draw_font,
            size,
            rect(0., 0., 8192., (r.bottom - r.top).max(1.)),
        )?;
        self.clip(r);
        unsafe {
            self.brush.SetColor(&rgba(col, a));
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left - offset,
                    Y: r.top,
                },
                &cached.layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        self.unclip();
        Ok(())
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, font: Font, col: u32, a: f32) -> Result<()> {
        if s.is_empty() || r.right <= r.left {
            return Ok(());
        }
        if font == Font::Icon && self.icons.draw(&self.dc, s, r, size, rgba(col, a), false)? {
            return Ok(());
        }
        let cached = self.layout(s, font, size, r)?;
        // 严禁对滚动中的浮点坐标文本传 D2D1_DRAW_TEXT_OPTIONS_CLIP（会触发 D2D 每字符逐次抗锯齿裁剪导致 23× GPU 暴涨），
        // 仅在版面实测溢出时套用硬件剪刀 PushAxisAlignedClip(ALIASED)。
        if cached.needs_clip {
            self.clip(r);
        }
        unsafe {
            self.brush.SetColor(&rgba(col, a));
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &cached.layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        if cached.needs_clip {
            self.unclip();
        }
        Ok(())
    }
    pub fn wrapped(&self, s: &str, r: Rect, size: f32, col: u32, a: f32) -> Result<()> {
        if s.is_empty() {
            return Ok(());
        }
        let cached = self.layout(s, Font::Text, size, r)?;
        self.clip(r);
        unsafe {
            cached.layout.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            self.brush.SetColor(&rgba(col, a));
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &cached.layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            cached.layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        }
        self.unclip();
        Ok(())
    }

    pub fn draw_cover_image(
        &self,
        cover: &crate::media::playlist_cover::PlaylistCoverImage,
        r: Rect,
        radius: f32,
        opacity: f32,
    ) -> Result<bool> {
        let Some(bitmap) = self.custom_cover_bitmap(cover) else {
            return Ok(false);
        };
        self.draw_bitmap(&bitmap, r, radius, opacity)?;
        Ok(true)
    }

    fn draw_bitmap(&self, bitmap: &ID2D1Bitmap1, r: Rect, radius: f32, opacity: f32) -> Result<()> {
        unsafe {
            if radius > 0. {
                let w = (r.right - r.left).max(0.);
                let h = (r.bottom - r.top).max(0.);
                if w > 0.01 && h > 0.01 {
                    let shape = self.contours.get_origin(w, h, radius)?;
                    let bm: &ID2D1Bitmap = bitmap;
                    let sz = bitmap.GetSize();
                    self.image_brush.SetBitmap(Some(bm));
                    self.image_brush.SetOpacity(opacity);
                    self.image_brush.SetTransform(&Matrix3x2 {
                        M11: w / sz.width.max(1.),
                        M22: h / sz.height.max(1.),
                        ..Default::default()
                    });
                    let mut old = Matrix3x2::default();
                    self.dc.GetTransform(&mut old);
                    self.dc.SetTransform(&(transform(1., r.left, r.top) * old));
                    self.dc.FillGeometry(&shape, &self.image_brush, None);
                    self.dc.SetTransform(&old);
                    self.image_brush.SetBitmap(None);
                }
            } else {
                self.dc.DrawBitmap(
                    bitmap,
                    Some(&r),
                    opacity,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
            }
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
            if !backdrop {
                self.albums.pin_if_loaded(id);
            }
            image
        } else {
            match images.entry(key) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(art::texture(&self.dc, id, backdrop)?)
                }
                std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
            }
        };
        self.draw_bitmap(bitmap, r, radius, opacity)
    }

    pub fn note_push_layer(&self) {
        self.push_layers.set(self.push_layers.get().saturating_add(1));
    }
    pub fn take_push_layers(&self) -> u32 {
        self.push_layers.replace(0)
    }
    pub fn layer(&self, r: Rect, radius: f32, opacity: f32) -> Result<()> {
        self.note_push_layer();
        let mask = if radius > 0. {
            Some(self.squircle(rect(0., 0., r.right - r.left, r.bottom - r.top), radius)?)
        } else {
            None
        };
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r,
            opacity,
            geometricMask: ManuallyDrop::new(mask),
            maskTransform: transform(1., r.left, r.top),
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
        self.contours.get(r, radius)
    }
    pub(crate) fn squircle_origin(&self, w: f32, h: f32, radius: f32) -> Result<ID2D1Geometry> {
        self.contours.get_origin(w, h, radius)
    }
}

impl Paint {
    pub fn logo(&self, r: Rect, light: bool) -> Result<()> {
        brand::draw_mark(&self.dc, &self.brush, &self.brand_mark, r, light)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squircle_handles_zero_and_window_radii_without_nan() {
        let factory: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
        let area = rect(10., 10., 1280., 820.);
        for (r, inset) in [(0., 0.), (24., 0.), (24., 0.375), (410., 0.)] {
            let geo = squircle_inset(&factory, area, r, inset).unwrap();
            let bounds = unsafe { geo.GetBounds(None).unwrap() };
            assert!((bounds.left - (10. + inset)).abs() < 0.05);
            assert!((bounds.top - (10. + inset)).abs() < 0.05);
            assert!((bounds.right - (1290. - inset)).abs() < 0.05);
            assert!((bounds.bottom - (830. - inset)).abs() < 0.05);
        }
    }
}
