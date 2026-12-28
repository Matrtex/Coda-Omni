// 桌面歌词分层窗 Win32 输入过程：处理拖拽移动、边缘/四角缩放、工具条热区、滚轮字号调节与右键切换。

use super::{
    fisheye::geometry::compute_resized_rect,
    layout::{
        anchor_from_rect, button, edge_cursor_id, hover_button, monitor_work_and_dpi,
        resize_edge_at, DRAG_CMD, TOGGLE_STYLE_CMD,
    },
};
use std::cell::Cell;
use windows::Win32::{
    Foundation::*,
    UI::{Controls::WM_MOUSELEAVE, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Default)]
pub(super) struct Gesture {
    pub down: u8,
    pub hover_btn: u8,
    pub hover_edge: u8,
    pub resize_edge: u8,
    pub resize_start_pt: POINT,
    pub resize_start_rect: RECT,
    pub resized_rect: Option<RECT>,
    pub resize_finished: bool,
    pub wheel_delta: i32,
    pub offset: POINT,
    pub command: u8,
    pub tracking: bool,
    pub display_changed: bool,
    pub locked_mode: bool,
    pub fisheye_mode: bool,
}

thread_local! {
    static INPUT: Cell<Gesture> = Cell::new(Gesture::default());
}

pub(super) fn reset(locked_mode: bool, fisheye_mode: bool) {
    INPUT.set(Gesture {
        locked_mode,
        fisheye_mode,
        ..Default::default()
    });
}

pub(super) fn sync_mode(locked_mode: bool, fisheye_mode: bool) {
    let mut state = INPUT.get();
    if state.locked_mode != locked_mode || state.fisheye_mode != fisheye_mode {
        state.locked_mode = locked_mode;
        state.fisheye_mode = fisheye_mode;
        if locked_mode || !fisheye_mode {
            state.resize_edge = 0;
            state.hover_edge = 0;
            state.resized_rect = None;
            state.resize_finished = false;
        }
        INPUT.set(state);
    }
}

pub(super) struct PendingInput {
    pub down: u8,
    pub hover_btn: u8,
    pub command: u8,
    pub display_changed: bool,
    pub resized_rect: Option<RECT>,
    pub resize_finished: bool,
    pub wheel_delta: i32,
    pub resizing: bool,
}

pub(super) fn take_pending() -> PendingInput {
    let mut state = INPUT.get();
    let pending = PendingInput {
        down: state.down,
        hover_btn: state.hover_btn,
        command: std::mem::take(&mut state.command),
        display_changed: std::mem::take(&mut state.display_changed),
        resized_rect: state.resized_rect.take(),
        resize_finished: std::mem::take(&mut state.resize_finished),
        wheel_delta: std::mem::take(&mut state.wheel_delta),
        resizing: state.resize_edge != 0,
    };
    INPUT.set(state);
    pending
}

pub(super) unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    let _wndproc = crate::watchdog::WndProcGuard::enter();
    let mut state = INPUT.get();
    match msg {
        WM_SETCURSOR if (lp.0 as u16 as u32) == HTCLIENT => {
            let active_edge = if state.resize_edge != 0 {
                state.resize_edge
            } else {
                state.hover_edge
            };
            let id = if active_edge != 0 {
                edge_cursor_id(active_edge)
            } else if state.down == DRAG_CMD {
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
            let resizable = !state.locked_mode && state.fisheye_mode;
            if msg == WM_LBUTTONDOWN {
                let edge = resize_edge_at(pt, bounds, resizable);
                if edge != 0 {
                    state.resize_edge = edge;
                    state.hover_edge = edge;
                    state.resize_start_pt = pt;
                    state.resize_start_rect = bounds;
                    state.down = 0;
                    state.hover_btn = 0;
                    SetCapture(hwnd);
                } else {
                    state.resize_edge = 0;
                    state.down = button(pt, bounds, state.locked_mode, state.fisheye_mode);
                    state.hover_btn =
                        hover_button(pt, bounds, state.locked_mode, state.fisheye_mode);
                    state.offset = POINT {
                        x: pt.x - bounds.left,
                        y: pt.y - bounds.top,
                    };
                    if state.down != 0 {
                        SetCapture(hwnd);
                    }
                }
            } else if msg == WM_LBUTTONUP {
                if state.resize_edge != 0 {
                    let (work, dpi) = monitor_work_and_dpi(anchor_from_rect(state.resize_start_rect));
                    state.resized_rect = Some(compute_resized_rect(
                        state.resize_start_rect,
                        state.resize_start_pt,
                        pt,
                        state.resize_edge,
                        work,
                        dpi,
                    ));
                    state.resize_edge = 0;
                    state.resize_finished = true;
                    state.hover_edge = resize_edge_at(pt, bounds, resizable);
                    let _ = ReleaseCapture();
                } else {
                    if state.down != 0
                        && (state.down == DRAG_CMD
                            || state.down
                                == button(pt, bounds, state.locked_mode, state.fisheye_mode))
                    {
                        state.command = state.down;
                    }
                    state.down = 0;
                    state.hover_btn =
                        hover_button(pt, bounds, state.locked_mode, state.fisheye_mode);
                    state.hover_edge = resize_edge_at(pt, bounds, resizable);
                    let _ = ReleaseCapture();
                }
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
                if state.resize_edge != 0 && resizable && GetCapture() == hwnd {
                    state.hover_btn = 0;
                    state.hover_edge = state.resize_edge;
                    let (work, dpi) =
                        monitor_work_and_dpi(anchor_from_rect(state.resize_start_rect));
                    state.resized_rect = Some(compute_resized_rect(
                        state.resize_start_rect,
                        state.resize_start_pt,
                        pt,
                        state.resize_edge,
                        work,
                        dpi,
                    ));
                } else if state.down == DRAG_CMD && !state.locked_mode && GetCapture() == hwnd {
                    state.hover_btn = 0;
                    state.hover_edge = 0;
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
                    state.hover_edge = resize_edge_at(pt, bounds, resizable);
                    state.hover_btn = if state.hover_edge != 0 {
                        0
                    } else {
                        hover_button(pt, bounds, state.locked_mode, state.fisheye_mode)
                    };
                }
            }
        }
        WM_MOUSEWHEEL if !state.locked_mode => {
            state.wheel_delta = state
                .wheel_delta
                .saturating_add((wp.0 >> 16) as i16 as i32);
        }
        WM_MOUSELEAVE => {
            state.tracking = false;
            state.hover_btn = 0;
            state.hover_edge = 0;
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            if state.resize_edge != 0 {
                state.resize_edge = 0;
                state.resize_finished = true;
            } else if state.down == DRAG_CMD {
                state.command = DRAG_CMD;
            }
            state.down = 0;
            state.hover_btn = 0;
            state.hover_edge = 0;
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
