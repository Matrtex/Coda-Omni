// 在预乘透明位图上用 DirectWrite 和 Direct2D 绘制逐字原文、整句译文与玻璃工具条。

use super::layout::{DOUBLE_HEIGHT, SINGLE_HEIGHT};
use super::contrast::Ink;
mod sample;
mod toolbar;
#[cfg(test)]
pub(super) use toolbar::fisheye_toolbar_pill;
pub(super) use toolbar::{create_toolbar_icons, draw_toolbar_chrome};
use crate::paint::rgba;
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
use windows_numerics::Vector2;

const PRIMARY_SIZE: f32 = 30.;
const PRIMARY_Y: f32 = 60.;
const TRANSLATION_Y: f32 = 96.;

#[cfg(test)]
mod tests;

pub(super) fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

pub(super) fn color(argb: u32, opacity: f32) -> D2D1_COLOR_F {
    rgba(argb & 0xFFFFFF, opacity * ((argb >> 24) as f32 / 255.))
}

/// 为分层窗 Direct2D 渲染目标启用高质量灰度抗锯齿与矢量轮廓字形，彻底消除缩放/倾斜锯齿。
pub(super) unsafe fn configure_smooth_text(
    factory: &IDWriteFactory,
    target: &ID2D1RenderTarget,
) {
    target.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
    target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    if let Ok(params) = factory.CreateCustomRenderingParams(
        1.8,
        0.35,
        0.0,
        DWRITE_PIXEL_GEOMETRY_FLAT,
        DWRITE_RENDERING_MODE_OUTLINE,
    ) {
        target.SetTextRenderingParams(&params);
    }
}

/// 经典与鱼眼共用的背景杂乱度自适应紧凑柔影（干净壁纸轻柔、杂乱彩色图标环绕托底，零硬描边/锯齿/额外 GPU pass）。
pub(super) unsafe fn draw_soft_shadow(
    target: &ID2D1RenderTarget,
    glyphs: &IDWriteTextLayout,
    origin: Vector2,
    on_dark_bg: bool,
    opacity: f32,
    scale: f32,
    shadow_boost: f32,
) -> Result<()> {
    let opts = D2D1_DRAW_TEXT_OPTIONS_NO_SNAP;
    let boost = shadow_boost.clamp(0.0, 1.0);
    if on_dark_bg {
        let halo_a = ((0.06 + 0.11 * boost) * opacity).clamp(0.0, 1.0);
        let near_a = ((0.20 + 0.18 * boost) * opacity).clamp(0.0, 1.0);
        let far_a = ((0.12 + 0.12 * boost) * opacity).clamp(0.0, 1.0);
        let r = (0.85 + 0.20 * boost) * scale;
        let halo = target.CreateSolidColorBrush(&color(0xff06090f, halo_a), None)?;
        let near = target.CreateSolidColorBrush(&color(0xff06090f, near_a), None)?;
        let far = target.CreateSolidColorBrush(&color(0xff06090f, far_a), None)?;
        for (dx, dy) in [(-r, -r), (r, -r), (-r, r), (r, r)] {
            target.DrawTextLayout(point(origin.X + dx, origin.Y + dy), glyphs, &halo, opts);
        }
        target.DrawTextLayout(point(origin.X, origin.Y + 2.0 * scale), glyphs, &far, opts);
        target.DrawTextLayout(point(origin.X, origin.Y + 1.0 * scale), glyphs, &near, opts);
    } else {
        let r = 0.85 * scale;
        let halo = target.CreateSolidColorBrush(&color(0xffffffff, (0.04 * opacity).clamp(0., 1.)), None)?;
        let lift = target.CreateSolidColorBrush(&color(0xffffffff, (0.18 * opacity).clamp(0., 1.)), None)?;
        for (dx, dy) in [(-r, -r), (r, -r), (-r, r), (r, r)] {
            target.DrawTextLayout(point(origin.X + dx, origin.Y + dy), glyphs, &halo, opts);
        }
        target.DrawTextLayout(point(origin.X, origin.Y + 2.0 * scale), glyphs, &halo, opts);
        target.DrawTextLayout(point(origin.X, origin.Y + 1.0 * scale), glyphs, &lift, opts);
    }
    Ok(())
}

pub(super) struct Bitmap {
    pub(super) dc: HDC,
    pub(super) bitmap: HBITMAP,
    old: HGDIOBJ,
    pub(super) bits: *const u32,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl Bitmap {
    pub(super) fn new(w: i32, h: i32) -> Result<Self> {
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
            Ok(Self { dc, bitmap, old, bits: ptr.cast(), width: w, height: h })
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

struct Label {
    text: String,
    glyphs: IDWriteTextLayout,
    width: f32,
    height: f32,
    size: f32,
}

fn label(
    factory: &IDWriteFactory,
    text: &str,
    size: f32,
    min_size: f32,
    width: f32,
) -> Result<Label> {
    unsafe {
        let family = w!("Microsoft YaHei UI");
        let fmt = factory.CreateTextFormat(
            family,
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("zh-CN"),
        )?;
        fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        // 显式换行符也会打断 NO_WRAP，逐个替换以保留逐字时间轴的 UTF-16 下标。
        let units: Vec<_> = text.encode_utf16().map(|u| match u {
            10..=13 | 0x85 | 0x2028 | 0x2029 => 32,
            _ => u,
        }).collect();
        let height = (size * 1.6).ceil();
        let glyphs = factory.CreateTextLayout(&units, &fmt, width, height)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        glyphs.GetMetrics(&mut metrics)?;
        // 先按真实字宽适量缩小，达到可读下限再让 DirectWrite 在字形边界省略。
        let fit = ((width - 2.) / metrics.widthIncludingTrailingWhitespace.max(1.)).min(1.);
        let size = (size * fit).max(min_size);
        if fit < 1. {
            glyphs.SetFontSize(size, DWRITE_TEXT_RANGE { startPosition: 0, length: units.len() as u32 })?;
            glyphs.GetMetrics(&mut metrics)?;
        }
        let sign = factory.CreateEllipsisTrimmingSign(&fmt)?;
        glyphs.SetTrimming(
            &DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            },
            &sign,
        )?;
        // 留出 2 DIP 字形外伸余量，避免 DirectWrite 对未超宽歌词误触发末尾省略号。
        let measured = metrics.widthIncludingTrailingWhitespace.max(metrics.width);
        let width = (measured + 2.0).ceil().min(width).max(1.);
        glyphs.SetMaxWidth(width)?;
        Ok(Label {
            text: text.into(),
            glyphs,
            width,
            height,
            size,
        })
    }
}

pub(super) struct Frame {
    pub progress: f32,
    pub hover: f32,
    pub unlock_alpha: f32,
    pub unlock_hover: bool,
    pub unlock_press: bool,
    pub playing: bool,
    pub light: bool,
    pub fisheye: bool,
    pub pressed: u8,
    pub hovered: u8,
}

pub(super) struct Canvas {
    contours: crate::paint::Contours,
    factory: IDWriteFactory,
    target: ID2D1DCRenderTarget,
    buffer: Bitmap,
    primary: Label,
    translation: Label,
    icons: Vec<(ID2D1PathGeometry, f32)>,
    static_text: Option<ID2D1Bitmap>,
    ink: [Ink; 2],
    presented: bool,
    #[cfg(test)]
    pub test_source: Option<HDC>,
    pub dpi: u32,
    pub font_scale: f32,
    pub width: f32,
    pub height: f32,
    pub size: SIZE,
    pub limit: f32,
}

impl Canvas {
    #[cfg(test)]
    pub fn new(dpi: u32, limit: f32) -> Result<Self> {
        Self::new_scaled(dpi, limit, 1.0)
    }

    pub fn new_scaled(dpi: u32, limit: f32, font_scale: f32) -> Result<Self> {
        let font_scale = crate::shell::normalize_desktop_font_scale(font_scale);
        let max_h = Self::double_height_for(font_scale);
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                ..Default::default()
            })?;
            configure_smooth_text(&factory, &target);
            let scale = dpi as f32 / 96.;
            let buffer = Bitmap::new((limit * scale).ceil() as i32, (max_h * scale).ceil() as i32)?;
            let icons = create_toolbar_icons(&d2d)?;
            let p_size = PRIMARY_SIZE * font_scale;
            Ok(Self {
                contours: crate::paint::Contours::new(d2d),
                primary: label(&factory, "", p_size, (24. * font_scale).max(14.), limit)?,
                translation: label(
                    &factory,
                    "",
                    p_size * 0.75,
                    (18. * font_scale).max(12.),
                    limit,
                )?,
                factory,
                target,
                buffer,
                icons,
                static_text: None,
                ink: [Ink::default(); 2],
                presented: false,
                #[cfg(test)]
                test_source: None,
                dpi,
                font_scale,
                width: 0.,
                height: 0.,
                size: SIZE::default(),
                limit,
            })
        }
    }

    fn single_height_for(font_scale: f32) -> f32 {
        if (font_scale - 1.0).abs() < 0.001 {
            SINGLE_HEIGHT
        } else {
            (40. + 58. * font_scale).ceil()
        }
    }

    fn double_height_for(font_scale: f32) -> f32 {
        if (font_scale - 1.0).abs() < 0.001 {
            DOUBLE_HEIGHT
        } else {
            (40. + 84. * font_scale).ceil()
        }
    }

    pub(super) fn primary_y(&self) -> f32 {
        if (self.font_scale - 1.0).abs() < 0.001 {
            PRIMARY_Y
        } else {
            36. + 24. * self.font_scale
        }
    }

    pub(super) fn translation_y(&self) -> f32 {
        if (self.font_scale - 1.0).abs() < 0.001 {
            TRANSLATION_Y
        } else {
            36. + 60. * self.font_scale
        }
    }

    pub fn measure(&mut self, main: &str, aux: &str) -> Result<bool> {
        if self.width > 0. && main == self.primary.text && aux == self.translation.text {
            return Ok(false);
        }
        let available = self.limit - 40.;
        let p_size = PRIMARY_SIZE * self.font_scale;
        self.primary = label(
            &self.factory,
            main,
            p_size,
            (24. * self.font_scale).max(14.),
            available,
        )?;
        self.translation = label(
            &self.factory,
            aux,
            self.primary.size * 0.75,
            (18. * self.font_scale).max(12.),
            available,
        )?;
        self.width = (self.primary.width.max(self.translation.width) + 52.)
            .ceil()
            .clamp(232_f32.min(self.limit), self.limit);
        self.height = if aux.is_empty() {
            Self::single_height_for(self.font_scale)
        } else {
            Self::double_height_for(self.font_scale)
        };
        let scale = self.dpi as f32 / 96.;
        self.size = SIZE {
            cx: (self.width * scale).ceil() as i32,
            cy: (self.height * scale).ceil() as i32,
        };
        let bounds = RECT {
            right: self.size.cx,
            bottom: self.size.cy,
            ..Default::default()
        };
        unsafe {
            self.target.BindDC(self.buffer.dc, &bounds)?;
            self.static_text = None;
        }
        Ok(true)
    }

    /// 用 DirectWrite 精确字形边界将逐字音节跨度映射为水平像素比例（0..=1），消除中英宽窄差异漂移。
    pub fn pixel_progress_for_span(&self, span: crate::media::VerbatimSpan) -> f32 {
        if span.completed {
            return 1.0;
        }
        if self.primary.width <= 1.0 {
            return 0.0;
        }
        match crate::paint::lyrics_verbatim::verbatim_sweep_band(&self.primary.glyphs, span) {
            Some((_, _, sweep_x)) => (sweep_x / self.primary.width).clamp(0.0, 1.0),
            None => 0.0,
        }
    }

    fn gradient(
        &self,
        from: Vector2,
        to: Vector2,
        stops: &[(f32, u32, f32)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let list: Vec<_> = stops
            .iter()
            .map(|&(pos, argb, alpha)| D2D1_GRADIENT_STOP {
                position: pos.clamp(0., 1.),
                color: color(argb, alpha),
            })
            .collect();
        unsafe {
            let stops = self.target.CreateGradientStopCollection(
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
                &stops,
            )
        }
    }

    fn solid(&self, argb: u32, alpha: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&color(argb, alpha), None) }
    }

    fn toolbar(&self, f: &Frame) -> Result<()> {
        draw_toolbar_chrome(&self.target, &self.contours, &self.icons, self.width, self.height, f)
    }

    pub fn set_ink(&mut self, ink: [Ink; 2]) -> bool {
        if self.ink == ink {
            return false;
        }
        self.ink = ink;
        self.static_text = None;
        true
    }

    // 只在换行或换色时重建静态层：缓存原文柔影与整句译文，原文主体在 draw 中单次绘制避免边缘二次叠绘锯齿。
    fn cache_text(&self) -> Result<ID2D1Bitmap> {
        unsafe {
            let t = self.target.CreateCompatibleRenderTarget(
                None,
                None,
                None,
                D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
            )?;
            configure_smooth_text(&self.factory, &t);
            t.BeginDraw();
            t.Clear(Some(&rgba(0, 0.)));
            if !self.primary.text.is_empty() {
                let x = (self.width - self.primary.width) * 0.5;
                let y = self.primary_y() - self.primary.height * 0.5;
                draw_soft_shadow(
                    &t,
                    &self.primary.glyphs,
                    point(x, y),
                    self.ink[0].is_on_dark_bg(),
                    1.0,
                    self.font_scale.clamp(0.85, 1.4),
                    self.ink[0].shadow_boost_norm(),
                )?;
            }
            if !self.translation.text.is_empty() {
                let x = (self.width - self.translation.width) * 0.5;
                let y = self.translation_y() - self.translation.height * 0.5;
                let origin = point(x, y);
                draw_soft_shadow(
                    &t,
                    &self.translation.glyphs,
                    origin,
                    self.ink[1].is_on_dark_bg(),
                    0.88,
                    (self.font_scale * 0.85).clamp(0.75, 1.2),
                    self.ink[1].shadow_boost_norm(),
                )?;
                let fill = t.CreateSolidColorBrush(
                    &color(self.ink[1].sub, self.ink[1].sub_opacity()),
                    None,
                )?;
                t.DrawTextLayout(
                    origin,
                    &self.translation.glyphs,
                    &fill,
                    D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
                );
            }
            t.EndDraw(None, None)?;
            t.GetBitmap()
        }
    }

    fn draw(&self, f: &Frame) -> Result<()> {
        self.toolbar(f)?;
        if let Some(text) = &self.static_text {
            unsafe {
                self.target.DrawBitmap(
                    text,
                    None,
                    1.,
                    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                    None,
                );
            }
        }
        if self.primary.text.is_empty() {
            return Ok(());
        }
        let at = point(
            (self.width - self.primary.width) * 0.5,
            self.primary_y() - self.primary.height * 0.5,
        );
        let p = f.progress.clamp(0., 1.);
        let ink = self.ink[0];
        let t = &self.target;
        let opts = D2D1_DRAW_TEXT_OPTIONS_NO_SNAP;
        unsafe {
            // 原文始终单次绘制（未唱亮白 / 已唱预设主色 / 逐字单通道渐变），彻底杜绝叠绘半透明边缘发毛。
            let pending_a = ink.pending_opacity();
            if p <= 0. {
                t.DrawTextLayout(at, &self.primary.glyphs, &self.solid(ink.pending, pending_a)?, opts);
            } else if p >= 1. {
                t.DrawTextLayout(at, &self.primary.glyphs, &self.solid(ink.sung, 1.)?, opts);
            } else {
                // 按整像素边界拆分为互不重叠的左右裁剪区：左区绘制柔和扫光渐变，右区复用纯色未唱画刷，零叠绘锯齿且未唱侧像素完全恒定。
                let x = at.X + self.primary.width * p;
                let split_x = (x + 1.).ceil().clamp(0., self.width);
                let body = self.gradient(
                    point(x - 19., at.Y),
                    point(split_x, at.Y),
                    &[
                        (0., ink.sung, 1.),
                        (0.58, ink.glow, 1.),
                        (0.88, ink.tip, 1.),
                        (1., ink.pending, pending_a),
                    ],
                )?;
                let left_clip = D2D_RECT_F {
                    left: 0.,
                    top: 0.,
                    right: split_x,
                    bottom: self.height,
                };
                let right_clip = D2D_RECT_F {
                    left: split_x,
                    top: 0.,
                    right: self.width,
                    bottom: self.height,
                };
                t.PushAxisAlignedClip(&left_clip, D2D1_ANTIALIAS_MODE_ALIASED);
                t.DrawTextLayout(at, &self.primary.glyphs, &body, opts);
                t.PopAxisAlignedClip();
                if split_x < self.width {
                    t.PushAxisAlignedClip(&right_clip, D2D1_ANTIALIAS_MODE_ALIASED);
                    t.DrawTextLayout(at, &self.primary.glyphs, &self.solid(ink.pending, pending_a)?, opts);
                    t.PopAxisAlignedClip();
                }
            }
        }
        Ok(())
    }

    pub fn present(&mut self, hwnd: HWND, pos: POINT, f: &Frame) -> Result<()> {
        if self.static_text.is_none() {
            self.static_text = Some(self.cache_text()?);
        }
        unsafe {
            self.target.BeginDraw();
            self.target.Clear(Some(&rgba(0, 0.)));
            let result = self.draw(f);
            self.target.EndDraw(None, None)?;
            result?;
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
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
            )?;
            self.presented = true;
            Ok(())
        }
    }
}
