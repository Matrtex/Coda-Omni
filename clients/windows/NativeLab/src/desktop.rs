// 独立透明桌面歌词窗，跟随当前时间轴和主题，支持经典/左侧鱼眼切换、边缘缩放、滚轮字号与锁定穿透。

mod contrast;
pub(crate) use contrast::animations;
mod fisheye;
mod input;
mod layout;
mod menu;
mod render;
pub(crate) mod theme;

use crate::{
    model::{Action, Model},
    shell::{normalize_desktop_font_scale, Cmd, DesktopLyricsStyle},
};
use layout::{
    anchor_from_rect, button, clamp, clamp_anchor_to_work, current_line, hover_from_cursor,
    locked_timer_interval_ms, monitor_work_and_dpi, next_progress, pt_in_rect, quantize_hover,
    quantize_progress, timer_interval_ms, LockedDwell, CONTEXT_MENU_CMD, DRAG_CMD, FIT_LEFT_CMD,
    TOGGLE_STYLE_CMD, UNLOCK_CMD,
};
#[cfg(test)]
use layout::{
    button_at, button_at_mode, current, follow, resize_edge_at_dip, resolve_anchor,
    unlock_button_at, EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP, LOCKED_DWELL_MS,
    TOOLBAR_CLASSIC, TOOLBAR_FISHEYE,
};
use render::{Canvas, Frame};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    core::{w, Error, Result, HSTRING},
    Win32::{
        Foundation::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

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
            let mut w = Overlay::open(
                m.shell.folder.as_ref().map(|p| p.join("desktop.json")),
                m.shell.prefs.desktop_style,
                m.shell.prefs.desktop_fisheye_size,
            )?;
            w.lock(self.locked);
            self.window = Some(w);
        }
        let pending = input::take_pending();
        let mut changed_ui = pending.command != 0;
        match pending.command {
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
            FIT_LEFT_CMD => {
                if let Some(w) = self.window.as_mut() {
                    w.fit_fisheye_left_half(m);
                }
            }
            CONTEXT_MENU_CMD => {
                if self.handle_context_menu(m) {
                    return Ok(true);
                }
            }
            _ => {}
        }
        if pending.wheel_delta != 0 && !self.locked {
            let step = (pending.wheel_delta as f32 / 120.0) * 0.05;
            let raw = normalize_desktop_font_scale(m.shell.prefs.desktop_font_scale + step);
            let next = (raw * 100.0).round() / 100.0;
            if (m.shell.prefs.desktop_font_scale - next).abs() > 0.001 {
                m.shell.prefs.desktop_font_scale = next;
                m.save();
                changed_ui = true;
            }
        }
        if let Some(w) = self.window.as_mut() {
            if let Some(rect) = pending.resized_rect {
                let (work, dpi) = monitor_work_and_dpi(anchor_from_rect(rect));
                m.shell.prefs.desktop_fisheye_size =
                    Some(fisheye::geometry::dip_size_from_rect(rect, dpi));
                w.apply_resized_anchor(rect, work, dpi, pending.resize_finished);
                changed_ui = true;
            }
            if pending.resize_finished {
                m.save();
            }
            w.update(
                m,
                self.locked,
                pending.down,
                pending.hover_btn,
                pending.command == DRAG_CMD,
                pending.display_changed,
                pending.resizing,
            )?;
        }
        Ok(changed_ui)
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
    #[cfg(test)]
    fn open_classic(file: Option<PathBuf>) -> Result<Self> {
        Self::open(file, DesktopLyricsStyle::Classic, None)
    }

    fn open(
        file: Option<PathBuf>,
        style: DesktopLyricsStyle,
        saved_size: Option<(u16, u16)>,
    ) -> Result<Self> {
        let anchor = fisheye::load_anchor(file.as_deref(), style, saved_size);
        let (work, dpi) = monitor_work_and_dpi(anchor);
        let init_size = match style {
            DesktopLyricsStyle::Classic => SIZE {
                cx: (232 * dpi as i32) / 96,
                cy: (98 * dpi as i32) / 96,
            },
            DesktopLyricsStyle::LeftFisheye => {
                fisheye::geometry::resolve_fisheye_dimensions(work, dpi, saved_size).2
            }
        };
        let init_pos = match style {
            DesktopLyricsStyle::Classic => clamp(anchor, init_size, work, dpi),
            DesktopLyricsStyle::LeftFisheye => fisheye::geometry::clamp_fisheye(anchor, init_size, work),
        };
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
                lpfnWndProc: Some(input::procedure),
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
        input::reset(false, style == DesktopLyricsStyle::LeftFisheye);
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
                fisheye: style == DesktopLyricsStyle::LeftFisheye,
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
        input::reset(locked, self.style == DesktopLyricsStyle::LeftFisheye);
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
        let next = match self.style {
            DesktopLyricsStyle::Classic => clamp_anchor_to_work(raw, size, work, dpi),
            DesktopLyricsStyle::LeftFisheye => fisheye::geometry::clamp_fisheye_anchor(raw, size, work),
        };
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

    fn apply_resized_anchor(&mut self, r: RECT, work: RECT, _dpi: u32, persist: bool) {
        let size = SIZE {
            cx: (r.right - r.left).max(1),
            cy: (r.bottom - r.top).max(1),
        };
        self.anchor = fisheye::geometry::clamp_fisheye_anchor(anchor_from_rect(r), size, work);
        self.redraw = true;
        if persist {
            if let Some(file) = fisheye::anchor_path(self.file.as_deref(), self.style) {
                if let Ok(bytes) = serde_json::to_vec(&(self.anchor.x, self.anchor.y)) {
                    crate::async_save::save_atomic(file, bytes);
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

    fn pointer(&mut self, locked: bool, down: u8, resizing: bool, bounds: RECT) -> (bool, bool) {
        let mut at = POINT::default();
        let cursor = unsafe { GetCursorPos(&mut at).map(|()| at) };
        let fisheye = self.style == DesktopLyricsStyle::LeftFisheye;
        if locked {
            self.hover = false;
            self.opacity = 0.;
            self.from = 0.;
            let dwell_bounds = if fisheye {
                let (_, dpi) = monitor_work_and_dpi(self.anchor);
                RECT {
                    bottom: bounds.bottom.min(bounds.top + (64 * dpi as i32) / 96),
                    ..bounds
                }
            } else {
                bounds
            };
            let inside = cursor.as_ref().is_ok_and(|pt| pt_in_rect(*pt, dwell_bounds));
            let anim = self.dwell.step(inside, Instant::now());
            let over_unlock = self.dwell.alpha > 0.05
                && cursor
                    .as_ref()
                    .is_ok_and(|pt| button(*pt, bounds, true, fisheye) == UNLOCK_CMD);
            // 仅当指针落于浮现的小解锁按钮（或按下期间）才临时解除 WS_EX_TRANSPARENT，其余区域始终穿透。
            self.set_click_through(!(over_unlock || down == UNLOCK_CMD));
            return (anim, over_unlock);
        }
        self.dwell.reset();
        self.set_click_through(false);
        let active_drag = if resizing { 1 } else { down };
        let hover = hover_from_cursor(cursor, active_drag, |pt| unsafe {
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

    #[allow(clippy::too_many_arguments)]
    fn update(
        &mut self,
        m: &Model,
        locked: bool,
        down: u8,
        hover_btn: u8,
        moved: bool,
        display_changed: bool,
        resizing: bool,
    ) -> Result<()> {
        let mut bounds = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut bounds)?;
        }
        if moved {
            self.save_anchor(bounds);
        }
        self.sync_style(m.shell.prefs.desktop_style, m.shell.prefs.desktop_fisheye_size);
        input::sync_mode(locked, self.style == DesktopLyricsStyle::LeftFisheye);
        let (hover_moving, over_unlock) = self.pointer(locked, down, resizing, bounds);
        let active_lyrics = m.playing() && !m.lines().is_empty();
        if down == DRAG_CMD {
            self.set_timer(timer_interval_ms(hover_moving, active_lyrics, 0.5, 0.5));
            return Ok(());
        }
        if self.style == DesktopLyricsStyle::LeftFisheye {
            return self.update_fisheye(
                m,
                locked,
                down,
                hover_btn,
                moved,
                display_changed,
                bounds,
                hover_moving,
                over_unlock,
            );
        }
        let (work, mon_dpi) = monitor_work_and_dpi(self.anchor);
        let dpi = mon_dpi.max(96);
        let limit = layout::width_limit(work, dpi);
        let font_scale = normalize_desktop_font_scale(m.shell.prefs.desktop_font_scale);
        if display_changed {
            self.redraw = true;
            let cur_size = SIZE {
                cx: (bounds.right - bounds.left).max(1),
                cy: (bounds.bottom - bounds.top).max(1),
            };
            self.anchor = clamp_anchor_to_work(self.anchor, cur_size, work, dpi);
        }
        let reset = self.canvas.as_ref().is_none_or(|c| {
            c.dpi != dpi || c.limit != limit || (c.font_scale - font_scale).abs() > 0.001
        });
        if reset {
            if self.canvas.is_some() {
                // 跨屏或字号重建后旧字形掩码已失效，先提交新尺寸再取样。
                self.contrast.defer();
            }
            self.canvas = Some(Canvas::new_scaled(dpi, limit, font_scale)?);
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
            fisheye: false,
            pressed: down,
            hovered,
        };
        let (recolored, interval) = self.contrast.update(
            self.canvas.as_mut().ok_or_else(Error::empty)?,
            bounds,
            pos,
            &frame,
            m.shell.prefs.lyric_pair().map(|preset| preset.tones(m)),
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
