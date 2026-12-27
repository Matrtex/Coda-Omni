// 共用滑杆与播放舞台进度条：自适应深浅主题实心滑块、极轻紧贴微影与平滑轨道膨胀。
use crate::{
    glass,
    model::{Action, Model},
    paint::*,
};
use windows::core::Result;

/// 播放大屏进度条静息态高度（整数半高，确保物理像素边缘锐利）。
pub const STAGE_REST_TRACK_H: f32 = 4.0;

#[derive(Clone, Copy)]
struct Tone {
    rail_col: u32,
    rail_rest: f32,
    rail_active: f32,
    fill_col: u32,
    fill_rest: f32,
    fill_active: f32,
    thumb_col: u32,
    shadow_outer: f32,
    shadow_inner: f32,
}

const STAGE_LIGHT: Tone = Tone {
    rail_col: 0x141620,
    rail_rest: 0.13,
    rail_active: 0.17,
    fill_col: 0x2a2c34,
    fill_rest: 0.78,
    fill_active: 0.96,
    thumb_col: 0x2a2c34,
    shadow_outer: 0.04,
    shadow_inner: 0.07,
};

const STAGE_DARK: Tone = Tone {
    rail_col: 0xffffff,
    rail_rest: 0.22,
    rail_active: 0.28,
    fill_col: 0xffffff,
    fill_rest: 0.86,
    fill_active: 1.00,
    thumb_col: 0xffffff,
    shadow_outer: 0.06,
    shadow_inner: 0.09,
};

fn tone_for(style: Style, light: bool) -> Tone {
    if style == Style::StageCanvas {
        return if light { STAGE_LIGHT } else { STAGE_DARK };
    }
    let (fill_col, fill_alpha) = glass::ink(light, false);
    if light {
        Tone {
            rail_col: 0x141620,
            rail_rest: 34. / 255.,
            rail_active: 42. / 255.,
            fill_col,
            fill_rest: fill_alpha,
            fill_active: fill_alpha,
            thumb_col: 0x1c1e26,
            shadow_outer: 0.04,
            shadow_inner: 0.07,
        }
    } else {
        Tone {
            rail_col: 0xffffff,
            rail_rest: 54. / 255.,
            rail_active: 66. / 255.,
            fill_col,
            fill_rest: fill_alpha,
            fill_active: 1.0,
            thumb_col: 0xffffff,
            shadow_outer: 0.06,
            shadow_inner: 0.09,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Slim,
    #[cfg(test)]
    Stage,
    StageCanvas,
    Volume,
    PillVolume,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Metrics {
    track_h: f32,
    bead_alpha: f32,
    bead_w: f32,
    bead_h: f32,
    center: f32,
    fill: f32,
}

// 拖动按滑块中心可移动的区间做反向映射，端点外拖仍精确吸附到 0 和 1。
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

/// 计算各样式轨道高度、滑块显隐尺寸与已播填充长度；空曲目保持静默不膨胀。
fn layout(
    style: Style,
    span: f32,
    ratio: f32,
    has_span: bool,
    hover: f32,
    drag: f32,
    speed: f32,
) -> Metrics {
    let slim = style == Style::Slim;
    let stage_canvas = style == Style::StageCanvas;
    let pill = style == Style::PillVolume;
    let volume = pill || style == Style::Volume;
    let hover = if has_span { hover.clamp(0., 1.) } else { 0. };
    let drag = if has_span { drag.clamp(0., 1.) } else { 0. };
    let active = hover.max(drag);
    let ratio = if has_span { ratio.clamp(0., 1.) } else { 0. };
    let span = span.max(0.);
    let track_h = if slim {
        2.4 * (1. + 1.08 * hover + 0.07 * drag)
    } else if stage_canvas {
        STAGE_REST_TRACK_H + 1.2 * active + 0.8 * drag
    } else if pill {
        5.6 * (1. + 0.16 * hover + 0.08 * drag)
    } else {
        4.0 * (1. + 0.32 * hover + 0.16 * drag)
    };
    let bead_alpha = if pill || !has_span {
        0.
    } else if slim {
        drag
    } else if stage_canvas {
        active
    } else if volume {
        0.96 + 0.04 * hover
    } else {
        hover
    };
    let (bead_w, bead_h) = if stage_canvas {
        // 播放大屏滑块采用纯净正圆，悬停 12px、拖动 14px，与轨道中心同轴对齐。
        let diameter = (6.0 + 6.0 * active + 2.0 * drag).clamp(0., span);
        (diameter, diameter)
    } else {
        let stretch = speed.clamp(0., 1.) * drag;
        let width = (11. + hover * 3. + drag * 8.).clamp(0., span);
        let w = (width * (1. + 0.14 * stretch)).min(span);
        let h = (11. + hover + drag * 2.) * (1. - 0.08 * stretch);
        (w, h)
    };
    let (center, target_fill) = geometry(span, ratio, bead_w, bead_alpha > 0.001);
    let fill = if stage_canvas && ratio > 0.0001 && ratio < 0.9999 {
        let raw_fill = span * ratio;
        raw_fill + (target_fill - raw_fill) * bead_alpha
    } else {
        target_fill
    };
    Metrics {
        track_h,
        bead_alpha,
        bead_w,
        bead_h,
        center,
        fill,
    }
}

pub fn draw(p: &Paint, m: &mut Model, r: Rect, style: Style, light: bool) -> Result<()> {
    let volume = matches!(style, Style::Volume | Style::PillVolume);
    let tone = tone_for(style, light);
    let (v, has_span, hover, drag) = if volume {
        m.register(r, Action::Volume);
        (
            m.media.volume(),
            true,
            m.shell.volume.v,
            m.shell.expansion.v,
        )
    } else {
        m.register(r, Action::Seek);
        let dur = m.duration();
        let has_span = dur > 0.0001;
        (
            if has_span {
                (m.time() / dur).clamp(0., 1.)
            } else {
                0.
            },
            has_span,
            m.shell.thumb.v,
            m.shell.stretch.v,
        )
    };
    let span = r.right - r.left;
    if span <= 0.5 {
        return Ok(());
    }
    let metrics = layout(
        style,
        span,
        v,
        has_span,
        hover,
        drag,
        m.shell.micro.strength,
    );
    let active = if has_span {
        hover.max(drag).clamp(0., 1.)
    } else {
        0.
    };
    paint_slider(r, tone, metrics, active, |bounds, radius, color, alpha| {
        p.fill(bounds, radius, color, alpha);
        Ok(())
    })
}

// 分层窗使用自己的 D2D 目标，几何、颜色和绘制顺序与主窗口音量控件一致。
pub(crate) fn draw_volume(
    r: Rect,
    light: bool,
    volume: f32,
    hover: bool,
    drag: bool,
    fill: impl FnMut(Rect, f32, u32, f32) -> Result<()>,
) -> Result<()> {
    let active = u8::from(hover || drag) as f32;
    let metrics = layout(Style::Volume, r.right - r.left, volume, true, active, u8::from(drag) as f32, 0.);
    paint_slider(r, tone_for(Style::Volume, light), metrics, active, fill)
}

fn paint_slider(
    r: Rect,
    tone: Tone,
    metrics: Metrics,
    active: f32,
    mut fill: impl FnMut(Rect, f32, u32, f32) -> Result<()>,
) -> Result<()> {
    let span = r.right - r.left;
    let cy = (r.top + r.bottom) * 0.5;
    let track_r = metrics.track_h * 0.5;
    let rail_a = tone.rail_rest + (tone.rail_active - tone.rail_rest) * active;
    fill(
        rect(r.left, cy - track_r, span, metrics.track_h),
        track_r,
        tone.rail_col,
        rail_a,
    )?;
    let a = metrics.bead_alpha;
    let (w, h) = (metrics.bead_w, metrics.bead_h);
    let show_thumb = a >= 0.001 && w >= 3.;
    let cx = r.left + metrics.center;
    let bead = rect(cx - w * 0.5, cy - h * 0.5, w, h);
    let radius = h * 0.5;
    if show_thumb {
        // 先于已播轨道绘制极轻紧贴微影，既在未播区与亮色背景处提供立体分离，又避免在已播轨道左侧留下灰线接缝。
        for (expand, dy, alpha) in [
            (1.2, 0.6, tone.shadow_outer * a),
            (0.4, 0.3, tone.shadow_inner * a),
        ] {
            fill(
                rect(
                    bead.left - expand,
                    bead.top + dy - expand,
                    w + 2. * expand,
                    h + 2. * expand,
                ),
                radius + expand,
                0x000000,
                alpha,
            )?;
        }
    }
    if metrics.fill > 0. {
        let fill_a = tone.fill_rest + (tone.fill_active - tone.fill_rest) * active;
        fill(
            rect(r.left, cy - track_r, metrics.fill, metrics.track_h),
            track_r,
            tone.fill_col,
            fill_a,
        )?;
    }
    if show_thumb {
        // 实心不透明滑块：快速收敛至 100% 不透明，与已播轨道无缝衔接，零透底切割或金属反光。
        let solid_a = (a * 2.2).clamp(0., 1.);
        fill(bead, radius, tone.thumb_col, solid_a)?;
    }
    Ok(())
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

#[test]
fn slider_styles_match_wpf_thickness_thumb_visibility_and_empty_guard() {
    let slim_idle = layout(Style::Slim, 200., 0.4, true, 0., 0., 0.);
    let slim_hover = layout(Style::Slim, 200., 0.4, true, 1., 0., 0.);
    let slim_drag = layout(Style::Slim, 200., 0.4, true, 1., 1., 0.);
    assert!((slim_idle.track_h - 2.4).abs() < 1e-4);
    assert!((slim_hover.track_h - 2.4 * 2.08).abs() < 1e-3);
    assert!((slim_drag.track_h - 2.4 * 2.15).abs() < 1e-3);
    assert_eq!(slim_hover.bead_alpha, 0.);
    assert_eq!(slim_drag.bead_alpha, 1.);
    assert_eq!(slim_drag.bead_w, 22.);
    assert_eq!(slim_drag.bead_h, 14.);

    let pill = layout(Style::PillVolume, 110., 0.5, true, 1., 1., 1.);
    assert!((pill.track_h - 5.6 * 1.24).abs() < 1e-3);
    assert_eq!(pill.bead_alpha, 0.);
    assert_eq!(pill.fill, 55.);

    let stage_vol = layout(Style::Volume, 200., 0.5, true, 0., 0., 0.);
    assert!((stage_vol.track_h - 4.0).abs() < 1e-4);
    assert!((stage_vol.bead_alpha - 0.96).abs() < 1e-4);

    // 空曲目时长为零时，悬停与拖动均不膨胀或绘制滑块。
    let empty = layout(Style::Stage, 200., 0.5, false, 1., 1., 1.);
    assert!((empty.track_h - 4.0).abs() < 1e-4);
    assert_eq!(empty.bead_alpha, 0.);
    assert_eq!(empty.fill, 0.);
}

#[test]
fn stage_canvas_slider_uses_crisp_circular_thumb_and_smooth_fill_transition() {
    let rest = layout(Style::StageCanvas, 1000., 0.05, true, 0., 0., 0.);
    assert!((rest.track_h - STAGE_REST_TRACK_H).abs() < 1e-4);
    assert_eq!(rest.bead_alpha, 0.);
    assert!((rest.fill - 50.).abs() < 1e-4);

    // 悬停过渡中段已播填充平滑插值，无端点突变。
    let mid = layout(Style::StageCanvas, 1000., 0.05, true, 0.5, 0., 0.);
    assert!(mid.fill > 50. && mid.fill < mid.center);
    assert!((mid.bead_w - mid.bead_h).abs() < 1e-4);

    // 悬停与拖动保持正圆实心滑块，轨道分别平滑增厚至 5.2px 与 6.0px。
    let hover = layout(Style::StageCanvas, 1000., 0.35, true, 1., 0., 0.);
    assert!((hover.track_h - 5.2).abs() < 1e-4);
    assert_eq!(hover.bead_alpha, 1.);
    assert!((hover.bead_w - 12.).abs() < 1e-4);
    assert!((hover.bead_h - 12.).abs() < 1e-4);
    assert!((hover.fill - hover.center).abs() < 1e-4);

    let drag = layout(Style::StageCanvas, 1000., 0.35, true, 1., 1., 1.);
    assert!((drag.track_h - 6.0).abs() < 1e-4);
    assert_eq!(drag.bead_alpha, 1.);
    assert!((drag.bead_w - 14.).abs() < 1e-4);
    assert!((drag.bead_h - 14.).abs() < 1e-4);

    // 深浅主题均使用无透底实心色且阴影保持极轻紧贴。
    for light in [false, true] {
        let tone = tone_for(Style::StageCanvas, light);
        assert_eq!(tone.thumb_col, tone.fill_col);
        assert!(tone.shadow_outer <= 0.06 && tone.shadow_inner <= 0.09);
    }

    // 空曲目在舞台底栏同样保持静息高度与零滑块。
    let empty = layout(Style::StageCanvas, 1000., 0.5, false, 1., 1., 0.);
    assert!((empty.track_h - STAGE_REST_TRACK_H).abs() < 1e-4);
    assert_eq!(empty.bead_alpha, 0.);
    assert_eq!(empty.fill, 0.);
}
