// 共用滑杆与水滴透镜，按背景亮度选择原版 SliderLensSpec 的渐变和轨道。
use crate::{
    glass,
    model::{Action, Model},
    paint::*,
};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::Vector2;
struct Lens {
    body: [u32; 3],
    edge: [u32; 3],
    top: u32,
    base: [u32; 2],
    rail: u32,
    blur: f32,
    depth: f32,
    opacity: f32,
    plate: f32,
}
const LIGHT: Lens = Lens {
    body: [0xf0ffffff, 0x64ffffff, 0xd8f2f6ff],
    edge: [0xffffffff, 0xa4ffffff, 0xccdce6f8],
    top: 0xe8ffffff,
    base: [0x00d4e8ff, 0x9ae4f0ff],
    rail: 0x22141620,
    blur: 8.5,
    depth: 1.6,
    opacity: 0.22,
    plate: 34. / 255.,
};
const DARK: Lens = Lens {
    body: [0xccffffff, 0x42ffffff, 0x94e6f2ff],
    edge: [0xf6ffffff, 0x60ffffff, 0xaeffffff],
    top: 0xceffffff,
    base: [0x008cdcff, 0x78d6eeff],
    rail: 0x36ffffff,
    blur: 10.,
    depth: 2.,
    opacity: 0.46,
    plate: 42. / 255.,
};

fn gradient(p: &Paint, r: Rect, stops: &[(f32, u32)], a: f32, border: bool) -> Result<()> {
    let colors: Vec<_> = stops
        .iter()
        .map(|&(position, c)| D2D1_GRADIENT_STOP {
            position,
            color: rgba(c, (c >> 24) as f32 / 255. * a),
        })
        .collect();
    let radius = (r.bottom - r.top) / 2.;
    let shape = D2D1_ROUNDED_RECT {
        rect: r,
        radiusX: radius,
        radiusY: radius,
    };
    unsafe {
        let target: ID2D1RenderTarget = p.dc.cast()?;
        let stops =
            target.CreateGradientStopCollection(&colors, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = target.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                endPoint: Vector2 {
                    X: r.left,
                    Y: r.bottom,
                },
            },
            None,
            &stops,
        )?;
        if border {
            target.DrawRoundedRectangle(&shape, &brush, 0.95, None);
        } else {
            target.FillRoundedRectangle(&shape, &brush);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Slim,
    Stage,
    Volume,
    PillVolume,
}
// 拖动按胶囊中心可移动的区间做反向映射，端点外拖仍精确吸附到 0 和 1。
pub fn drag_value(x: f32, r: Rect) -> f32 {
    let width = (r.right - r.left).max(1.);
    let half = 11f32.min(width * 0.45);
    ((x - r.left - half) / (width - 2. * half).max(1.)).clamp(0., 1.)
}

fn geometry(width: f32, ratio: f32, thumb: f32, visible: bool) -> (f32, f32) {
    let ratio = ratio.clamp(0., 1.);
    let thumb = thumb.clamp(0., width);
    let center = (width - thumb) * ratio + thumb * 0.5;
    let fill = if !visible {
        width * ratio
    } else if ratio <= 0.0001 {
        0.
    } else if ratio >= 0.9999 {
        width
    } else {
        center
    };
    (center, fill)
}

pub fn draw(p: &Paint, m: &mut Model, r: Rect, style: Style, light: bool) -> Result<()> {
    let slim = style == Style::Slim;
    let pill = style == Style::PillVolume;
    let volume = pill || style == Style::Volume;
    let lens = if light { &LIGHT } else { &DARK };
    let (v, hover, drag) = if volume {
        m.register(r, Action::Volume);
        (m.media.volume(), m.shell.volume.v, m.shell.expansion.v)
    } else {
        m.register(r, Action::Seek);
        (
            (m.time() / m.duration().max(0.01)).clamp(0., 1.),
            m.shell.thumb.v,
            m.shell.stretch.v,
        )
    };
    let cy = (r.top + r.bottom) * 0.5;
    let span = r.right - r.left;
    let track = if slim {
        2. * (1. + 1.08 * hover + 0.07 * drag)
    } else if pill {
        5. * (1. + 0.16 * hover + 0.08 * drag)
    } else {
        4. * (1. + 0.32 * hover + 0.16 * drag)
    };
    let (fg, alpha) = glass::ink(light, false);
    let a = if pill {
        0.
    } else if slim {
        drag
    } else if volume {
        0.96 + 0.04 * hover
    } else {
        hover
    };
    let speed = m.shell.micro.strength * drag;
    let width = (11. + hover * 3. + drag * 8.).clamp(0., span.max(0.));
    let w = (width * (1. + 0.14 * speed)).min(span);
    let h = (11. + hover + drag * 2.) * (1. - 0.08 * speed);
    if span <= 0.5 {
        return Ok(());
    }
    let (center, fill) = geometry(span, v, w, a > 0.001);
    let cx = r.left + center;
    p.fill(
        rect(r.left, cy - track * 0.5, span, track),
        track * 0.5,
        lens.rail,
        (lens.rail >> 24) as f32 / 255.,
    );
    if fill > 0. {
        p.fill(
            rect(r.left, cy - track * 0.5, fill, track),
            track * 0.5,
            fg,
            alpha,
        );
    }
    if a < 0.001 || w < 7. {
        return Ok(());
    }
    let bead = rect(cx - w / 2., cy - h / 2., w, h);
    for step in 1..=8 {
        let d = step as f32 / 8. * lens.blur * 0.55;
        p.fill(
            rect(
                bead.left - d,
                bead.top + lens.depth - d,
                w + 2. * d,
                h + 2. * d,
            ),
            h / 2. + d,
            0,
            a * lens.opacity * lens.plate * 0.24,
        );
    }
    p.fill(
        rect(bead.left + 0.6, bead.top + 0.6, w - 1.2, h - 1.2),
        (h - 1.2) / 2.,
        0,
        a * lens.plate,
    );
    let glass = rect(bead.left + 0.975, bead.top + 0.975, w - 1.95, h - 1.95);
    let [x, y, z] = lens.body;
    gradient(p, glass, &[(0., x), (0.48, y), (1., z)], a, false)?;
    let [x, y, z] = lens.edge;
    gradient(
        p,
        glass,
        &[(0., x), (if light { 0.48 } else { 0.50 }, y), (1., z)],
        a,
        true,
    )?;
    gradient(
        p,
        rect(bead.left + 2.4, bead.top + 1.2, w - 4.8, 3.6),
        &[(0., lens.top), (1., 0xffffff)],
        a,
        false,
    )?;
    gradient(
        p,
        rect(bead.left + 3., bead.bottom - 3.6, w - 6., 2.6),
        &[(0., lens.base[0]), (1., lens.base[1])],
        a,
        false,
    )
}

#[test]
fn slider_keeps_the_lens_inside_the_rail_and_maps_endpoints() {
    let rail = rect(25., 0., 100., 22.);
    for (x, v, c, fill) in [
        (25., 0., 11., 0.),
        (36., 0., 11., 0.),
        (75., 0.5, 50., 50.),
        (114., 1., 89., 100.),
        (125., 1., 89., 100.),
    ] {
        assert_eq!(drag_value(x, rail), v);
        assert_eq!(geometry(100., v, 22., true), (c, fill));
    }
    assert_eq!(geometry(100., 0.25, 11., false).1, 25.);
}
