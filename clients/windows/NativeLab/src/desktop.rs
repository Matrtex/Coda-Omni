// 独立透明桌面歌词窗，跟随当前时间轴和主题，支持多屏拖动、迷你工具栏与锁定穿透。

mod layout;
mod render;

use crate::model::{Action, Model};
use layout::{
    anchor_from_rect, button_at, clamp, clamp_anchor_to_work, current, monitor_work_and_dpi,
    next_progress, resolve_anchor,
};
#[cfg(test)]
use layout::{follow, CENTERS};
use render::{Canvas, Frame};
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    core::{w, Error, Result, HSTRING},
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*,
        },
    },
};

#[derive(Clone, Copy, Default)]
struct Gesture {
    down: u8,
    hover_btn: u8,
    offset: POINT,
    command: u8,
    tracking: bool,
    display_changed: bool,
}

thread_local! {
    static INPUT:Cell<Gesture>=Cell::new(Gesture::default());
}

fn button(at: POINT, r: RECT) -> u8 {
    let (_, dpi) = monitor_work_and_dpi(anchor_from_rect(r));
    let scale = 96. / dpi.max(96) as f32;
    let x = (at.x - r.left) as f32 * scale - (r.right - r.left) as f32 * scale * 0.5;
    let y = (at.y - r.top) as f32 * scale;
    button_at(x, y)
}

fn hover_button(at: POINT, r: RECT) -> u8 {
    let b = button(at, r);
    if b <= 5 {
        b
    } else {
        0
    }
}

fn hover_from_cursor(cursor: Result<POINT>, down: u8, over_window: impl FnOnce(POINT) -> bool) -> bool {
    match cursor {
        Ok(pt) => down != 0 || over_window(pt),
        Err(_) => false,
    }
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mut state = INPUT.get();
    match msg {
        WM_SETCURSOR if (lp.0 as u16 as u32) == HTCLIENT => {
            let id = if state.down == 6 {
                IDC_SIZEALL
            } else if state.hover_btn != 0 {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            if let Ok(cursor) = LoadCursorW(None, id) {
                SetCursor(Some(cursor));
            }
            return LRESULT(1);
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE => {
            let mut pt = POINT::default();
            let mut bounds = RECT::default();
            if GetCursorPos(&mut pt).is_err() || GetWindowRect(hwnd, &mut bounds).is_err() {
                return LRESULT(0);
            }
            if msg == WM_LBUTTONDOWN {
                state.down = button(pt, bounds);
                state.hover_btn = if state.down <= 5 { state.down } else { 0 };
                state.offset = POINT {
                    x: pt.x - bounds.left,
                    y: pt.y - bounds.top,
                };
                SetCapture(hwnd);
            } else if msg == WM_LBUTTONUP {
                if state.down == 6 || state.down == button(pt, bounds) {
                    state.command = state.down;
                }
                state.down = 0;
                state.hover_btn = hover_button(pt, bounds);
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
                    state.hover_btn = 0;
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        pt.x - state.offset.x,
                        pt.y - state.offset.y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                    );
                } else {
                    state.hover_btn = hover_button(pt, bounds);
                }
            }
        }
        WM_MOUSELEAVE => {
            state.tracking = false;
            state.hover_btn = 0;
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            if state.down == 6 {
                state.command = 6;
            }
            state.down = 0;
            state.hover_btn = 0;
            state.tracking = false;
        }
        WM_DPICHANGED | WM_DISPLAYCHANGE => state.display_changed = true,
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
        let display_changed = std::mem::take(&mut state.display_changed);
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
            w.update(
                m,
                self.locked,
                state.down,
                state.hover_btn,
                cmd == 6,
                display_changed,
            )?;
        }
        Ok(cmd != 0)
    }
}

fn quantize_progress(progress: f32, pixel_width: f32) -> u32 {
    (progress.clamp(0., 1.) * pixel_width.clamp(64., 1024.)).round() as u32
}

fn quantize_hover(opacity: f32) -> u8 {
    (opacity.clamp(0., 1.) * 128.).round() as u8
}

fn timer_interval_ms(hover_moving: bool, active_lyrics: bool, progress: f32, target: f32) -> u32 {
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
    last_progress_q: u32,
    last_hover_q: u8,
    clock: Instant,
    timer_ms: u32,
    redraw: bool,
}

impl Overlay {
    fn open(file: Option<PathBuf>) -> Result<Self> {
        let saved = file
            .as_ref()
            .and_then(|p| fs::read(p).ok())
            .and_then(|v| serde_json::from_slice::<(i32, i32)>(&v).ok());
        let (primary_work, primary_dpi) = monitor_work_and_dpi(POINT::default());
        let safe = saved.map_or(
            POINT {
                x: (primary_work.left + primary_work.right) / 2,
                y: primary_work.bottom - 132 * primary_dpi as i32 / 96,
            },
            |(x, y)| POINT { x, y },
        );
        let (work, dpi) = monitor_work_and_dpi(safe);
        let anchor = resolve_anchor(saved, work, dpi);
        let init_size = SIZE {
            cx: (232 * dpi as i32) / 96,
            cy: (98 * dpi as i32) / 96,
        };
        let init_pos = clamp(anchor, init_size, work, dpi);
        let title = HSTRING::from(format!("{} 桌面歌词", env!("APP_PRODUCT")));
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
                &title,
                WS_POPUP,
                init_pos.x,
                init_pos.y,
                init_size.cx,
                init_size.cy,
                None,
                None,
                Some(instance),
                None,
            )?
        };
        INPUT.set(Gesture::default());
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
                hovered: 0,
            },
            last_progress_q: u32::MAX,
            last_hover_q: u8::MAX,
            clock: Instant::now(),
            timer_ms: 0,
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
            }
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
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
        let raw = anchor_from_rect(r);
        let (work, dpi) = monitor_work_and_dpi(raw);
        let size = SIZE {
            cx: (r.right - r.left).max(1),
            cy: (r.bottom - r.top).max(1),
        };
        let next = clamp_anchor_to_work(raw, size, work, dpi);
        if next == self.anchor {
            return;
        }
        self.anchor = next;
        if let Some(file) = &self.file {
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let temp = file.with_extension("tmp");
            if let Ok(bytes) = serde_json::to_vec(&(self.anchor.x, self.anchor.y)) {
                if fs::write(&temp, bytes).is_ok() {
                    let _ = fs::rename(&temp, file);
                }
            }
        }
    }

    fn set_timer(&mut self, interval_ms: u32) {
        if self.timer_ms == interval_ms {
            return;
        }
        unsafe {
            if interval_ms > 0 {
                SetTimer(Some(self.hwnd), 1, interval_ms, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), 1);
            }
        }
        self.timer_ms = interval_ms;
    }

    fn pointer(&mut self, locked: bool, down: u8) -> bool {
        let to = if locked {
            self.hover = false;
            self.opacity = 0.;
            self.from = 0.;
            0.
        } else {
            // 锁屏、UAC 安全桌面或 RDP 断连时 GetCursorPos 会返回拒绝访问，降级为未悬停而非关闭桌面歌词。
            let mut at = POINT::default();
            let cursor = unsafe { GetCursorPos(&mut at).map(|()| at) };
            let hover = hover_from_cursor(cursor, down, |pt| unsafe {
                WindowFromPoint(pt) == self.hwnd
            });
            if self.hover != hover {
                self.hover = hover;
                self.from = self.opacity;
                self.hover_since = Instant::now();
            }
            let duration = if hover { 0.16 } else { 0.21 };
            let p = (self.hover_since.elapsed().as_secs_f32() / duration).min(1.);
            let to = if hover { 1. } else { 0. };
            self.opacity = to + (self.from - to) * (1. - p).powi(3);
            to
        };
        self.opacity != to
    }

    fn update(
        &mut self,
        m: &Model,
        locked: bool,
        down: u8,
        hover_btn: u8,
        moved: bool,
        display_changed: bool,
    ) -> Result<()> {
        let mut bounds = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut bounds)?;
        }
        if moved {
            self.save_anchor(bounds);
        }
        let hover_moving = self.pointer(locked, down);
        let active_lyrics = m.playing() && !m.lines().is_empty();
        if down == 6 {
            self.set_timer(timer_interval_ms(hover_moving, active_lyrics, 0.5, 0.5));
            return Ok(());
        }
        let (work, mon_dpi) = monitor_work_and_dpi(self.anchor);
        let dpi = mon_dpi.max(96);
        let limit = ((work.right - work.left) as f32 * 96. / dpi as f32 - 64.).clamp(232., 820.);
        if display_changed {
            self.redraw = true;
            let cur_size = SIZE {
                cx: (bounds.right - bounds.left).max(1),
                cy: (bounds.bottom - bounds.top).max(1),
            };
            self.anchor = clamp_anchor_to_work(self.anchor, cur_size, work, dpi);
        }
        let reset = self
            .canvas
            .as_ref()
            .is_none_or(|c| c.dpi != dpi || c.limit != limit);
        if reset {
            self.canvas = Some(Canvas::new(dpi, limit)?);
        }
        let (line, translation, target) = current(m);
        let (changed, canvas_size) = {
            let canvas = self.canvas.as_mut().ok_or_else(Error::empty)?;
            let changed = canvas.measure(line, translation)?;
            (changed, canvas.size)
        };
        let progress = next_progress(
            self.frame.progress,
            target,
            self.clock.elapsed().as_secs_f32(),
            changed,
            m.playing(),
        );
        self.set_timer(timer_interval_ms(hover_moving, active_lyrics, progress, target));
        let pos = clamp(self.anchor, canvas_size, work, dpi);
        let hovered = if !locked && self.hover { hover_btn } else { 0 };
        let state_changed = self.frame.light != m.light
            || self.frame.playing != m.playing()
            || self.frame.pressed != down
            || self.frame.hovered != hovered;
        let progress_q = quantize_progress(progress, canvas_size.cx as f32);
        let hover_q = quantize_hover(self.opacity);
        let unchanged = !reset && !moved && !changed && !self.redraw && !state_changed;
        if unchanged
            && self.last_progress_q == progress_q
            && self.last_hover_q == hover_q
            && pos.x == bounds.left
            && pos.y == bounds.top
        {
            return Ok(());
        }
        let min_gap = if hover_moving { 14 } else { 30 };
        if unchanged && self.clock.elapsed() < Duration::from_millis(min_gap) {
            return Ok(());
        }
        self.clock = Instant::now();
        self.redraw = false;
        self.last_progress_q = progress_q;
        self.last_hover_q = hover_q;
        self.frame = Frame {
            progress,
            hover: self.opacity,
            playing: m.playing(),
            light: m.light,
            pressed: down,
            hovered,
        };
        let canvas = self.canvas.as_ref().ok_or_else(Error::empty)?;
        canvas.present(self.hwnd, pos, &self.frame)?;
        if reset || display_changed {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        Ok(())
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            if self.timer_ms > 0 {
                let _ = KillTimer(Some(self.hwnd), 1);
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests;
