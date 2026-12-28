// 桌面歌词几何热区、多屏工作区钳制与时间轴进度同步辅助。

use crate::model::{LyricsState, Model};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{POINT, RECT, SIZE},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN},
    },
};

pub(super) const CENTERS: [f32; 5] = [-58.5, -31.5, -4.5, 32.5, 58.5];
pub(super) const UNLOCK_CMD: u8 = 7;
pub(super) const TOGGLE_STYLE_CMD: u8 = 8;
pub(super) const LOCKED_DWELL_MS: u64 = 400;
pub(super) const SINGLE_HEIGHT: f32 = 98.;
pub(super) const DOUBLE_HEIGHT: f32 = 124.;

pub(super) fn width_limit(work: RECT, dpi: u32) -> f32 {
    let width = (work.right - work.left) as f32 * 96. / dpi as f32;
    // 窄屏先收掉左右留白，仍给工具栏和工作区边缘留出余量。
    (width - 64.).clamp(232., 820.).min((width - 16.).max(160.))
}

pub(super) fn button_at(dx_from_center: f32, y_dip: f32) -> u8 {
    if (7.0..37.).contains(&y_dip) {
        if let Some(i) = CENTERS
            .iter()
            .position(|dx| (dx_from_center - dx).abs() < 12.5)
        {
            return i as u8 + 1;
        }
    }
    6
}

/// 锁定态顶部居中小型解锁按钮热区（28×28 DIP 圆形区域，仅命中该按钮时临时解除鼠标穿透）。
pub(super) fn unlock_button_at(dx_from_center: f32, y_dip: f32) -> bool {
    dx_from_center.abs() <= 15.0 && (7.0..=37.0).contains(&y_dip)
}

pub(super) fn pt_in_rect(pt: POINT, r: RECT) -> bool {
    pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
}

/// 锁定穿透态悬停驻留状态机：指针离开时零重绘，移入歌词区驻留约 0.4s 后平滑浮现独立小解锁图标。
#[derive(Default, Debug)]
pub(super) struct LockedDwell {
    inside_since: Option<Instant>,
    fade_since: Option<Instant>,
    fade_from: f32,
    pub(super) shown: bool,
    pub(super) alpha: f32,
}

impl LockedDwell {
    pub(super) fn reset(&mut self) {
        self.inside_since = None;
        self.fade_since = None;
        self.fade_from = 0.;
        self.shown = false;
        self.alpha = 0.;
    }

    /// 推进驻留计时与显隐缓动，返回是否处于活跃过渡/等待态（用于动态调节定时器，指针离开且归零时彻底静止）。
    pub(super) fn step(&mut self, inside_window: bool, now: Instant) -> bool {
        if inside_window {
            let start = *self.inside_since.get_or_insert(now);
            let dwelled = now.saturating_duration_since(start) >= Duration::from_millis(LOCKED_DWELL_MS);
            if dwelled && !self.shown {
                self.shown = true;
                self.fade_from = self.alpha;
                self.fade_since = Some(now);
            }
        } else {
            self.inside_since = None;
            if self.shown {
                self.shown = false;
                self.fade_from = self.alpha;
                self.fade_since = Some(now);
            }
        }
        let target = if self.shown { 1. } else { 0. };
        if let Some(since) = self.fade_since {
            let dur = if self.shown { 0.16 } else { 0.14 };
            let p = (now.saturating_duration_since(since).as_secs_f32() / dur).min(1.);
            self.alpha = target + (self.fade_from - target) * (1. - p).powi(3);
            if p >= 1. {
                self.alpha = target;
                self.fade_since = None;
            }
        } else {
            self.alpha = target;
        }
        self.fade_since.is_some() || (inside_window && !self.shown)
    }

    pub(super) fn dwelling_or_visible(&self) -> bool {
        self.inside_since.is_some() || self.shown || self.alpha > 0.001
    }
}

pub(super) fn locked_timer_interval_ms(
    dwell_animating: bool,
    dwell_active: bool,
    active_lyrics: bool,
    progress: f32,
    target: f32,
) -> u32 {
    if dwell_animating {
        if dwell_active { 16 } else { 50 }
    } else if dwell_active {
        50
    } else if active_lyrics {
        if (progress - target).abs() > 0.0005 || (progress > 0.001 && progress < 0.999) {
            33
        } else {
            120
        }
    } else {
        // 锁定且静止无悬停时仅保留 250ms 极轻量指针坐标探测，指针不在窗内时严格零绘制（0% GPU）。
        250
    }
}

pub(super) fn local_dip(at: POINT, r: RECT) -> (f32, f32) {
    let (_, dpi) = monitor_work_and_dpi(anchor_from_rect(r));
    let scale = 96. / dpi.max(96) as f32;
    let x = (at.x - r.left) as f32 * scale - (r.right - r.left) as f32 * scale * 0.5;
    let y = (at.y - r.top) as f32 * scale;
    (x, y)
}

pub(super) fn button(at: POINT, r: RECT, locked: bool) -> u8 {
    let (x, y) = local_dip(at, r);
    if locked {
        if unlock_button_at(x, y) { UNLOCK_CMD } else { 0 }
    } else {
        button_at(x, y)
    }
}

pub(super) fn hover_button(at: POINT, r: RECT, locked: bool) -> u8 {
    let b = button(at, r, locked);
    if locked || b <= 5 { b } else { 0 }
}

pub(super) fn hover_from_cursor(
    cursor: windows::core::Result<POINT>,
    down: u8,
    over_window: impl FnOnce(POINT) -> bool,
) -> bool {
    match cursor {
        Ok(pt) => down != 0 || over_window(pt),
        Err(_) => false,
    }
}

pub(super) fn quantize_progress(progress: f32, pixel_width: f32) -> u32 {
    // 起止帧使用不同画笔，不能和相邻的亚像素进度合并，否则末字可能停留在蓝色。
    let steps = pixel_width.clamp(64., 1024.).round();
    if progress <= 0. {
        0
    } else if progress >= 1. {
        steps as u32
    } else {
        (progress * steps).round().clamp(1., steps - 1.) as u32
    }
}

pub(super) fn quantize_hover(opacity: f32) -> u8 {
    (opacity.clamp(0., 1.) * 128.).round() as u8
}

pub(super) fn timer_interval_ms(
    hover_moving: bool,
    active_lyrics: bool,
    progress: f32,
    target: f32,
) -> u32 {
    if hover_moving {
        16
    } else if active_lyrics {
        // 仅当前句逐字推进中按 ~30fps 刷新；句首/句末静止间歇降到 120ms 等待下一句，避免空帧重绘。
        if (progress - target).abs() > 0.0005 || (progress > 0.001 && progress < 0.999) {
            33
        } else {
            120
        }
    } else {
        0
    }
}

pub(super) fn monitor_work_and_dpi(pt: POINT) -> (RECT, u32) {
    unsafe {
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work = if GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }
        };
        let (mut dx, mut dy) = (0u32, 0u32);
        let dpi =
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx >= 96 {
                dx
            } else {
                GetDpiForSystem().max(96)
            };
        (work, dpi)
    }
}

pub(super) fn clamp(anchor: POINT, size: SIZE, work: RECT, dpi: u32) -> POINT {
    let gap = (dpi.max(96) as i32 * 8) / 96;
    let x = work.left + gap;
    let y = work.top + gap;
    POINT {
        x: anchor
            .x
            .saturating_sub(size.cx / 2)
            .clamp(x, (work.right - size.cx - gap).max(x)),
        y: anchor.y.clamp(y, (work.bottom - size.cy - gap).max(y)),
    }
}

pub(super) fn clamp_anchor_to_work(anchor: POINT, size: SIZE, work: RECT, dpi: u32) -> POINT {
    let gap = (dpi.max(96) as i32 * 8) / 96;
    let min_x = work.left + gap;
    let max_x = (work.right - gap).max(min_x);
    let min_y = work.top + gap;
    let max_y = (work.bottom - size.cy - gap).max(min_y);
    POINT {
        x: anchor.x.clamp(min_x, max_x),
        y: anchor.y.clamp(min_y, max_y),
    }
}

pub(super) fn anchor_from_rect(r: RECT) -> POINT {
    POINT {
        x: r.left + (r.right - r.left) / 2,
        y: r.top,
    }
}

pub(super) fn resolve_anchor(saved: Option<(i32, i32)>, work: RECT, dpi: u32) -> POINT {
    let default_y = work.bottom - 132 * dpi.max(96) as i32 / 96;
    let safe = saved.map_or(
        POINT {
            x: work.left + (work.right - work.left) / 2,
            y: default_y,
        },
        |(x, y)| POINT { x, y },
    );
    POINT {
        x: safe.x.clamp(work.left, work.right),
        y: safe.y.clamp(work.top, work.bottom),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DesktopLine<'a> {
    pub(super) text: &'a str,
    pub(super) translation: &'a str,
    pub(super) progress: f32,
    pub(super) span: Option<crate::media::VerbatimSpan>,
}

fn distinct_translation<'a>(main: &str, aux: &'a str) -> &'a str {
    let aux = aux.trim();
    let normalized = |c: char| (!c.is_whitespace()).then(|| c.to_ascii_lowercase());
    if aux.is_empty()
        || main.chars().filter_map(normalized).eq(aux.chars().filter_map(normalized))
    {
        ""
    } else {
        aux
    }
}

#[derive(Default)]
pub(super) struct Placement {
    revision: Option<u64>,
    bilingual: bool,
}

impl Placement {
    // 间歇缺译时窗口收成单行，只有工作区底边的定位仍按双行计算，避免原文上下跳。
    pub(super) fn size(&mut self, m: &Model, mut size: SIZE, dpi: u32) -> SIZE {
        if !m.shell.prefs.show_lyrics || m.demo() {
            return size;
        }
        if self.revision != Some(m.media.lyrics_revision) {
            self.revision = Some(m.media.lyrics_revision);
            self.bilingual = m.lines().iter().zip(&m.media.translations)
                .any(|((_, text), aux)| !distinct_translation(text, aux).is_empty());
        }
        if self.bilingual {
            size.cy = (DOUBLE_HEIGHT * dpi as f32 / 96.).ceil() as i32;
        }
        size
    }
}

pub(super) fn current_line(m: &Model) -> DesktopLine<'_> {
    let i = m.active();
    let Some((begin, text)) = m.lines().get(i) else {
        let placeholder = match m.lyrics_state() {
            LyricsState::Loading(_) => "正在加载歌词…",
            LyricsState::Ready | LyricsState::Empty(_) => "暂无同步歌词",
        };
        return DesktopLine {
            text: placeholder,
            translation: "",
            progress: 0.,
            span: None,
        };
    };
    // 选行与逐字时间轴与主舞台完全共享 smooth_time()，纯行级 LRC 整行点亮不做虚假匀速扫光。
    let seconds = m.smooth_time() + m.shell.prefs.offset as f64 * 0.5;
    let span = (!m.demo())
        .then(|| m.media.verbatim_span(i, seconds))
        .flatten();
    let progress = if span.is_some() {
        m.media.word_progress(i, seconds).unwrap_or(1.)
    } else if seconds >= *begin {
        1.
    } else {
        0.
    };
    let translated = if m.shell.prefs.show_lyrics && !m.demo() {
        m.media
            .translations
            .get(i)
            .map(|s| distinct_translation(text, s))
            .unwrap_or("")
    } else {
        ""
    };
    DesktopLine {
        text,
        translation: translated,
        progress,
        span,
    }
}

#[cfg(test)]
pub(super) fn current(m: &Model) -> (&str, &str, f32) {
    let line = current_line(m);
    (line.text, line.translation, line.progress)
}

pub(super) fn follow(p: f32, target: f32, dt: f32) -> f32 {
    let delta = target - p;
    if !(-0.10..=0.35).contains(&delta) || delta.abs() < 0.0003 {
        target
    } else {
        (p + delta * (1. - (-24. * dt.clamp(0.001, 0.05)).exp())).clamp(0., 1.)
    }
}

pub(super) fn next_progress(
    current: f32,
    target: f32,
    dt: f32,
    line_changed: bool,
    playing: bool,
) -> f32 {
    let target = target.clamp(0., 1.);
    if line_changed || !playing || target == 0. || target == 1. {
        target
    } else {
        follow(current, target, dt)
    }
}
