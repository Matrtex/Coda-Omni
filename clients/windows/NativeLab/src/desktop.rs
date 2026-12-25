// 独立透明桌面歌词窗，跟随当前时间轴和主题，支持多屏拖动、迷你工具栏与锁定穿透。

mod render;

use crate::model::{Action, Model};
use render::{Canvas, Frame};
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use unicode_segmentation::UnicodeSegmentation;
use windows::{
    core::{w, Error, Result},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

const CENTERS: [f32; 5] = [-58.5, -31.5, -4.5, 32.5, 58.5];

#[derive(Clone, Copy, Default)]
struct Gesture {
    down: u8,
    offset: POINT,
    command: u8,
    tracking: bool,
}

thread_local! {
    static INPUT:Cell<Gesture>=Cell::new(Gesture::default());
}

fn button(hwnd: HWND, at: POINT, r: RECT) -> u8 {
    let scale = 96. / unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    let x = (at.x - r.left) as f32 * scale - (r.right - r.left) as f32 * scale * 0.5;
    let y = (at.y - r.top) as f32 * scale;
    if (7.0..37.).contains(&y) {
        if let Some(i) = CENTERS.iter().position(|dx| (x - dx).abs() < 12.5) {
            return i as u8 + 1;
        }
    }
    6
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mut state = INPUT.get();
    match msg {
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => {
            let mut pt = POINT::default();
            let mut bounds = RECT::default();
            if GetCursorPos(&mut pt).is_err() || GetWindowRect(hwnd, &mut bounds).is_err() {
                return LRESULT(0);
            }
            if msg == WM_LBUTTONDOWN {
                state.down = button(hwnd, pt, bounds);
                state.offset = POINT {
                    x: pt.x - bounds.left,
                    y: pt.y - bounds.top,
                };
                SetCapture(hwnd);
            } else if msg == WM_LBUTTONUP {
                if state.down == 6 || state.down == button(hwnd, pt, bounds) {
                    state.command = state.down;
                }
                state.down = 0;
                let _ = ReleaseCapture();
            } else {
                if !state.tracking {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut track).is_ok() {
                        state.tracking = true;
                    }
                }
                if state.down == 6 && GetCapture() == hwnd {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        pt.x - state.offset.x,
                        pt.y - state.offset.y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                }
            }
        }
        WM_MOUSELEAVE => state.tracking = false,
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            state.down = 0;
            state.tracking = false;
        }
        WM_CLOSE => state.command = 5,
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    INPUT.set(state);
    LRESULT(0)
}

#[derive(Default)]
pub struct Desktop {
    window: Option<Overlay>,
    locked: bool,
}

impl Desktop {
    pub fn locked(&self) -> bool {
        self.locked
    }

    pub fn set_locked(&mut self, locked: bool) {
        self.locked = locked;
        if let Some(win) = self.window.as_mut() {
            win.lock(self.locked);
        }
    }

    pub fn toggle_lock(&mut self) -> bool {
        self.set_locked(!self.locked);
        self.locked
    }

    pub fn sync(&mut self, m: &mut Model) -> bool {
        if !m.shell.prefs.desktop {
            self.window = None;
            self.locked = false;
            return false;
        }
        match self.update(m) {
            Ok(redraw) => redraw,
            Err(_) => {
                self.window = None;
                m.shell.prefs.desktop = false;
                m.shell.notice("桌面歌词窗口暂不可用");
                true
            }
        }
    }

    fn update(&mut self, m: &mut Model) -> Result<bool> {
        if self.window.is_none() {
            let mut w = Overlay::open(m.shell.folder.as_ref().map(|p| p.join("desktop.json")))?;
            w.lock(self.locked);
            self.window = Some(w);
        }
        let mut state = INPUT.get();
        let cmd = std::mem::take(&mut state.command);
        INPUT.set(state);
        match cmd {
            1 => m.click(Action::Step(-1)),
            2 => m.click(Action::Toggle),
            3 => m.click(Action::Step(1)),
            4 => {
                self.set_locked(true);
                m.shell.notice("桌面歌词已锁定穿透，可在右下角托盘菜单解锁");
            }
            5 => {
                m.shell.prefs.desktop = false;
                self.window = None;
                self.locked = false;
                m.save();
                return Ok(true);
            }
            _ => {}
        }
        if let Some(w) = self.window.as_mut() {
            w.update(m, self.locked, state.down, cmd == 6)?;
        }
        Ok(cmd != 0)
    }
}

fn area(pt: POINT) -> RECT {
    unsafe {
        let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }
        }
    }
}

fn clamp(anchor: POINT, size: SIZE, work: RECT, dpi: u32) -> POINT {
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

fn anchor_from_rect(r: RECT) -> POINT {
    POINT {
        x: r.left + (r.right - r.left) / 2,
        y: r.top,
    }
}

fn resolve_anchor(saved: Option<(i32, i32)>, work: RECT, dpi: u32) -> POINT {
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

fn current(m: &Model) -> (&str, &str, f32) {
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
            .filter(|s| !s.is_empty())
            .or_else(|| m.media.romanizations.get(i))
            .map_or("", String::as_str)
    } else {
        ""
    };
    (text, translated, p)
}

fn follow(p: f32, target: f32, dt: f32) -> f32 {
    let delta = target - p;
    if !(-0.10..=0.35).contains(&delta) || delta.abs() < 0.0003 {
        target
    } else {
        (p + delta * (1. - (-24. * dt.clamp(0.001, 0.05)).exp())).clamp(0., 1.)
    }
}

fn next_progress(current: f32, target: f32, dt: f32, line_changed: bool, playing: bool) -> f32 {
    let target = target.clamp(0., 1.);
    if line_changed || !playing {
        target
    } else {
        follow(current, target, dt)
    }
}

struct Overlay {
    hwnd: HWND,
    canvas: Option<Canvas>,
    file: Option<PathBuf>,
    anchor: POINT,
    hover: bool,
    opacity: f32,
    from: f32,
    hover_since: Instant,
    frame: Frame,
    clock: Instant,
    timer: bool,
    redraw: bool,
}

impl Overlay {
    fn open(file: Option<PathBuf>) -> Result<Self> {
        let saved = file
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|v| serde_json::from_slice::<(i32, i32)>(&v).ok());
        let monitor = area(POINT::default());
        let safe = saved.map_or(
            POINT {
                x: (monitor.left + monitor.right) / 2,
                y: monitor.bottom - 132,
            },
            |(x, y)| POINT { x, y },
        );
        let work = area(safe);
        let anchor = resolve_anchor(saved, work, 96);
        let hwnd = unsafe {
            let instance: HINSTANCE = GetModuleHandleW(None)?.into();
            let class = if crate::product::LAB {
                w!("CodaNativeLab.DesktopLyrics")
            } else {
                w!("CodaOmni.DesktopLyrics")
            };
            let wc = WNDCLASSW {
                hInstance: instance,
                lpszClassName: class,
                hIcon: crate::platform::app_icon()?,
                lpfnWndProc: Some(procedure),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                return Err(Error::from_thread());
            }
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                class,
                w!("Coda-Omni 桌面歌词"),
                WS_POPUP,
                anchor.x,
                anchor.y,
                232,
                98,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        INPUT.set(Gesture::default());
        let anchor = resolve_anchor(saved, work, unsafe { GetDpiForWindow(hwnd) }.max(96));
        Ok(Self {
            hwnd,
            canvas: None,
            file,
            anchor,
            hover: false,
            opacity: 0.,
            from: 0.,
            hover_since: Instant::now(),
            frame: Frame {
                progress: 0.,
                hover: 0.,
                playing: false,
                light: false,
                pressed: 0,
            },
            clock: Instant::now(),
            timer: false,
            redraw: true,
        })
    }

    fn lock(&mut self, locked: bool) {
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let bit = WS_EX_TRANSPARENT.0 as isize;
            let next = if locked { ex | bit } else { ex & !bit };
            if next != ex {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
                let _ = SetWindowPos(
                    self.hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            if locked && GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
        if locked {
            INPUT.set(Gesture::default());
        }
        self.hover = false;
        self.opacity = 0.;
        self.from = 0.;
        self.hover_since = Instant::now();
        self.redraw = true;
    }

    fn save_anchor(&mut self, r: RECT) {
        let next = anchor_from_rect(r);
        if next == self.anchor {
            return;
        }
        self.anchor = next;
        if let Some(file) = &self.file {
            let temp = file.with_extension("tmp");
            if let Ok(bytes) = serde_json::to_vec(&(self.anchor.x, self.anchor.y)) {
                if fs::write(&temp, bytes).is_ok() {
                    let _ = fs::rename(&temp, file);
                }
            }
        }
    }

    fn pointer(&mut self, locked: bool, down: u8, active: bool) -> Result<()> {
        let (hover, to) = if locked {
            self.hover = false;
            self.opacity = 0.;
            self.from = 0.;
            (false, 0.)
        } else {
            let mut at = POINT::default();
            let hover = unsafe {
                GetCursorPos(&mut at)?;
                down != 0 || WindowFromPoint(at) == self.hwnd
            };
            if self.hover != hover {
                self.hover = hover;
                self.from = self.opacity;
                self.hover_since = Instant::now();
            }
            let duration = if hover { 0.16 } else { 0.21 };
            let p = (self.hover_since.elapsed().as_secs_f32() / duration).min(1.);
            let to = if hover { 1. } else { 0. };
            self.opacity = to + (self.from - to) * (1. - p).powi(3);
            (hover, to)
        };
        let _ = hover;
        let moving = self.opacity != to || active;
        if moving != self.timer {
            unsafe {
                if moving {
                    SetTimer(Some(self.hwnd), 1, 16, None);
                } else {
                    let _ = KillTimer(Some(self.hwnd), 1);
                }
            }
            self.timer = moving;
        }
        Ok(())
    }

    fn update(&mut self, m: &Model, locked: bool, down: u8, moved: bool) -> Result<()> {
        let mut bounds = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut bounds)?;
        }
        if moved {
            self.save_anchor(bounds);
        }
        self.pointer(locked, down, m.playing() && !m.lines().is_empty())?;
        if down == 6 {
            return Ok(());
        }
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96);
        let work = area(self.anchor);
        let limit = ((work.right - work.left) as f32 * 96. / dpi as f32 - 64.).clamp(232., 820.);
        let reset = self
            .canvas
            .as_ref()
            .is_none_or(|c| c.dpi != dpi || c.limit != limit);
        if reset {
            self.canvas = Some(Canvas::new(dpi, limit)?);
        }
        let canvas = self.canvas.as_mut().ok_or_else(Error::empty)?;
        let (line, translation, target) = current(m);
        let changed = canvas.measure(line, translation)?;
        let progress = next_progress(
            self.frame.progress,
            target,
            self.clock.elapsed().as_secs_f32(),
            changed,
            m.playing(),
        );
        let pos = clamp(self.anchor, canvas.size, work, dpi);
        let state_changed = self.frame.light != m.light
            || self.frame.playing != m.playing()
            || self.frame.pressed != down;
        if !reset
            && !moved
            && !changed
            && !self.redraw
            && !state_changed
            && self.frame.progress == progress
            && self.frame.hover == self.opacity
            && pos.x == bounds.left
            && pos.y == bounds.top
        {
            return Ok(());
        }
        if !changed
            && !reset
            && !moved
            && !self.redraw
            && !state_changed
            && self.clock.elapsed() < Duration::from_millis(12)
        {
            return Ok(());
        }
        self.clock = Instant::now();
        self.redraw = false;
        self.frame = Frame {
            progress,
            hover: self.opacity,
            playing: m.playing(),
            light: m.light,
            pressed: down,
        };
        canvas.present(self.hwnd, pos, &self.frame)?;
        if reset {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
        }
        Ok(())
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            if self.timer {
                let _ = KillTimer(Some(self.hwnd), 1);
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests;
