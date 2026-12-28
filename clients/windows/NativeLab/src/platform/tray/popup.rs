// 原生分层托盘弹层窗口生命周期、多屏 DPI 获取、消息循环与失焦关闭。

use super::{
    input::{self, InputResult},
    layout::{
        drag_volume, entrance_transform, place_popup, Control, Layout, MenuState, ENTRANCE_MS,
    },
    render::Renderer,
    Outcome,
};
use crate::{
    covers::Covers,
    desktop::Desktop,
    model::{Action, Model},
};
use std::{cell::RefCell, collections::VecDeque, time::Instant};
use windows::{
    core::{w, Error, Result, HSTRING},
    Win32::{
        Foundation::*,
        Graphics::Gdi::{
            GetMonitorInfoW, MonitorFromPoint, ScreenToClient, MONITORINFO,
            MONITOR_DEFAULTTONEAREST,
        },
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::WM_MOUSELEAVE,
            HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI},
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

const TIMER_ANIM: usize = 1;
const TIMER_SYNC: usize = 2;
const REOPEN_DEBOUNCE_MS: u128 = 250;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TrayAction {
    Ignore,
    Dismiss,
    Restore,
}

/// 过滤弹层打开期间转发来的托盘消息，避免 WM_MOUSEMOVE 或同一次右键附带的 WM_CONTEXTMENU 误关菜单。
pub(super) fn classify_tray_message(kind: u32, elapsed_ms: u128) -> TrayAction {
    match kind & 0xffff {
        WM_LBUTTONUP | WM_LBUTTONDBLCLK => TrayAction::Restore,
        WM_RBUTTONUP | WM_CONTEXTMENU => {
            if elapsed_ms < REOPEN_DEBOUNCE_MS {
                TrayAction::Ignore
            } else {
                TrayAction::Dismiss
            }
        }
        _ => TrayAction::Ignore,
    }
}

#[derive(Clone, Copy, Debug)]
enum PopupEvent {
    Move(f32, f32),
    Leave,
    Down(f32, f32),
    Up(f32, f32),
    CancelCapture,
    Wheel(i16, f32, f32),
    Key { vk: VIRTUAL_KEY, shift: bool },
    Dismiss,
    DpiChanged(u32),
}

thread_local! {
    static EVENTS: RefCell<VecDeque<PopupEvent>> = const { RefCell::new(VecDeque::new()) };
    static ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static TRACKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn push_event(ev: PopupEvent) {
    EVENTS.with(|q| q.borrow_mut().push_back(ev));
}

fn client_dip(hwnd: HWND, lp: LPARAM) -> (f32, f32) {
    let scale = 96.0 / unsafe { GetDpiForWindow(hwnd) }.max(96) as f32;
    (
        lp.0 as i16 as f32 * scale,
        (lp.0 >> 16) as i16 as f32 * scale,
    )
}

fn screen_to_client_dip(hwnd: HWND, lp: LPARAM) -> (f32, f32) {
    let mut pt = POINT {
        x: lp.0 as i16 as i32,
        y: (lp.0 >> 16) as i16 as i32,
    };
    unsafe {
        let _ = ScreenToClient(hwnd, &mut pt);
        let scale = 96.0 / GetDpiForWindow(hwnd).max(96) as f32;
        (pt.x as f32 * scale, pt.y as f32 * scale)
    }
}

unsafe extern "system" fn popup_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            if !TRACKING.get() {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut track).is_ok() {
                    TRACKING.set(true);
                }
            }
            let (x, y) = client_dip(hwnd, lp);
            push_event(PopupEvent::Move(x, y));
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            TRACKING.set(false);
            push_event(PopupEvent::Leave);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (x, y) = client_dip(hwnd, lp);
            push_event(PopupEvent::Down(x, y));
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = client_dip(hwnd, lp);
            push_event(PopupEvent::Up(x, y));
            LRESULT(0)
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            TRACKING.set(false);
            push_event(PopupEvent::CancelCapture);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let (x, y) = screen_to_client_dip(hwnd, lp);
            push_event(PopupEvent::Wheel((wp.0 >> 16) as i16, x, y));
            LRESULT(0)
        }
        WM_KEYDOWN => {
            push_event(PopupEvent::Key {
                vk: VIRTUAL_KEY(wp.0 as u16),
                shift: GetKeyState(VK_SHIFT.0 as i32) < 0,
            });
            LRESULT(0)
        }
        WM_ACTIVATE if ARMED.get() && (wp.0 & 0xffff) == WA_INACTIVE as usize => {
            push_event(PopupEvent::Dismiss);
            LRESULT(0)
        }
        WM_KILLFOCUS if ARMED.get() && GetForegroundWindow() != hwnd => {
            push_event(PopupEvent::Dismiss);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            push_event(PopupEvent::DpiChanged(((wp.0 & 0xffff) as u32).max(96)));
            LRESULT(0)
        }
        WM_DISPLAYCHANGE | WM_CLOSE => {
            push_event(PopupEvent::Dismiss);
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

struct PopupGuard {
    hwnd: HWND,
    anim_timer: bool,
    sync_timer: bool,
}

impl Drop for PopupGuard {
    fn drop(&mut self) {
        ARMED.set(false);
        TRACKING.set(false);
        EVENTS.with(|q| q.borrow_mut().clear());
        unsafe {
            if GetCapture() == self.hwnd {
                let _ = ReleaseCapture();
            }
            if self.anim_timer {
                let _ = KillTimer(Some(self.hwnd), TIMER_ANIM);
            }
            if self.sync_timer {
                let _ = KillTimer(Some(self.hwnd), TIMER_SYNC);
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn monitor_work_and_dpi(anchor: POINT, owner: HWND) -> (RECT, u32) {
    unsafe {
        let monitor = MonitorFromPoint(anchor, MONITOR_DEFAULTTONEAREST);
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
                GetDpiForWindow(owner).max(96)
            };
        (work, dpi)
    }
}

fn ensure_class() -> Result<(HINSTANCE, windows::core::PCWSTR)> {
    let instance: HINSTANCE = unsafe { GetModuleHandleW(None)? }.into();
    let class = if crate::product::LAB {
        w!("CodaNativeLab.TrayMenu")
    } else {
        w!("CodaOmni.TrayMenu")
    };
    let wc = WNDCLASSW {
        hInstance: instance,
        lpszClassName: class,
        lpfnWndProc: Some(popup_proc),
        hCursor: unsafe { LoadCursorW(None, IDC_ARROW)? },
        ..Default::default()
    };
    if unsafe { RegisterClassW(&wc) } == 0
        && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
    {
        return Err(Error::from_thread());
    }
    Ok((instance, class))
}

pub(super) unsafe fn show(
    owner: HWND,
    anchor: POINT,
    m: &mut Model,
    desktop: &mut Desktop,
) -> Result<Outcome> {
    EVENTS.with(|q| q.borrow_mut().clear());
    ARMED.set(false);
    TRACKING.set(false);

    let (work, mut dpi) = monitor_work_and_dpi(anchor, owner);
    let layout = Layout::build();
    let mut renderer = Renderer::new(dpi, layout)?;
    let (instance, class) = ensure_class()?;
    let title = HSTRING::from(format!("{} 托盘菜单", env!("APP_PRODUCT")));
    let mut pos = place_popup(anchor, renderer.size, work, dpi);
    // 激活另一个顶层窗口会让系统 EDIT 结束预编辑。此时只显示可点击的托盘菜单。
    let focus = GetFocus();
    let keep_ime = IsChild(owner, focus).as_bool() && crate::platform::composing(focus);
    let mut style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
    if keep_ime {
        style |= WS_EX_NOACTIVATE;
    }
    let hwnd = CreateWindowExW(
        style,
        class,
        &title,
        WS_POPUP,
        pos.x,
        pos.y,
        renderer.size.cx,
        renderer.size.cy,
        None,
        None,
        Some(instance),
        None,
    )?;

    let mut guard = PopupGuard {
        hwnd,
        anim_timer: false,
        sync_timer: false,
    };
    let mut state = MenuState::from_model(m, desktop.locked());
    // 首帧保留微弱可见度，避免 0 透明度分层窗在首帧前无法命中。
    (state.anim_opacity, state.anim_scale, state.anim_offset_y) = entrance_transform(16.0);

    let mut covers = Covers::default();
    let mut requested_cover: Option<usize> = None;
    let _ = input::refresh_cover(
        &mut covers,
        &mut requested_cover,
        &mut renderer,
        m,
        state.track_id,
    );

    // 首帧渲染成功才显示弹窗，任何异常立即交回上层回退原 Win32 菜单。
    renderer.present(hwnd, pos, &state)?;
    let start = Instant::now();
    let _ = ShowWindow(hwnd, if keep_ime { SW_SHOWNOACTIVATE } else { SW_SHOW });
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOPMOST),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
    );
    if !keep_ime {
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
    }
    ARMED.set(true);

    guard.anim_timer = SetTimer(Some(hwnd), TIMER_ANIM, 16, None) != 0;
    let mut sync_fast = m.shell.prefs.desktop && m.playing();
    guard.sync_timer = SetTimer(Some(hwnd), TIMER_SYNC, if sync_fast { 16 } else { 60 }, None) != 0;

    let mut animating = true;
    let mut last_tick = Instant::now();
    let mut outcome = Outcome::None;
    let mut closing = false;
    let mut msg = MSG::default();

    while !closing {
        let status = GetMessageW(&mut msg, None, 0, 0).0;
        if status < 0 {
            break;
        }
        if status == 0 {
            PostQuitMessage(msg.wParam.0 as i32);
            break;
        }
        // 自绘托盘拥有独立消息循环，沿用主循环成功取消息后的心跳规则。
        crate::watchdog::heartbeat();
        if msg.hwnd == owner && msg.message == crate::platform::MENU {
            match classify_tray_message(msg.lParam.0 as u32, start.elapsed().as_millis()) {
                TrayAction::Ignore => continue,
                TrayAction::Restore => {
                    outcome = Outcome::Restore;
                    break;
                }
                TrayAction::Dismiss => break,
            }
        }
        if msg.hwnd == owner && msg.message == crate::platform::CLOSE {
            let _ = PostMessageW(Some(owner), crate::platform::CLOSE, msg.wParam, msg.lParam);
            break;
        }
        if keep_ime && msg.hwnd != hwnd
            && matches!(msg.message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_KEYDOWN)
        {
            // 让主循环按原来的 IME 和快捷键规则处理返回编辑框的输入。
            let _ = PostMessageW(Some(msg.hwnd), msg.message, msg.wParam, msg.lParam);
            break;
        }
        if crate::platform::media_key(&msg, m) {
            continue;
        }
        if msg.message == WM_HOTKEY {
            match msg.wParam.0 {
                81 => m.click(Action::Toggle),
                82 => m.click(Action::Step(-1)),
                83 => m.click(Action::Step(1)),
                _ => {}
            }
            continue;
        }
        let is_timer = msg.hwnd == hwnd && msg.message == WM_TIMER;
        let _ = TranslateMessage(&msg);
        let _ = DispatchMessageW(&msg);

        let mut dirty = false;
        while let Some(ev) = EVENTS.with(|q| q.borrow_mut().pop_front()) {
            let res = match ev {
                PopupEvent::Move(x, _) if state.dragging_volume => {
                    let v = drag_volume(x, layout.volume_slider);
                    if (v - m.media.volume()).abs() > 0.0005 {
                        m.media.set_volume(v);
                        m.shell.micro.hud = 0.95;
                        state.volume = v;
                        InputResult::Continue(true)
                    } else {
                        InputResult::Continue(false)
                    }
                }
                PopupEvent::Move(x, y) => {
                    let hover = layout.hit_test(x, y);
                    let changed = hover != state.hover;
                    state.hover = hover;
                    InputResult::Continue(changed)
                }
                PopupEvent::Leave => {
                    InputResult::Continue(!state.dragging_volume && state.hover.take().is_some())
                }
                PopupEvent::Down(x, y) => input::handle_down(hwnd, &layout, &mut state, m, x, y),
                PopupEvent::Up(x, y) => {
                    input::handle_up(hwnd, &layout, &mut state, m, desktop, x, y)
                }
                PopupEvent::CancelCapture => {
                    let changed =
                        state.dragging_volume || state.pressed.is_some() || state.hover.is_some();
                    state.dragging_volume = false;
                    state.pressed = None;
                    state.hover = None;
                    InputResult::Continue(changed)
                }
                PopupEvent::Wheel(d, x, y) => {
                    InputResult::Continue(input::handle_wheel(&layout, &mut state, m, d, x, y))
                }
                PopupEvent::Key { vk, shift } => {
                    input::handle_key(vk, shift, &mut state, m, desktop)
                }
                PopupEvent::DpiChanged(next_dpi) if next_dpi != dpi => {
                    let mut rebuilt_ok = false;
                    if let Ok(mut rebuilt) = Renderer::new(next_dpi, layout) {
                        dpi = next_dpi;
                        let (next_work, _) = monitor_work_and_dpi(anchor, owner);
                        pos = place_popup(anchor, rebuilt.size, next_work, dpi);
                        requested_cover = None;
                        let _ = input::refresh_cover(
                            &mut covers,
                            &mut requested_cover,
                            &mut rebuilt,
                            m,
                            state.track_id,
                        );
                        renderer = rebuilt;
                        rebuilt_ok = true;
                    }
                    InputResult::Continue(rebuilt_ok)
                }
                PopupEvent::DpiChanged(_) => InputResult::Continue(false),
                PopupEvent::Dismiss => InputResult::Close(Outcome::None),
            };
            match res {
                InputResult::Continue(c) => dirty |= c,
                InputResult::Close(out) => {
                    outcome = out;
                    closing = true;
                    break;
                }
            }
        }
        if closing {
            break;
        }
        if is_timer && msg.wParam.0 == TIMER_ANIM && animating {
            let ms = start.elapsed().as_secs_f32() * 1000.0;
            (state.anim_opacity, state.anim_scale, state.anim_offset_y) = entrance_transform(ms);
            dirty = true;
            if ms >= ENTRANCE_MS {
                animating = false;
                if guard.anim_timer {
                    let _ = KillTimer(Some(hwnd), TIMER_ANIM);
                    guard.anim_timer = false;
                }
            }
        }
        if is_timer && msg.wParam.0 == TIMER_SYNC {
            if keep_ime && GetFocus() != focus {
                break;
            }
            let dt = last_tick.elapsed().as_secs_f32().min(0.1);
            last_tick = Instant::now();
            let _ = m.tick(dt);
            if m.online.release.exit {
                let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
                break;
            }
            let _ = desktop.sync(m);
            let want_fast = m.shell.prefs.desktop && m.playing();
            if want_fast != sync_fast {
                sync_fast = want_fast;
                guard.sync_timer =
                    SetTimer(Some(hwnd), TIMER_SYNC, if sync_fast { 16 } else { 60 }, None) != 0;
            }
            dirty |= input::refresh_cover(
                &mut covers,
                &mut requested_cover,
                &mut renderer,
                m,
                state.track_id,
            );
        }
        let latest = MenuState::from_model(m, desktop.locked());
        if !latest.visual_eq(&state) {
            state.title = latest.title;
            state.subtitle = latest.subtitle;
            state.track_id = latest.track_id;
            state.playing = latest.playing;
            state.can_fav = latest.can_fav;
            state.liked = latest.liked;
            state.mode = latest.mode;
            if !state.dragging_volume {
                state.volume = latest.volume;
            }
            state.lyrics_on = latest.lyrics_on;
            state.lyrics_style = latest.lyrics_style;
            state.lyrics_locked = latest.lyrics_locked;
            state.light = latest.light;
            if !state.can_fav && state.focus == Some(Control::Favorite) {
                state.focus = Some(Control::Prev);
            }
            let _ = input::refresh_cover(
                &mut covers,
                &mut requested_cover,
                &mut renderer,
                m,
                state.track_id,
            );
            dirty = true;
        }
        if dirty && renderer.present(hwnd, pos, &state).is_err() {
            break;
        }
    }
    Ok(outcome)
}
