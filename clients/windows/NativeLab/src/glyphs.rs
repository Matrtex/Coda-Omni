// 读取共享图标的原始矢量轮廓，与正式端使用相同的奇偶填充和两套银盐微粒。
use crate::{
    covers::Pixels,
    paint::{transform, Rect},
};
use std::{
    cell::RefCell,
    collections::HashMap,
};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};
include!(concat!(env!("OUT_DIR"), "/icons.rs"));

/// 补充中档单波动态音量矢量轮廓（与 CodaIconFactory 的 speaker.wave.1.fill 几何完全对齐）。
const VOLUME_MID_PATH: &str = concat!(
    "M 4.2,9.4 H 7.4 L 12.1,5.2 C 12.8,4.6 13.8,5.1 13.8,6.0 V 18.0 ",
    "C 13.8,18.9 12.8,19.4 12.1,18.8 L 7.4,14.6 H 4.2 C 3.3,14.6 2.6,13.9 2.6,13.0 ",
    "V 11.0 C 2.6,10.1 3.3,9.4 4.2,9.4 Z ",
    "M 16.5,8.2 C 17.8,9.2 18.6,10.5 18.6,12.0 C 18.6,13.5 17.8,14.8 16.5,15.8 ",
    "C 16.0,16.1 15.3,16.0 15.0,15.5 C 14.7,15.0 14.8,14.4 15.3,14.0 ",
    "C 16.1,13.5 16.5,12.8 16.5,12.0 C 16.5,11.2 16.1,10.5 15.3,10.0 ",
    "C 14.8,9.6 14.7,9.0 15.0,8.5 C 15.3,8.0 16.0,7.9 16.5,8.2 Z"
);

pub fn icon_path(key: &str) -> Option<&'static str> {
    if key == "volumeMid" {
        return Some(VOLUME_MID_PATH);
    }
    ICONS.iter().find(|&&(k, _)| k == key).map(|&(_, d)| d)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedGlyph {
    pub key: &'static str,
    pub flip_y: bool,
}

/// 将应用内全部图标码位或原版 CodaIconFactory 键名解析为共享矢量轮廓，避免回退系统细线字体。
pub fn resolve(s: &str) -> Option<ResolvedGlyph> {
    if s == "volumeMid" {
        return Some(ResolvedGlyph {
            key: "volumeMid",
            flip_y: false,
        });
    }
    if let Some(&(key, _)) = ICONS.iter().find(|&&(k, _)| k == s) {
        return Some(ResolvedGlyph { key, flip_y: false });
    }
    let (key, flip_y) = match s {
        "\u{e80f}" => ("home", false),
        "\u{e721}" => ("search", false),
        "\u{e707}" => ("explore", false),
        "\u{e9d9}" => ("nowPlaying", false),
        "\u{eb51}" | "\u{eb52}" => ("liked", false),
        "\u{e9d2}" | "\u{e81c}" => ("report", false),
        "\u{e80a}" => ("allPlatforms", false),
        "\u{e8f1}" => ("library", false),
        "\u{e8a9}" => ("coverFlow", false),
        "\u{e77b}" => ("platforms", false),
        "\u{e8b7}" => ("localMusic", false),
        "\u{e7f4}" => ("desktopLyrics", false),
        "\u{e713}" => ("settings", false),
        "\u{e706}" => ("themeLight", false),
        "\u{e708}" => ("themeDark", false),
        "\u{e768}" => ("play", false),
        "\u{e769}" => ("pause", false),
        "\u{e892}" => ("prev", false),
        "\u{e893}" => ("next", false),
        "\u{e8ee}" => ("repeatAll", false),
        "\u{e8ed}" => ("repeatOne", false),
        "\u{e8b1}" => ("shuffle", false),
        "\u{e8ab}" => ("sequence", false),
        "\u{e992}" => ("volumeLow", false),
        "\u{e993}" => ("volumeMid", false),
        "\u{e995}" => ("volumeHigh", false),
        "\u{e8fd}" => ("queue", false),
        "\u{e90a}" => ("comments", false),
        "\u{e8f0}" => ("lyrics", false),
        "\u{e72c}" => ("refresh", false),
        "\u{e710}" => ("plus", false),
        "\u{e711}" | "\u{e8bb}" => ("close", false),
        "\u{e921}" => ("minimize", false),
        "\u{e922}" => ("maximize", false),
        "\u{e923}" => ("restore", false),
        "\u{e70d}" => ("chevronDown", false),
        "\u{e70e}" => ("chevronDown", true),
        "\u{e76c}" => ("chevronRight", false),
        "\u{e72b}" | "\u{e76b}" => ("chevronLeft", false),
        "\u{e74a}" => ("sendUp", false),
        "\u{e8e1}" => ("thumbUp", false),
        "\u{e8d6}" => ("musicNote", false),
        "\u{e74f}" => ("volumeMute", false),
        "\u{e72e}" => ("lock", false),
        "\u{e737}" => ("windowApp", false),
        "\u{e7e8}" => ("power", false),
        "\u{e740}" => ("expandDiagonal", false),
        "\u{e946}" => ("info", false),
        "\u{e735}" => ("starFill", false),
        "\u{e734}" => ("starOutline", false),
        _ => return None,
    };
    Some(ResolvedGlyph { key, flip_y })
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

fn round_stroke(factory: &ID2D1Factory) -> Result<ID2D1StrokeStyle> {
    let props = D2D1_STROKE_STYLE_PROPERTIES {
        startCap: D2D1_CAP_STYLE_ROUND,
        endCap: D2D1_CAP_STYLE_ROUND,
        lineJoin: D2D1_LINE_JOIN_ROUND,
        ..Default::default()
    };
    unsafe { factory.CreateStrokeStyle(&props, None) }
}

/// 绘制与 SidebarView 弹层选中行一致的圆润对勾（11×10 矢量坐标）。
pub fn draw_checkmark(dc: &ID2D1DeviceContext, r: Rect, color: D2D1_COLOR_F) -> Result<()> {
    unsafe {
        let factory = dc.GetFactory()?;
        let style = round_stroke(&factory)?;
        let brush = dc.CreateSolidColorBrush(&color, None)?;
        let cx = (r.left + r.right) * 0.5;
        let cy = (r.top + r.bottom) * 0.5;
        let sx = ((r.right - r.left) / 11.2).min((r.bottom - r.top) / 10.);
        let pt = |x: f32, y: f32| Vector2 {
            X: cx + (x - 5.6) * sx,
            Y: cy + (y - 5.) * sx,
        };
        let stroke = 1.7 * sx;
        dc.DrawLine(pt(1., 5.2), pt(4.1, 8.3), &brush, stroke, Some(&style));
        dc.DrawLine(pt(4.1, 8.3), pt(10.2, 1.8), &brush, stroke, Some(&style));
    }
    Ok(())
}

/// 绘制播放列表当前曲目的三柱律动音浪（对齐 NowPlayingWaveIndicator）。
pub fn draw_wave_indicator(
    dc: &ID2D1DeviceContext,
    r: Rect,
    playing: bool,
    phase: f32,
    color: D2D1_COLOR_F,
) -> Result<()> {
    let cx = (r.left + r.right) * 0.5;
    let bottom = (r.top + r.bottom) * 0.5 + 7.;
    let heights = if playing {
        [
            4.5 + 7.5 * (0.5 + 0.5 * (phase * 7.2).sin()),
            5.5 + 8.5 * (0.5 + 0.5 * (phase * 7.2 + 2.1).sin()),
            4.0 + 7.0 * (0.5 + 0.5 * (phase * 7.2 + 4.2).sin()),
        ]
    } else {
        [5.5, 9.5, 6.5]
    };
    unsafe {
        let brush = dc.CreateSolidColorBrush(&color, None)?;
        for (i, h) in heights.into_iter().enumerate() {
            let x = cx - 6.5 + i as f32 * 5.;
            dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: Rect {
                        left: x,
                        top: bottom - h,
                        right: x + 3.,
                        bottom,
                    },
                    radiusX: 1.5,
                    radiusY: 1.5,
                },
                &brush,
            );
        }
    }
    Ok(())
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
    factory: ID2D1Factory,
    shapes: RefCell<HashMap<&'static str, ID2D1PathGeometry>>,
    marker_stroke: ID2D1StrokeStyle,
    brush: ID2D1SolidColorBrush,
    noise: RefCell<[Option<ID2D1BitmapBrush>; 2]>,
    poster: RefCell<[Option<ID2D1BitmapBrush>; 2]>,
}

impl Icons {
    pub fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        let factory = unsafe { dc.GetFactory()? };
        let brush = unsafe { dc.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)? };
        Ok(Self {
            marker_stroke: round_stroke(&factory)?,
            factory,
            shapes: RefCell::new(HashMap::new()),
            brush,
            noise: RefCell::new([None, None]),
            poster: RefCell::new([None, None]),
        })
    }

    fn shape(&self, key: &'static str) -> Result<ID2D1PathGeometry> {
        if let Some(existing) = self.shapes.borrow().get(key) {
            return Ok(existing.clone());
        }
        let d = icon_path(key).expect("已解析的图标键缺失路径定义");
        let built = path(&self.factory, d)?;
        self.shapes.borrow_mut().insert(key, built.clone());
        Ok(built)
    }

    fn grain_brush(
        slot: &RefCell<[Option<ID2D1BitmapBrush>; 2]>,
        dc: &ID2D1DeviceContext,
        light: bool,
        poster: bool,
    ) -> Result<ID2D1BitmapBrush> {
        let idx = usize::from(light);
        if let Some(existing) = slot.borrow()[idx].as_ref() {
            return Ok(existing.clone());
        }
        let created = grain(dc, light, poster)?;
        slot.borrow_mut()[idx] = Some(created.clone());
        Ok(created)
    }

    // 歌词配色使用细线日月。月亮沿用现有主题轮廓，只描边，避免字体或彩色表情回退。
    pub(crate) fn lyric_marker(
        &self,
        dc: &ID2D1DeviceContext,
        cx: f32,
        cy: f32,
        moon: bool,
        color: D2D1_COLOR_F,
    ) -> Result<()> {
        unsafe {
            self.brush.SetColor(&color);
            if moon {
                let shape = self.shape("themeDark")?;
                let mut old = Matrix3x2::default();
                dc.GetTransform(&mut old);
                dc.SetTransform(&(transform(0.8, cx - 9.6, cy - 9.6) * old));
                dc.DrawGeometry(&shape, &self.brush, 1.6, Some(&self.marker_stroke));
                dc.SetTransform(&old);
            } else {
                let disc = D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: 3.,
                    radiusY: 3.,
                };
                dc.DrawEllipse(&disc, &self.brush, 1.25, None);
                for i in 0..8 {
                    let (dy, dx) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
                    let pt = |r| Vector2 {
                        X: cx + r * dx,
                        Y: cy + r * dy,
                    };
                    dc.DrawLine(
                        pt(5.1),
                        pt(6.5),
                        &self.brush,
                        1.25,
                        Some(&self.marker_stroke),
                    );
                }
            }
        }
        Ok(())
    }

    pub fn poster(&self, dc: &ID2D1DeviceContext, r: Rect, light: bool, opacity: f32) {
        let Ok(brush) = Self::grain_brush(&self.poster, dc, light, true) else {
            return;
        };
        unsafe {
            brush.SetOpacity(opacity);
            dc.FillRectangle(&r, &brush);
        }
    }

    pub fn draw(
        &self,
        dc: &ID2D1DeviceContext,
        s: &str,
        r: Rect,
        size: f32,
        color: D2D1_COLOR_F,
        clip: bool,
    ) -> Result<bool> {
        let Some(glyph) = resolve(s) else {
            return Ok(false);
        };
        let shape = self.shape(glyph.key)?;
        let light = color.r * 0.299 + color.g * 0.587 + color.b * 0.114 >= 0.52;
        let grain = Self::grain_brush(&self.noise, dc, light, false)?;
        unsafe {
            let mut old = Matrix3x2::default();
            dc.GetTransform(&mut old);
            let factor = size / 24.;
            let left = (r.left + r.right - size) * 0.5;
            let top = (r.top + r.bottom - size) * 0.5;
            let delta = if glyph.flip_y {
                Matrix3x2 {
                    M11: -factor,
                    M22: -factor,
                    M31: left + size,
                    M32: top + size,
                    ..Default::default()
                }
            } else {
                transform(factor, left, top)
            };
            let mask = if clip {
                Some(shape.cast::<ID2D1Geometry>()?)
            } else {
                None
            };
            dc.SetTransform(&(delta * old));
            // 原版在填色和银盐层外再套一次同形遮罩，细小星标的边缘覆盖率受它影响。
            if let Some(mask) = mask {
                let mut layer = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: crate::paint::rect(0., 0., 24., 24.),
                    geometricMask: std::mem::ManuallyDrop::new(Some(mask)),
                    maskTransform: transform(1., 0., 0.),
                    opacity: 1.,
                    ..Default::default()
                };
                dc.PushLayer(&layer, None);
                std::mem::ManuallyDrop::drop(&mut layer.geometricMask);
            }
            self.brush.SetColor(&color);
            dc.FillGeometry(&shape, &self.brush, None);
            grain.SetOpacity(color.a * if light { 0.14 } else { 0.12 });
            dc.FillGeometry(&shape, &grain, None);
            if clip {
                dc.PopLayer();
            }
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
        assert_eq!(resolve(key), Some(ResolvedGlyph { key, flip_y: false }));
    }
    assert_eq!(ICONS.len(), 48);
}

#[test]
fn ui_codepoints_all_resolve_to_coda_icon_factory() {
    let required = [
        "\u{e80f}", "\u{e721}", "\u{e707}", "\u{e9d9}", "\u{eb51}", "\u{eb52}", "\u{e9d2}",
        "\u{e81c}", "\u{e80a}", "\u{e8f1}", "\u{e8a9}", "\u{e77b}", "\u{e8b7}", "\u{e7f4}",
        "\u{e713}", "\u{e706}", "\u{e708}", "\u{e768}", "\u{e769}", "\u{e892}", "\u{e893}",
        "\u{e8ee}", "\u{e8ed}", "\u{e8b1}", "\u{e8ab}", "\u{e992}", "\u{e995}", "\u{e8fd}",
        "\u{e90a}", "\u{e8f0}", "\u{e72c}", "\u{e710}", "\u{e711}", "\u{e8bb}", "\u{e921}",
        "\u{e922}", "\u{e923}", "\u{e70d}", "\u{e70e}", "\u{e76c}", "\u{e72b}", "\u{e76b}",
        "\u{e74a}", "\u{e8e1}", "\u{e8d6}", "\u{e74f}", "\u{e72e}", "\u{e737}", "\u{e7e8}",
        "\u{e740}", "\u{e946}", "\u{e735}", "\u{e734}",
    ];
    for code in required {
        assert!(resolve(code).is_some(), "未映射码位 {code:?}");
    }
    let up = resolve("\u{e70e}").unwrap();
    assert_eq!(up.key, "chevronDown");
    assert!(up.flip_y);
}

#[test]
fn icons_initialize_lazily_without_eager_svg_or_grain_build() {
    use windows::Win32::{
        Foundation::HMODULE,
        Graphics::{Direct3D::*, Direct3D11::*, Dxgi::IDXGIDevice},
    };
    unsafe {
        let mut device = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
        .unwrap();
        let dxgi: IDXGIDevice = device.unwrap().cast().unwrap();
        let dc = D2D1CreateDevice(&dxgi, None)
            .unwrap()
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
            .unwrap();
        let icons = Icons::new(&dc).unwrap();
        assert!(icons.shapes.borrow().is_empty());
        assert!(icons.noise.borrow().iter().all(Option::is_none));
        assert!(icons.poster.borrow().iter().all(Option::is_none));
    }
}
