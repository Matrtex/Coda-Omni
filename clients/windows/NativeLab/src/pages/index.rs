// 唱片内页共享的分组、轻操作、开关和分段选项。仅在选项变化时驱动有限过渡。
use super::*;
use crate::interactions::Kind;
use crate::poster::color_math::lerp_rgb;
use std::collections::HashMap;

pub(super) const GROUP_RADIUS: f32 = 16.;
pub(super) const PAD_X: f32 = 20.;
const TRACK_RADIUS: f32 = 10.;
const INSET: f32 = 2.5;
const TILE_RADIUS: f32 = TRACK_RADIUS - INSET;

// 沿用整组底面的连续曲率，仅把着色限制到当前行。无需为每行再建一层几何遮罩。
pub(super) fn row_feedback(p: &Paint, group: Rect, row: Rect, color: u32, opacity: f32) {
    if opacity <= 0. {
        return;
    }
    // 只裁相邻行之间的分界。外沿留给连续圆角抗锯齿，避免非整数 DPI 下剪掉半个像素。
    let partial = row.top > group.top || row.bottom < group.bottom;
    if partial {
        p.clip(Rect {
            left: group.left - 2.,
            right: group.right + 2.,
            top: if row.top > group.top {
                row.top
            } else {
                group.top - 2.
            },
            bottom: if row.bottom < group.bottom {
                row.bottom
            } else {
                group.bottom + 2.
            },
        });
    }
    p.fill(group, GROUP_RADIUS, color, opacity);
    if partial {
        p.unclip();
    }
}

// 计算右侧值下拉/跳转触发器的自适应悬停与命中矩形（实测文本宽 + 图标 + 左右对称 11 DIP 内边距）。
pub(crate) fn trailing_trigger_rect(
    right_edge: f32,
    top: f32,
    height: f32,
    text_w: f32,
    icon_w: f32,
    pad_x: f32,
    icon_gap: f32,
    max_w: f32,
) -> Rect {
    let min_w = pad_x * 2. + icon_w;
    let width = (pad_x + text_w.ceil() + icon_gap + icon_w + pad_x)
        .min(max_w.max(min_w))
        .max(min_w);
    rect(right_edge - width, top, width, height)
}

// 滑块和悬停共用同一个内轮廓，命中区仍覆盖槽的全高。
fn segment_tile(track: Rect, width: f32, position: f32) -> Rect {
    rect(
        track.left + INSET + position * width,
        track.top + INSET,
        width,
        track.bottom - track.top - INSET * 2.,
    )
}

#[derive(Default)]
pub(crate) struct State {
    pub expanded: bool,
    pub viewport: f32,
    pub controls: Vec<(Rect, Action)>,
    pub columns: usize,
    pub drag: Option<super::hub::SourceDrag>,
    pub restore_focus: Option<Action>,
    slides: HashMap<Cmd, Slide>,
}
struct Slide {
    start: f32,
    end: f32,
    time: f32,
    duration: f32,
    bounds: Rect,
    dirty: std::cell::Cell<bool>,
}
impl Slide {
    fn value(&self) -> f32 {
        let p = (self.time / self.duration).min(1.);
        if p == 1. {
            return self.end;
        }
        if p == 0. {
            return self.start;
        }
        // 按时间反解贝塞尔 (0.2, 0, 0, 1)，仅在选中片移动中计算。
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..12 {
            let t = (lo + hi) * 0.5;
            if t * (0.6 + t * (-1.2 + 1.6 * t)) < p {
                lo = t;
            } else {
                hi = t;
            }
        }
        let t = (lo + hi) * 0.5;
        self.start + (self.end - self.start) * t * t * (3. - 2. * t)
    }
}
impl State {
    pub fn moving(&self) -> bool {
        self.slides.values().any(|v| v.time < v.duration)
    }
    pub fn tick(&mut self, dt: f32) -> bool {
        let mut dirty = false;
        for v in self.slides.values_mut().filter(|v| v.time < v.duration) {
            v.time = (v.time + dt).min(v.duration);
            v.dirty.set(true);
            dirty = true;
        }
        dirty
    }
    pub fn dirty_regions(&self) -> impl Iterator<Item = Rect> + '_ {
        self.slides
            .values()
            .filter(|v| v.dirty.replace(false))
            .map(|v| v.bounds)
    }
    fn position(&mut self, cmd: Cmd, end: f32, bounds: Rect, duration: f32) -> f32 {
        let v = self.slides.entry(cmd).or_insert(Slide {
            start: end,
            end,
            time: duration,
            duration,
            bounds,
            dirty: Default::default(),
        });
        v.bounds = bounds;
        if v.end != end {
            v.start = v.value();
            v.end = end;
            v.time = if crate::desktop::animations() {
                0.
            } else {
                duration
            };
        }
        v.value()
    }
}
pub(crate) fn red(m: &Model) -> u32 {
    if m.light {
        0xe52240
    } else {
        0xfa2d48
    }
}
pub(crate) fn paper(m: &Model) -> u32 {
    if m.light {
        0xf0f0f3
    } else {
        0x1b1c20
    }
}
pub(crate) fn muted(m: &Model) -> u32 {
    if m.light {
        0x646773
    } else {
        0xb1b3bc
    }
}
pub(crate) fn right(p: &Paint, label: &str, r: Rect, size: f32, font: Font, c: u32) -> Result<()> {
    let w = (p.measure_width(label, size, font).ceil() + 3.).min(r.right - r.left);
    p.text(
        label,
        Rect {
            left: r.right - w,
            ..r
        },
        size,
        font,
        c,
        1.,
    )
}
pub(crate) fn mark(p: &Paint, m: &Model, x: f32, y: f32, text: &str) -> Result<()> {
    p.text(text, rect(x, y - 10., 136., 20.), 11.5, Semi, red(m), 0.96)
}
pub(crate) const GROUP_TITLE_X: f32 = X + 6.;

impl Scene {
    pub(crate) fn index_title(
        &self,
        m: &Model,
        y: f32,
        label: &str,
        subtitle: &str,
    ) -> Result<()> {
        self.p
            .text(label, rect(X, y, 200., 42.), 33., Semi, ink(m), 1.)?;
        let x = X + self.p.measure_width(label, 33., Semi) + 14.;
        if !subtitle.is_empty() && self.w - x > 200. {
            self.p
                .text(subtitle, rect(x, y + 17., 180., 22.), 15.5, Semi, red(m), 1.)?;
        }
        Ok(())
    }
    pub(crate) fn group_title(
        &self,
        m: &Model,
        y: f32,
        label: &str,
        stat: &str,
    ) -> Result<()> {
        if y + 28. < 0. || y > self.h {
            return Ok(());
        }
        self.p
            .text(label, rect(GROUP_TITLE_X, y, 280., 24.), 16., Semi, ink(m), 1.)?;
        if !stat.is_empty() && self.w - X > 430. {
            right(
                &self.p,
                stat,
                rect(X + 254., y, self.w - X - 294., 24.),
                11.5,
                Mono,
                muted(m),
            )?;
        }
        Ok(())
    }
    pub(crate) fn index_action_width(&self, text: &str) -> f32 {
        (self.p.measure_width(text, 13.5, Center).ceil() + 22.).max(54.)
    }
    /// 绘制右侧自适应悬停的文本+箭头触发器，确保悬停灰块与点击命中区严格紧贴实测内容。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn trailing_value_trigger(
        &self,
        m: &mut Model,
        right_edge: f32,
        top: f32,
        height: f32,
        max_w: f32,
        text: &str,
        font_size: f32,
        icon: &str,
        cmd: Cmd,
    ) -> Result<Rect> {
        const PAD_X: f32 = 11.;
        const ICON_GAP: f32 = 5.;
        const ICON_W: f32 = 12.;
        let text_w = self.p.measure_width(text, font_size, Text);
        let r = trailing_trigger_rect(
            right_edge, top, height, text_w, ICON_W, PAD_X, ICON_GAP, max_w,
        );
        let a = Action::Do(cmd);
        m.register(r, a);
        let (_, hover, press) = m.effect(Kind::Row, a, r);
        self.p.fill(r, 9., ink(m), hover * 0.04 + press * 0.04);
        let text_box = Rect {
            left: r.left + PAD_X,
            right: (r.right - PAD_X - ICON_W - ICON_GAP).max(r.left + PAD_X + 1.),
            ..r
        };
        right(&self.p, text, text_box, font_size, Text, muted(m))?;
        self.p.text(
            icon,
            rect(r.right - PAD_X - ICON_W, r.top, ICON_W, height),
            11.,
            Icon,
            muted(m),
            1.,
        )?;
        Ok(r)
    }
    pub(crate) fn index_action(
        &self,
        m: &mut Model,
        r: Rect,
        text: &str,
        cmd: Cmd,
        soft: bool,
        disabled: bool,
    ) -> Result<()> {
        if r.bottom <= 0. || r.top >= self.h {
            return Ok(());
        }
        let a = Action::Do(cmd);
        let (face, h, d) = if disabled {
            (r, 0., 0.)
        } else {
            m.register(r, a);
            m.effect(Kind::Button, a, r)
        };
        if soft {
            self.p
                .fill(face, 9., red(m), if m.light { 0.085 } else { 0.15 });
        }
        self.p.fill(face, 9., ink(m), 0.04 * h + 0.04 * d);
        self.p.text(
            text,
            face,
            13.5,
            Center,
            red(m),
            if disabled { 0.52 } else { 1. },
        )
    }
    pub(crate) fn index_toggle(
        &self,
        m: &mut Model,
        group: Rect,
        hit: Rect,
        on: bool,
        cmd: Cmd,
    ) -> Result<()> {
        let a = Action::Do(cmd);
        m.register(hit, a);
        let (_, h, d) = m.effect(Kind::Row, a, hit);
        row_feedback(&self.p, group, hit, ink(m), 0.04 * h + 0.04 * d);
        let x = hit.right - PAD_X - 37.;
        let y = (hit.top + hit.bottom) * 0.5;
        let r = rect(x, y - 11., 37., 22.);
        let t = m.shell.index.position(cmd, on as u8 as f32, r, 0.16);
        let off = if m.light { 0xced0d6 } else { 0x484950 };
        self.p.fill(r, 11., lerp_rgb(off, red(m), t), 1.);
        let cx = x + 11. + 15. * t;
        self.p.fill(rect(cx - 9., y - 8., 18., 18.), 9., 0, 0.13);
        self.p.switch_thumb(cx, y)?;
        self.p
            .fill(rect(cx - 1.3, y - 1.3, 2.6, 2.6), 1.3, 0xa4a5ae, 0.88);
        Ok(())
    }
    pub(crate) fn segment(
        &self,
        m: &mut Model,
        r: Rect,
        items: &[(&str, Cmd, bool)],
        busy: bool,
    ) -> Result<()> {
        let numeric = matches!(items[0].1, Cmd::AudioCacheCap(_));
        let i = items.iter().position(|v| v.2).unwrap_or(0);
        let pos = m.shell.index.position(items[0].1, i as f32, r, 0.18);
        let step = (r.right - r.left - INSET * 2.) / items.len() as f32;
        let tile = segment_tile(r, step, pos);
        let y = r.top;
        let x = r.left + INSET;
        let c = ink(m);
        self.p.fill(
            r,
            TRACK_RADIUS,
            if m.light { 0xe0e1e6 } else { 0x28292f },
            1.,
        );
        for j in 1..items.len() {
            let at = x + step * j as f32;
            if numeric {
                for top in [y, y + 30.] {
                    self.p.fill(rect(at, top, 0.8, 2.), 0., c, 0.28);
                }
            }
            self.p.fill(rect(at, y + 10., 0.6, 12.), 0., c, 0.12);
        }
        self.p.fill(
            rect(
                tile.left - 0.5,
                tile.top + 1.,
                step + 1.,
                tile.bottom - tile.top + 1.,
            ),
            TILE_RADIUS + 0.5,
            0,
            0.12,
        );
        self.p.fill(
            tile,
            TILE_RADIUS,
            if m.light { 0xfcfcfe } else { 0x4a4b54 },
            1.,
        );
        self.p.fill(
            rect(tile.left + 6., tile.top, step - 12., 0.8),
            0.,
            0xffffff,
            0.34,
        );
        for (j, &(text, cmd, selected)) in items.iter().enumerate() {
            let face = segment_tile(r, step, j as f32);
            let hit = Rect {
                top: r.top,
                bottom: r.bottom,
                ..face
            };
            if !busy {
                let a = Action::Do(cmd);
                m.register(hit, a);
                let (_, h, d) = m.effect(Kind::Button, a, hit);
                self.p.fill(face, TILE_RADIUS, c, h * 0.04 + d * 0.04);
            }
            let mut label = hit;
            if numeric && selected {
                let cx = hit.left + (step - self.p.measure_width(text, 13., Center)) * 0.5 - 4.;
                self.p
                    .fill(rect(cx - 2.1, y + 14., 4.2, 4.2), 2.1, red(m), 1.);
                label.left += 8.;
            }
            self.p.text(
                text,
                label,
                13.,
                Center,
                if selected { c } else { muted(m) },
                if busy { 0.52 } else { 1. },
            )?;
        }
        Ok(())
    }
}

pub(crate) fn keyboard(
    m: &mut Model,
    key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY,
    shift: bool,
) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    if m.stage.open || !matches!(m.page, Page::Settings | Page::Sources) {
        return false;
    }
    if key == VK_ESCAPE && m.shell.index.drag.is_some() {
        m.up(0., 0., true);
        return true;
    }
    let confirm = matches!(
        m.shell.panel,
        Some(Panel::ClearCache | Panel::Logout(_) | Panel::RemovePlugin(_))
    );
    if m.shell.panel.is_some() && !confirm {
        return false;
    }
    if !matches!(
        key,
        VK_TAB | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_RETURN | VK_SPACE
    ) {
        return false;
    }
    let h = m.shell.index.viewport;
    let mut entries = Vec::new();
    let controls = if confirm {
        &m.hotspots
    } else {
        &m.shell.index.controls
    };
    for &(r, a) in controls {
        if r.left < 240.
            || !matches!(a, Action::Do(_) | Action::Library)
            || matches!(
                a,
                Action::Do(Cmd::Block | Cmd::SourceHandle(_) | Cmd::Scrollbar(_))
            )
        {
            continue;
        }
        if !confirm && (r.bottom < 0. || r.top > h) {
            continue;
        }
        if !entries.iter().any(|&(_, v)| v == a) {
            entries.push((r, a));
        }
    }
    if entries.is_empty() {
        return confirm;
    }
    let prev = entries.iter().position(|&(_, a)| Some(a) == m.shell.focus);
    if matches!(key, VK_RETURN | VK_SPACE) {
        if let Some(i) = prev {
            m.click(entries[i].1);
            return true;
        }
        if confirm {
            m.hide_panel();
            return true;
        }
        return false;
    }
    let reverse = matches!(key, VK_UP | VK_LEFT) || (key == VK_TAB && shift);
    let n = entries.len();
    let mut next = prev.map_or(if reverse { n - 1 } else { 0 }, |i| {
        if reverse {
            (i + n - 1) % n
        } else {
            (i + 1) % n
        }
    });
    if let Some(Action::Do(cmd)) = m.shell.focus.filter(|_| key != VK_TAB) {
        use crate::shell::DesktopLyricsPreset as Preset;
        if let Cmd::DesktopColorPreset(p) | Cmd::DesktopOrb(p, _) = cmd {
            let step = if matches!(key, VK_UP | VK_DOWN) {
                m.shell.index.columns
            } else {
                1
            };
            let i = Preset::ALL.iter().position(|v| *v == p).unwrap();
            let j = if reverse {
                i.saturating_sub(step)
            } else {
                (i + step).min(6)
            };
            let target = match cmd {
                Cmd::DesktopOrb(_, side) if j < 6 => Cmd::DesktopOrb(Preset::ALL[j], side),
                _ if j < 6 => Cmd::DesktopOrb(Preset::ALL[j], false),
                _ => Cmd::DesktopColorPreset(Preset::ALL[j]),
            };
            if let Some(i) = entries.iter().position(|e| e.1 == Action::Do(target)) {
                next = i;
            }
        }
    }
    let (r, a) = entries[next];
    m.shell.focus = Some(a);
    if !confirm {
        let delta = if r.top < 44. {
            r.top - 44.
        } else {
            (r.bottom - h + 105.).max(0.)
        };
        if delta != 0. {
            m.target = (m.scroll + delta).clamp(0., (m.shell.content_h + 98. - h).max(0.));
            m.scroll = m.target;
        }
    }
    true
}

#[test]
fn all_segment_counts_share_concentric_hover_and_selection_bounds() {
    assert_eq!(TILE_RADIUS, 7.5);
    for count in 2..=4 {
        for width in [164., 206., 315., 328., 336.] {
            let track = rect(310.5, 44.25, width, 32.);
            let step = (width - INSET * 2.) / count as f32;
            for j in 0..count {
                let face = segment_tile(track, step, j as f32);
                assert_eq!(face.top - track.top, 2.5);
                assert_eq!(track.bottom - face.bottom, 2.5);
                if j == 0 {
                    assert_eq!(face.left + TILE_RADIUS, track.left + TRACK_RADIUS);
                }
                if j == count - 1 {
                    assert!(
                        (face.right - TILE_RADIUS - (track.right - TRACK_RADIUS)).abs() < 0.001
                    );
                }
            }
        }
    }
}

#[test]
fn group_title_starts_at_left_edge_without_number_prefix_offset() {
    assert_eq!(GROUP_TITLE_X, X + 6.);
    let src = include_str!("index.rs")
        .split("#[test]")
        .next()
        .unwrap();
    assert!(!src.contains("{n:02}"));
}

#[test]
fn trailing_trigger_wraps_content_symmetrically_and_clamps_to_max_width() {
    let r = trailing_trigger_rect(900., 100., 34., 70., 12., 11., 5., 320.);
    assert_eq!(r.right, 900.);
    assert_eq!(r.right - r.left, 11. + 70. + 5. + 12. + 11.);
    assert_eq!((r.top, r.bottom), (100., 134.));
    // 短文本不再撑出 206 DIP 过宽灰底
    assert!(r.right - r.left < 120.);
    let clamped = trailing_trigger_rect(900., 100., 34., 420., 12., 11., 5., 200.);
    assert_eq!(clamped.right, 900.);
    assert_eq!(clamped.right - clamped.left, 200.);
}
