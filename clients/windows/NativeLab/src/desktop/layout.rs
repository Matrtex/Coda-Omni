// 桌面歌词几何热区、多屏工作区钳制与时间轴进度同步辅助。

use crate::model::Model;
use unicode_segmentation::UnicodeSegmentation;
use windows::Win32::{
    Foundation::{POINT, RECT, SIZE},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::{
        HiDpi::{GetDpiForMonitor, GetDpiForSystem, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN},
    },
};

pub(super) const CENTERS: [f32; 5] = [-58.5, -31.5, -4.5, 32.5, 58.5];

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

pub(super) fn current(m: &Model) -> (&str, &str, f32) {
    let i = m.active();
    let Some((begin, text)) = m.lines().get(i) else {
        return ("暂无同步歌词", "", 0.);
    };
    // 选行、逐字填色和逐行估算全部与主播放页使用相同时间轴。
    let seconds = m.time() as f64 + m.shell.prefs.offset as f64 * 0.5;
    let p = m.media.word_progress(i, seconds).unwrap_or_else(|| {
        let end = m
            .media
            .lyric_end
            .get(i)
            .copied()
            .filter(|&e| e.is_finite() && e > *begin)
            .unwrap_or_else(|| {
                m.lines()
                    .get(i + 1)
                    .map(|s| s.0)
                    .filter(|&e| e.is_finite() && e > *begin)
                    .unwrap_or_else(|| (*begin + 4.2).max(m.duration() as f64))
            });
        let count = text.graphemes(true).count().max(1);
        crate::motion::sung_cursor(count, (seconds - *begin) as f32, (end - *begin) as f32)
            / count as f32
    });
    let translated = if m.shell.prefs.show_lyrics {
        m.media
            .translations
            .get(i)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                m.media
                    .romanizations
                    .get(i)
                    .map(|s| s.trim())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("")
    } else {
        ""
    };
    (text, translated, p)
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
    if line_changed || !playing {
        target
    } else {
        follow(current, target, dt)
    }
}
