// 托盘弹层 Direct2D/DirectWrite 画布封装：预乘位图、矢量图标集、封面上传与文字测量。

use super::layout::BoxF;
use crate::{
    covers::Pixels,
    glyphs,
    paint::{rgba, transform},
};
use std::collections::HashMap;
use windows::{
    core::{w, Error, Result},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::*,
        },
        UI::WindowsAndMessaging::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

pub const ACCENT_ROSE: u32 = 0xfa2d48;
const ICON_KEYS: [&str; 20] = [
    "musicNote",
    "liked",
    "prev",
    "play",
    "pause",
    "next",
    "volumeMute",
    "volumeLow",
    "volumeHigh",
    "repeatAll",
    "repeatOne",
    "shuffle",
    "sequence",
    "desktopLyrics",
    "lock",
    "windowApp",
    "themeLight",
    "themeDark",
    "settings",
    "power",
];

pub struct Palette {
    pub text_primary: (u32, f32),
    pub text_secondary: (u32, f32),
    pub text_tertiary: (u32, f32),
    pub divider: (u32, f32),
    pub hover: (u32, f32),
    pub input_bg: (u32, f32),
    pub badge_bg: (u32, f32),
    pub cta_bg: (u32, f32),
    pub cta_fg: (u32, f32),
    pub focus_ring: (u32, f32),
}

pub fn palette(light: bool) -> Palette {
    if light {
        Palette {
            text_primary: (0x141518, 0.95),
            text_secondary: (0x1a1b1f, 0.62),
            text_tertiary: (0x1a1b1f, 0.40),
            divider: (0x000000, 0.06),
            hover: (0x000000, 0.055),
            input_bg: (0x000000, 0.045),
            badge_bg: (0x000000, 0.05),
            cta_bg: (0x141518, 1.0),
            cta_fg: (0xffffff, 1.0),
            focus_ring: (0x141518, 0.58),
        }
    } else {
        Palette {
            text_primary: (0xffffff, 0.97),
            text_secondary: (0xffffff, 0.62),
            text_tertiary: (0xffffff, 0.36),
            divider: (0xffffff, 0.08),
            hover: (0xffffff, 0.075),
            input_bg: (0xffffff, 0.07),
            badge_bg: (0xffffff, 0.09),
            cta_bg: (0xf4f5f8, 1.0),
            cta_fg: (0x0e0f12, 1.0),
            focus_ring: (0xffffff, 0.68),
        }
    }
}

pub fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn argb_color(argb: u32, mul: f32) -> D2D1_COLOR_F {
    rgba(argb & 0xffffff, ((argb >> 24) as f32 / 255.0) * mul)
}

pub struct Bitmap {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Bitmap {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut ptr = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut ptr, None, 0)?;
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                let _ = DeleteObject(bitmap.into());
                return Err(Error::from_thread());
            }
            let old = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, old })
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

pub struct Canvas {
    contours: crate::paint::Contours,
    factory: IDWriteFactory,
    pub target: ID2D1DCRenderTarget,
    pub buffer: Bitmap,
    icons: HashMap<&'static str, ID2D1PathGeometry>,
    pub cover_id: Option<usize>,
    pub cover_bmp: Option<ID2D1Bitmap>,
    pub cover_size: (u32, u32),
    pub size: SIZE,
}

impl Canvas {
    pub fn shape(&self, b: BoxF, radius: f32) -> Result<ID2D1Geometry> {
        self.contours.get(
            D2D_RECT_F {
                left: b.left,
                top: b.top,
                right: b.right,
                bottom: b.bottom,
            },
            radius,
        )
    }

    pub fn new(dpi: u32, win_w: f32, win_h: f32) -> Result<Self> {
        unsafe {
            let scale = dpi.max(96) as f32 / 96.0;
            let size = SIZE {
                cx: (win_w * scale).ceil() as i32,
                cy: (win_h * scale).ceil() as i32,
            };
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi.max(96) as f32,
                dpiY: dpi.max(96) as f32,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let buffer = Bitmap::new(size.cx, size.cy)?;
            let bounds = RECT {
                right: size.cx,
                bottom: size.cy,
                ..Default::default()
            };
            target.BindDC(buffer.dc, &bounds)?;
            let mut icons = HashMap::with_capacity(ICON_KEYS.len());
            for key in ICON_KEYS {
                let d = glyphs::ICONS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .ok_or_else(Error::empty)?
                    .1;
                icons.insert(key, glyphs::path(&d2d, d)?);
            }
            Ok(Self {
                contours: crate::paint::Contours::new(d2d),
                factory,
                target,
                buffer,
                icons,
                cover_id: None,
                cover_bmp: None,
                cover_size: (0, 0),
                size,
            })
        }
    }

    pub fn set_cover(&mut self, id: Option<usize>, pixels: Option<&Pixels>) {
        self.cover_id = id;
        self.cover_bmp = None;
        self.cover_size = (0, 0);
        let Some(p) = pixels else { return };
        if p.width == 0 || p.height == 0 || p.bgra.len() != (p.width * p.height * 4) as usize {
            return;
        }
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        let size = D2D_SIZE_U {
            width: p.width,
            height: p.height,
        };
        if let Ok(bmp) = unsafe {
            self.target
                .CreateBitmap(size, Some(p.bgra.as_ptr().cast()), p.width * 4, &props)
        } {
            self.cover_size = (p.width, p.height);
            self.cover_bmp = Some(bmp);
        }
    }

    pub fn solid(&self, rgb: u32, a: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&rgba(rgb, a), None) }
    }

    pub fn gradient(
        &self,
        from: Vector2,
        to: Vector2,
        stops: &[(f32, u32)],
        mul: f32,
    ) -> Result<ID2D1LinearGradientBrush> {
        let list: Vec<_> = stops
            .iter()
            .map(|&(pos, argb)| D2D1_GRADIENT_STOP {
                position: pos.clamp(0.0, 1.0),
                color: argb_color(argb, mul),
            })
            .collect();
        unsafe {
            let collection = self.target.CreateGradientStopCollection(
                &list,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: from,
                    endPoint: to,
                },
                None,
                &collection,
            )
        }
    }

    pub fn draw_icon(&self, key: &str, boxf: BoxF, size: f32, rgb: u32, a: f32) -> Result<()> {
        let Some(geom) = self.icons.get(key) else {
            return Ok(());
        };
        let brush = self.solid(rgb, a)?;
        let cx = (boxf.left + boxf.right - size) * 0.5;
        let cy = (boxf.top + boxf.bottom - size) * 0.5;
        unsafe {
            let mut prior = Matrix3x2::default();
            self.target.GetTransform(&mut prior);
            let mat = transform(size / 24.0, cx, cy) * prior;
            self.target.SetTransform(&mat);
            self.target.FillGeometry(geom, &brush, None);
            self.target.SetTransform(&prior);
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &self,
        text: &str,
        boxf: BoxF,
        size: f32,
        bold: bool,
        rgb: u32,
        a: f32,
        center: bool,
    ) -> Result<()> {
        if text.is_empty() || boxf.width() <= 1.0 {
            return Ok(());
        }
        let weight = if bold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        unsafe {
            let fmt = self.factory.CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-CN"),
            )?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if center {
                fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            let sign = self.factory.CreateEllipsisTrimmingSign(&fmt)?;
            fmt.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                },
                &sign,
            )?;
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout =
                self.factory
                    .CreateTextLayout(&wide, &fmt, boxf.width(), boxf.height().max(1.0))?;
            let brush = self.solid(rgb, a)?;
            self.target.DrawTextLayout(
                pt(boxf.left, boxf.top),
                &layout,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
        }
        Ok(())
    }

    pub fn measure_width(&self, text: &str, size: f32) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let res: Result<f32> = (|| unsafe {
            let fmt = self.factory.CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                DWRITE_FONT_WEIGHT_MEDIUM,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-CN"),
            )?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = self.factory.CreateTextLayout(&wide, &fmt, 200.0, 24.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok(metrics.width.ceil())
        })();
        res.unwrap_or(text.chars().count() as f32 * size)
    }

    pub fn commit(&self, hwnd: HWND, pos: POINT) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pos),
                Some(&self.size),
                Some(self.buffer.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }
}
