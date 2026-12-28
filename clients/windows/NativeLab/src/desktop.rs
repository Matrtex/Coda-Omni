// 独立透明桌面歌词窗，跟随当前时间轴和主题，支持多屏拖动、迷你工具栏与锁定穿透。

mod contrast;
mod fisheye;
mod layout;
mod render;

use crate::{
    model::{Action, Model},
    shell::{Cmd, DesktopLyricsStyle},
};
use layout::{
    anchor_from_rect, button, clamp, clamp_anchor_to_work, current_line, hover_button,
    hover_from_cursor, locked_timer_interval_ms, monitor_work_and_dpi, next_progress, pt_in_rect,
    quantize_hover, quantize_progress, timer_interval_ms, LockedDwell, TOGGLE_STYLE_CMD,
    UNLOCK_CMD,
};
#[cfg(test)]
use layout::{button_at, current, follow, resolve_anchor, unlock_button_at, CENTERS, LOCKED_DWELL_MS};
use render::{Canvas, Frame};
use std::{
    cell::Cell,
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
    locked_mode: bool,
}

thread_local! {
    static INPUT:Cell<Gesture>=Cell::new(Gesture::default());
}

unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let _wndproc = crate::watchdog::WndProcGuard::enter();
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
                state.down = button(pt, bounds, state.locked_mode);
                state.hover_btn = hover_button(pt, bounds, state.locked_mode);
                state.offset = POINT {
                    x: pt.x - bounds.left,
                    y: pt.y - bounds.top,
                };
                if state.down != 0 {
                    SetCapture(hwnd);
                }
            } else if msg == WM_LBUTTONUP {
                if state.down != 0 && (state.down == 6 || state.down == button(pt, bounds, state.locked_mode)) {
                    state.command = state.down;
                }
                state.down = 0;
                state.hover_btn = hover_button(pt, bounds, state.locked_mode);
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
                if state.down == 6 && !state.locked_mode && GetCapture() == hwnd {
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
                    state.hover_btn = hover_button(pt, bounds, state.locked_mode);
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
        WM_RBUTTONUP if !state.locked_mode => state.command = TOGGLE_STYLE_CMD,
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
                m.shell.notice("桌面歌词已锁定穿透，悬停片刻可点击锁形图标解锁");
            }
            5 => {
                m.shell.prefs.desktop = false;
                self.window = None;
                self.locked = false;
                m.save();
                return Ok(true);
            }
            UNLOCK_CMD => {
                self.set_locked(false);
                m.shell.notice("桌面歌词已解锁");
            }
            TOGGLE_STYLE_CMD => {
                let next = m.shell.prefs.desktop_style.toggle();
                m.command(Cmd::DesktopStyle(next));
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

struct Overlay {
    hwnd: HWND,
    style: DesktopLyricsStyle,
    canvas: Option<Canvas>,
    fisheye: fisheye::FisheyeRuntime,
    contrast: contrast::Adaptive,
    placement: layout::Placement,
    file: Option<PathBuf>,
    anchor: POINT,
    hover: bool,
    opacity: f32,
    from: f32,
    hover_since: Instant,
    dwell: LockedDwell,
    click_through: bool,
    frame: Frame,
    last_progress_q: u32,
    last_hover_q: u8,
    last_unlock_q: u8,
    clock: Instant,
    timer_ms: u32,
    redraw: bool,
}

impl Overlay {
    fn open(file: Option<PathBuf>) -> Result<Self> {
        let style = DesktopLyricsStyle::Classic;
        let anchor = fisheye::load_anchor(file.as_deref(), style);
        let (work, dpi) = monitor_work_and_dpi(anchor);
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
            style,
            canvas: None,
            fisheye: fisheye::FisheyeRuntime::default(),
            contrast: contrast::Adaptive::new(),
            placement: layout::Placement::default(),
            file,
            anchor,
            hover: false,
            opacity: 0.,
            from: 0.,
            hover_since: Instant::now(),
            dwell: LockedDwell::default(),
            click_through: false,
            frame: Frame {
                progress: 0.,
                hover: 0.,
                unlock_alpha: 0.,
                unlock_hover: false,
                unlock_press: false,
                playing: false,
                light: false,
                pressed: 0,
                hovered: 0,
            },
            last_progress_q: u32::MAX,
            last_hover_q: u8::MAX,
            last_unlock_q: u8::MAX,
            clock: Instant::now(),
            timer_ms: 0,
            redraw: true,
        })
    }

    fn set_click_through(&mut self, transparent: bool) {
        if self.click_through == transparent {
            return;
        }
        self.click_through = transparent;
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let bit = WS_EX_TRANSPARENT.0 as isize;
            let next = if transparent { ex | bit } else { ex & !bit };
            if next != ex {
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, next);
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0, 0, 0, 0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
            }
            if transparent && GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
        }
    }

    fn lock(&mut self, locked: bool) {
        self.set_click_through(locked);
        INPUT.set(Gesture {
            locked_mode: locked,
            ..Default::default()
        });
        self.dwell.reset();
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
        if let Some(file) = fisheye::anchor_path(self.file.as_deref(), self.style) {
            if let Ok(bytes) = serde_json::to_vec(&(self.anchor.x, self.anchor.y)) {
                crate::async_save::save_atomic(file, bytes);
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

    fn pointer(&mut self, locked: bool, down: u8, bounds: RECT) -> (bool, bool) {
        let mut at = POINT::default();
        let cursor = unsafe { GetCursorPos(&mut at).map(|()| at) };
        if locked {
            self.hover = false;
            self.opacity = 0.;
            self.from = 0.;
            let inside = cursor.as_ref().is_ok_and(|pt| pt_in_rect(*pt, bounds));
            let anim = self.dwell.step(inside, Instant::now());
            let over_unlock = self.dwell.alpha > 0.05
                && cursor.as_ref().is_ok_and(|pt| button(*pt, bounds, true) == UNLOCK_CMD);
            // 仅当指针落于浮现的小解锁按钮（或按下期间）才临时解除 WS_EX_TRANSPARENT，其余区域始终穿透。
            self.set_click_through(!(over_unlock || down == UNLOCK_CMD));
            return (anim, over_unlock);
        }
        self.dwell.reset();
        self.set_click_through(false);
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
        (self.opacity != to, false)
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
        self.sync_style(m.shell.prefs.desktop_style);
        let (hover_moving, over_unlock) = self.pointer(locked, down, bounds);
        let active_lyrics = m.playing() && !m.lines().is_empty();
        if down == 6 {
            self.set_timer(timer_interval_ms(hover_moving, active_lyrics, 0.5, 0.5));
            return Ok(());
        }
        if self.style == DesktopLyricsStyle::LeftFisheye {
            return self.update_fisheye(m, locked, down, hover_btn, moved, display_changed, bounds, hover_moving, over_unlock);
        }
        let (work, mon_dpi) = monitor_work_and_dpi(self.anchor);
        let dpi = mon_dpi.max(96);
        let limit = layout::width_limit(work, dpi);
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
            if self.canvas.is_some() {
                // 跨屏重建后旧字形掩码已失效，先提交新尺寸再取样。
                self.contrast.defer();
            }
            self.canvas = Some(Canvas::new(dpi, limit)?);
        }
        let line = current_line(m);
        let (changed, canvas_size, target) = {
            let canvas = self.canvas.as_mut().ok_or_else(Error::empty)?;
            let changed = canvas.measure(line.text, line.translation)?;
            let target = line
                .span
                .map_or(line.progress, |s| canvas.pixel_progress_for_span(s));
            (changed, self.placement.size(m, canvas.size, dpi), target)
        };
        let progress = next_progress(
            self.frame.progress,
            target,
            self.clock.elapsed().as_secs_f32(),
            changed,
            m.playing(),
        );
        let interval = if locked {
            locked_timer_interval_ms(
                hover_moving,
                self.dwell.dwelling_or_visible(),
                active_lyrics,
                progress,
                target,
            )
        } else {
            timer_interval_ms(hover_moving, active_lyrics, progress, target)
        };
        let pos = clamp(self.anchor, canvas_size, work, dpi);
        let hovered = if !locked && self.hover { hover_btn } else { 0 };
        let unlock_alpha = if locked { self.dwell.alpha } else { 0. };
        let unlock_press = locked && down == UNLOCK_CMD;
        let frame = Frame {
            progress,
            hover: self.opacity,
            unlock_alpha,
            unlock_hover: over_unlock,
            unlock_press,
            playing: m.playing(),
            light: m.light,
            pressed: down,
            hovered,
        };
        let (recolored, interval) = self.contrast.update(
            self.canvas.as_mut().ok_or_else(Error::empty)?,
            bounds,
            pos,
            &frame,
            moved || display_changed || changed || reset,
            interval,
        );
        self.set_timer(interval);
        let state_changed = self.frame.light != m.light
            || (self.opacity == 0. && self.frame.hover > 0.)
            || self.frame.playing != m.playing()
            || self.frame.pressed != down
            || self.frame.hovered != hovered
            || self.frame.unlock_hover != over_unlock
            || self.frame.unlock_press != unlock_press;
        let progress_q = quantize_progress(progress, canvas_size.cx as f32);
        let hover_q = quantize_hover(self.opacity);
        let unlock_q = quantize_hover(unlock_alpha);
        let unchanged = !reset && !moved && !changed && !self.redraw && !state_changed && !recolored;
        if unchanged
            && self.last_progress_q == progress_q
            && self.last_hover_q == hover_q
            && self.last_unlock_q == unlock_q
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
        self.last_unlock_q = unlock_q;
        self.frame = frame;
        let canvas = self.canvas.as_mut().ok_or_else(Error::empty)?;
        canvas.present(self.hwnd, pos, &self.frame)?;
        if reset || display_changed {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0,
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
