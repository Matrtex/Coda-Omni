// 读取共享图标的原始矢量轮廓，与正式端使用相同的奇偶填充和两套银盐微粒。
use crate::{
    covers::Pixels,
    paint::{transform, Rect},
};
use std::collections::HashMap;
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};
include!(concat!(env!("OUT_DIR"), "/icons.rs"));

fn name(s: &str) -> Option<&'static str> {
    Some(match s {
        "\u{e80f}" => "home",
        "\u{e721}" => "search",
        "\u{e707}" => "explore",
        "\u{e9d9}" => "nowPlaying",
        "\u{eb51}" | "\u{eb52}" => "liked",
        "\u{e9d2}" => "report",
        "\u{e80a}" => "allPlatforms",
        "\u{e8a9}" => "coverFlow",
        "\u{e77b}" => "platforms",
        "\u{e8b7}" => "localMusic",
        "\u{e7f4}" => "desktopLyrics",
        "\u{e713}" => "settings",
        "\u{e706}" => "themeLight",
        "\u{e708}" => "themeDark",
        "\u{e768}" => "play",
        "\u{e769}" => "pause",
        "\u{e892}" => "prev",
        "\u{e893}" => "next",
        "\u{e8ee}" => "repeatAll",
        "\u{e8ed}" => "repeatOne",
        "\u{e8b1}" => "shuffle",
        "\u{e992}" => "volumeLow",
        "\u{e995}" => "volumeHigh",
        "\u{e8fd}" => "queue",
        "\u{e90a}" => "comments",
        "\u{e8f0}" => "lyrics",
        "\u{e72c}" => "refresh",
        "\u{e710}" => "plus",
        "\u{e711}" | "\u{e8bb}" => "close",
        "\u{e921}" => "minimize",
        "\u{e922}" => "maximize",
        "\u{e923}" => "restore",
        "\u{e70d}" => "chevronDown",
        "\u{e76c}" => "chevronRight",
        "\u{e72b}" | "\u{e76b}" => "chevronLeft",
        "\u{e8d6}" => "musicNote",
        "\u{e74f}" => "volumeMute",
        "\u{e72e}" => "lock",
        "\u{e740}" => "expandDiagonal",
        _ => return None,
    })
}

pub fn path(factory: &ID2D1Factory, d: &str) -> Result<ID2D1PathGeometry> {
    unsafe {
        let path = factory.CreatePathGeometry()?;
        let sink = path.Open()?;
        sink.SetFillMode(D2D1_FILL_MODE_ALTERNATE);
        let mut tokens = d.split([' ', ',']).filter(|s| !s.is_empty());
        let mut p = Vector2::default();
        while let Some(cmd) = tokens.next() {
            let mut n = || tokens.next().unwrap().parse::<f32>().unwrap();
            match cmd {
                "M" => {
                    p = Vector2 { X: n(), Y: n() };
                    sink.BeginFigure(p, D2D1_FIGURE_BEGIN_FILLED);
                }
                "Z" => sink.EndFigure(D2D1_FIGURE_END_CLOSED),
                "L" | "H" | "V" => {
                    if cmd != "V" {
                        p.X = n();
                    }
                    if cmd != "H" {
                        p.Y = n();
                    }
                    sink.AddLine(p);
                }
                "A" => {
                    let size = D2D_SIZE_F {
                        width: n(),
                        height: n(),
                    };
                    let rotation = n();
                    let arc = if n() == 0. {
                        D2D1_ARC_SIZE_SMALL
                    } else {
                        D2D1_ARC_SIZE_LARGE
                    };
                    let sweep = if n() == 0. {
                        D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE
                    } else {
                        D2D1_SWEEP_DIRECTION_CLOCKWISE
                    };
                    p = Vector2 { X: n(), Y: n() };
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: p,
                        size,
                        rotationAngle: rotation,
                        sweepDirection: sweep,
                        arcSize: arc,
                    });
                }
                "C" => {
                    let point1 = Vector2 { X: n(), Y: n() };
                    let point2 = Vector2 { X: n(), Y: n() };
                    p = Vector2 { X: n(), Y: n() };
                    sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                        point1,
                        point2,
                        point3: p,
                    });
                }
                _ => panic!("未支持的项目图标路径 {cmd}"),
            }
        }
        sink.Close()?;
        Ok(path)
    }
}
fn grain(dc: &ID2D1DeviceContext, light: bool, poster: bool) -> Result<ID2D1BitmapBrush> {
    let mut state: u32 = match (poster, light) {
        (true, true) => 0x7e4b219f,
        (true, false) => 0x5a17c93d,
        (false, true) => 0x3c9a61b7,
        (false, false) => 0x62e41f8d,
    };
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state & 255) as i32
    };
    let size = if poster { 256 } else { 96 };
    let mut bgra = Vec::with_capacity(size * size * 4);
    for _ in 0..size * size {
        let n = ((next() + next()) >> 1) - 128;
        let (lum, k, limit) = match (poster, light, n >= 0) {
            (true, true, up) => (if up { 255 } else { 24 }, 1.2, 160),
            (true, false, true) => (242, 1.15, 155),
            (true, false, false) => (10, 1.0, 130),
            (false, true, true) => (255, 0.36, 74),
            (false, true, false) => (12, 0.72, 74),
            (false, false, true) => (246, 0.68, 72),
            _ => (6, 0.34, 72),
        };
        let a = ((n.abs() as f64 * k) as i32).min(limit);
        let v = ((lum * a + 127) / 255) as u8;
        bgra.extend_from_slice(&[v, v, v, a as u8]);
    }
    let bmp = crate::album::upload(
        dc,
        &Pixels {
            width: size as u32,
            height: size as u32,
            bgra,
        },
    )?;
    unsafe {
        let target: ID2D1RenderTarget = dc.cast()?;
        let brush = target.CreateBitmapBrush(&bmp, None, None)?;
        brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR);
        if poster {
            brush.SetExtendModeX(D2D1_EXTEND_MODE_WRAP);
            brush.SetExtendModeY(D2D1_EXTEND_MODE_WRAP);
        } else {
            brush.SetTransform(&transform(0.25, 0., 0.));
        }
        Ok(brush)
    }
}
pub struct Icons {
    shapes: HashMap<&'static str, ID2D1PathGeometry>,
    brush: ID2D1SolidColorBrush,
    noise: [ID2D1BitmapBrush; 2],
    poster: [ID2D1BitmapBrush; 2],
}
impl Icons {
    pub fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        let factory = unsafe { dc.GetFactory()? };
        let shapes = ICONS
            .iter()
            .map(|&(k, d)| Ok((k, path(&factory, d)?)))
            .collect::<Result<_>>()?;
        let brush = unsafe { dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)? };
        Ok(Self {
            shapes,
            brush,
            noise: [grain(dc, false, false)?, grain(dc, true, false)?],
            poster: [grain(dc, false, true)?, grain(dc, true, true)?],
        })
    }
    pub fn poster(&self, dc: &ID2D1DeviceContext, r: Rect, light: bool, opacity: f32) {
        let brush = &self.poster[usize::from(light)];
        unsafe {
            brush.SetOpacity(opacity);
            dc.FillRectangle(&r, brush);
        }
    }
    pub fn draw(
        &self,
        dc: &ID2D1DeviceContext,
        s: &str,
        r: Rect,
        size: f32,
        color: D2D1_COLOR_F,
    ) -> Result<bool> {
        let Some(key) = name(s) else { return Ok(false) };
        let shape = &self.shapes[key];
        let light = color.r * 0.299 + color.g * 0.587 + color.b * 0.114 >= 0.52;
        let grain = &self.noise[usize::from(light)];
        unsafe {
            let mut old = Matrix3x2::default();
            dc.GetTransform(&mut old);
            let factor = size / 24.;
            let delta = transform(
                factor,
                (r.left + r.right - size) * 0.5,
                (r.top + r.bottom - size) * 0.5,
            );
            dc.SetTransform(&(delta * old));
            self.brush.SetColor(&color);
            dc.FillGeometry(shape, &self.brush, None);
            grain.SetOpacity(color.a * if light { 0.14 } else { 0.12 });
            dc.FillGeometry(shape, grain, None);
            dc.SetTransform(&old);
        }
        Ok(true)
    }
}
#[test]
fn every_original_silhouette_builds() {
    let f: ID2D1Factory =
        unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).unwrap() };
    for &(key, d) in ICONS {
        assert!(path(&f, d).is_ok(), "{key}");
    }
    assert_eq!(ICONS.len(), 48);
}
