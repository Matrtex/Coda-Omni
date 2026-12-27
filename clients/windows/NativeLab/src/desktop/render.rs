// 在预乘透明位图上用 DirectWrite 和 Direct2D 绘制逐字原文、整句译文与玻璃工具条。

use super::layout::{DOUBLE_HEIGHT, SINGLE_HEIGHT};
use crate::{
    glyphs,
    paint::{rgba, transform},
};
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

fn lerp_argb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let mix = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        ((ca + (cb - ca) * t).round() as u32).min(0xff) << shift
    };
    mix(24) | mix(16) | mix(8) | mix(0)
}

pub(super) fn body_stops(p: f32) -> [(f32, u32); 6] {
    let p = p.clamp(0., 1.);
    let front = -0.02 + p * 1.06;
    // 接近句末平滑过渡尾部不透明度，消除 0.999 处突变闪跳并确保唱完不截断。
    let tail = ((p - 0.90) / 0.10).clamp(0., 1.);
    let post = lerp_argb(0xb0c8dcff, 0xffffffff, tail);
    let end = lerp_argb(0x00ffffff, 0xffffffff, tail);
    [
        (0., 0xffffffff),
        ((front - 0.09).clamp(0., 1.), 0xf6eff8ff),
        ((front - 0.036).clamp(0., 1.), 0xffa8ecff),
        (front.clamp(0., 1.), 0xffffffff),
        ((front + 0.028).clamp(0., 1.), post),
        ((front + 0.056).clamp(0., 1.), end),
    ]
}

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

fn color(argb: u32, opacity: f32) -> D2D1_COLOR_F {
    rgba(argb & 0xFFFFFF, opacity * ((argb >> 24) as f32 / 255.))
}

struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Bitmap {
    fn new(w: i32, h: i32) -> Result<Self> {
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

struct Label {
    text: String,
    glyphs: IDWriteTextLayout,
    width: f32,
    height: f32,
    size: f32,
}

fn label(factory: &IDWriteFactory, text: &str, size: f32, width: f32) -> Result<Label> {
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
        let min_size = if size == PRIMARY_SIZE { 24. } else { 18. };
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

/// 锁定态驻留浮现的解锁开锁图标路径（24×24 坐标系，与原生矢量风格一致）。
const UNLOCK_ICON_PATH: &str = concat!(
    "M 8,10 V 7.5 C 8,5.0 10.0,3.2 12.4,3.2 C 14.5,3.2 16.2,4.6 16.6,6.6 ",
    "L 14.7,7.0 C 14.4,5.9 13.5,5.1 12.4,5.1 C 11.0,5.1 9.9,6.1 9.9,7.5 V 10 ",
    "H 17.5 C 18.6,10 19.5,10.9 19.5,12 V 19 C 19.5,20.1 18.6,21 17.5,21 ",
    "H 6.5 C 5.4,21 4.5,20.1 4.5,19 V 12 C 4.5,10.9 5.4,10 6.5,10 H 8 Z ",
    "M 12,13.6 C 11.1,13.6 10.4,14.3 10.4,15.2 C 10.4,15.8 10.7,16.3 11.2,16.6 ",
    "V 18.2 H 12.8 V 16.6 C 13.3,16.3 13.6,15.8 13.6,15.2 C 13.6,14.3 12.9,13.6 12,13.6 Z"
);

pub(super) struct Frame {
    pub progress: f32,
    pub hover: f32,
    pub unlock_alpha: f32,
    pub unlock_hover: bool,
    pub unlock_press: bool,
    pub playing: bool,
    pub light: bool,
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
    pub dpi: u32,
    pub width: f32,
    pub height: f32,
    pub size: SIZE,
    pub limit: f32,
}

impl Canvas {
    pub fn new(dpi: u32, limit: f32) -> Result<Self> {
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
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let scale = dpi as f32 / 96.;
            let buffer = Bitmap::new((limit * scale).ceil() as i32, (DOUBLE_HEIGHT * scale).ceil() as i32)?;
            let mut icons: Vec<(ID2D1PathGeometry, f32)> = [
                ("prev", 13.),
                ("play", 14.5),
                ("next", 13.),
                ("lock", 12.),
                ("close", 11.),
                ("pause", 14.5),
            ]
            .iter()
            .map(|&(key, size)| {
                let d = glyphs::ICONS
                    .iter()
                    .find(|(k, _)| *k == key)
                    .ok_or_else(Error::empty)?
                    .1;
                Ok((glyphs::path(&d2d, d)?, size))
            })
            .collect::<Result<_>>()?;
            icons.push((glyphs::path(&d2d, UNLOCK_ICON_PATH)?, 13.5));
            Ok(Self {
                contours: crate::paint::Contours::new(d2d),
                primary: label(&factory, "", PRIMARY_SIZE, limit)?,
                translation: label(&factory, "", PRIMARY_SIZE * 0.75, limit)?,
                factory,
                target,
                buffer,
                icons,
                static_text: None,
                dpi,
                width: 0.,
                height: 0.,
                size: SIZE::default(),
                limit,
            })
        }
    }

    pub fn measure(&mut self, main: &str, aux: &str) -> Result<bool> {
        if self.width > 0. && main == self.primary.text && aux == self.translation.text {
            return Ok(false);
        }
        let available = self.limit - 40.;
        self.primary = label(&self.factory, main, PRIMARY_SIZE, available)?;
        self.translation = label(&self.factory, aux, self.primary.size * 0.75, available)?;
        self.width = (self.primary.width.max(self.translation.width) + 52.)
            .ceil()
            .clamp(232_f32.min(self.limit), self.limit);
        self.height = if aux.is_empty() { SINGLE_HEIGHT } else { DOUBLE_HEIGHT };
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
            self.static_text = Some(self.cache_text()?);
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
        stops: &[(f32, u32)],
        alpha: f32,
    ) -> Result<ID2D1LinearGradientBrush> {
        let list: Vec<_> = stops
            .iter()
            .map(|&(pos, argb)| D2D1_GRADIENT_STOP {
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
        let h = f.hover;
        let t = &self.target;
        let pill = |x, y, w, h, r| self.contours.get(crate::paint::rect(x, y, w, h), r);
        unsafe {
            // 锁定态悬停驻留：仅在顶部居中呈现一枚轻量圆形解锁图标，不铺设整窗底板。
            if f.unlock_alpha > 0.001 {
                let ua = f.unlock_alpha.clamp(0., 1.);
                let cx = self.width * 0.5;
                let cy = 22.;
                let btn = pill(cx - 14., cy - 14., 28., 28., 14.)?;
                let bg = if f.unlock_press {
                    0xd810141e
                } else if f.unlock_hover {
                    0xc8141824
                } else {
                    0xa612151e
                };
                t.FillGeometry(&btn, &self.solid(bg, ua)?, None);
                t.DrawGeometry(&btn, &self.solid(0x34ffffff, ua)?, 0.85, None);
                let (icon, size) = &self.icons[6];
                let pen = self.solid(0xffffffff, 0.96 * ua)?;
                let mut prior = windows_numerics::Matrix3x2::default();
                t.GetTransform(&mut prior);
                t.SetTransform(&(transform(*size / 24., cx - *size * 0.5, cy - *size * 0.5) * prior));
                t.FillGeometry(icon, &pen, None);
                t.SetTransform(&prior);
                return Ok(());
            }
            let outer = pill(4., 2., self.width - 8., self.height - 4., 16.)?;
            // 极低透明度仅保留未锁定时歌词区域鼠标命中，锁定时由窗口样式真正穿透。
            t.FillGeometry(&outer, &self.solid(0x01000000, 1.)?, None);
            if h < 0.001 {
                return Ok(());
            }
            // 网易云风格一体化柔雾深色悬停底板：移除嵌套双层外框，内嵌集成顶栏按钮与柔和圆底反馈。
            let backdrop = if f.light { 0x8e151822 } else { 0x9810131c };
            t.FillGeometry(&outer, &self.solid(backdrop, h)?, None);
            t.DrawGeometry(&outer, &self.solid(0x1cffffff, h)?, 0.75, None);
            let pen = self.solid(0xffffffff, 0.92 * h)?;
            for (i, &dx) in super::layout::CENTERS.iter().enumerate() {
                let idx = if i == 1 && f.playing { 5 } else { i };
                let (icon, size) = &self.icons[idx];
                let mid = self.width * 0.5 + dx;
                let btn = (i + 1) as u8;
                let radius = if i == 1 { 13. } else { 12. };
                if f.pressed == btn {
                    t.FillGeometry(
                        &pill(mid - radius, 22. - radius, radius * 2., radius * 2., radius)?,
                        &self.solid(0x3affffff, h)?,
                        None,
                    );
                } else if f.hovered == btn {
                    t.FillGeometry(
                        &pill(mid - radius, 22. - radius, radius * 2., radius * 2., radius)?,
                        &self.solid(0x22ffffff, h)?,
                        None,
                    );
                }
                let mut prior = windows_numerics::Matrix3x2::default();
                t.GetTransform(&mut prior);
                let offset = transform(*size / 24., mid - *size * 0.5, 22. - *size * 0.5);
                t.SetTransform(&(offset * prior));
                t.FillGeometry(icon, &pen, None);
                t.SetTransform(&prior);
            }
            let sep_x = self.width * 0.5 + 14.0;
            t.DrawLine(
                point(sep_x, 15.5),
                point(sep_x, 28.5),
                &self.solid(0xffffffff, 0.16 * h)?,
                1.,
                None,
            );
        }
        Ok(())
    }

    // 字体、底色与柔化阴影只在换行时重新栅格化，逐帧只调整波峰所在的渐变层。
    fn cache_text(&self) -> Result<ID2D1Bitmap> {
        unsafe {
            let t = self.target.CreateCompatibleRenderTarget(
                None,
                None,
                None,
                D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
            )?;
            t.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            t.BeginDraw();
            t.Clear(Some(&rgba(0, 0.)));
            for (label, y, base, halo_r, halo_a, blur, depth, strength) in [
                (&self.primary, PRIMARY_Y, 0xb8c8d4e4, 1.3, 0.24_f32, 9.5, 1.6, 0.88_f32),
                (&self.translation, TRANSLATION_Y, 0xfff0f6ff, 1.35, 0.58_f32, 7., 1.3, 0.80_f32),
            ] {
                if label.text.is_empty() {
                    continue;
                }
                let x = (self.width - label.width) * 0.5;
                let y = y - label.height * 0.5;
                // 贴边深色描边轮廓确保浅色/纯白窗口上方仍保持高可读性，再用柔和投影还原纵深。
                let halo = self.solid(0xff080b12, halo_a)?;
                for i in 0..8 {
                    let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    t.DrawTextLayout(
                        point(x + halo_r * cos, y + halo_r * sin + 0.5),
                        &label.glyphs,
                        &halo,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
                let shade = self.solid(0xff080b12, 1. - (1. - strength).powf(1. / 24.))?;
                for i in 0..24 {
                    let u = (i as f32 + 0.5) / 24.;
                    let r = blur / 3. * (-2. * u.ln()).sqrt();
                    let (sin, cos) = (i as f32 * 2.3999631).sin_cos();
                    t.DrawTextLayout(
                        point(x + r * cos, y + r * sin + depth),
                        &label.glyphs,
                        &shade,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
                t.DrawTextLayout(
                    point(x, y),
                    &label.glyphs,
                    &self.solid(base, 1.)?,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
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
        let at = point(
            (self.width - self.primary.width) * 0.5,
            PRIMARY_Y - self.primary.height * 0.5,
        );
        let p = f.progress.clamp(0., 1.);
        if p <= 0.002 {
            return Ok(());
        }
        let front = -0.02 + p * 1.06;
        let from = point(at.X, at.Y + 0.34 * self.primary.height);
        let to = point(at.X + self.primary.width, at.Y + 0.66 * self.primary.height);
        let stops = body_stops(p);
        let body = self.gradient(from, to, &stops, 1.)?;
        let intensity = 0.25 + 0.75 * (p * std::f32::consts::PI).sin();
        let crest = self.gradient(
            from,
            to,
            &[
                (front - 0.055, 0x008ce6ff),
                (front, 0xe6ffffff),
                (front + 0.055, 0x009ee8ff),
            ],
            intensity,
        )?;
        unsafe {
            let draw = |pos, b: &ID2D1LinearGradientBrush| {
                self.target.DrawTextLayout(
                    pos,
                    &self.primary.glyphs,
                    b,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                )
            };
            draw(at, &body);
            let glow = self.gradient(
                from,
                to,
                &[
                    (front - 0.055, 0x0074d8ff),
                    (front, 0xff74d8ff),
                    (front + 0.055, 0x0074d8ff),
                ],
                0.10 * intensity,
            )?;
            for (dx, dy) in [
                (-2.0, 0.0),
                (2.0, 0.0),
                (0.0, -2.0),
                (0.0, 2.0),
                (-1.4, -1.4),
                (1.4, -1.4),
                (-1.4, 1.4),
                (1.4, 1.4),
            ] {
                draw(point(at.X + dx, at.Y + dy), &glow);
            }
            draw(at, &crest);
        }
        Ok(())
    }

    pub fn present(&self, hwnd: HWND, pos: POINT, f: &Frame) -> Result<()> {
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
            )
        }
    }
}
