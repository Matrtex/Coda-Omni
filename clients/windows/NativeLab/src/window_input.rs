// 主窗口鼠标、滚轮、拖放、快捷键与非客户区输入消息分派。
use crate::{
    model::{Action, Model},
    platform, shell,
    window_loop::{self, CAPTURE_LOST, NC_HOVER_MOVE, POINTER_LEAVE},
};
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::ScreenToClient,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub fn dispatch(hwnd: HWND, msg: &MSG, m: &mut Model, dpi: u32, w: f32, h: f32, inset: f32) -> bool {
    let scale = 96. / dpi as f32;
    let x = msg.lParam.0 as i16 as f32 * scale - inset;
    let y = (msg.lParam.0 >> 16) as i16 as f32 * scale - inset;
    match msg.message {
        platform::CLOSE => m.command(shell::Cmd::Close),
        window_loop::NC_MAXIMIZE => m.command(shell::Cmd::Maximize),
        WM_HOTKEY => match msg.wParam.0 {
            81 => m.click(Action::Toggle),
            82 => m.click(Action::Step(-1)),
            83 => m.click(Action::Step(1)),
            _ => return false,
        },
        WM_RBUTTONUP => platform::menu(m, x, y),
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            m.shell.focus = None;
            m.down(x, y);
            unsafe {
                if m.captured() {
                    let _ = SetCapture(hwnd);
                } else {
                    window_loop::arm_mouse_leave(hwnd, &mut m.shell.scrolling.tracking);
                }
            }
        }
        WM_MOUSEMOVE | NC_HOVER_MOVE => {
            if msg.message == WM_MOUSEMOVE
                && (!m.captured() || (x >= 0. && y >= 0. && x < w && y < h))
            {
                unsafe { window_loop::arm_mouse_leave(hwnd, &mut m.shell.scrolling.tracking) };
            }
            let changed = m.pointer(x, y);
            platform::cursor::update(m);
            return changed;
        }
        windows::Win32::UI::Controls::WM_MOUSELEAVE | POINTER_LEAVE => {
            m.leave_pointer(false);
            if !m.captured() {
                platform::cursor::reset();
            }
        }
        WM_LBUTTONUP => {
            if m.finish_pointer_up(x, y, w, h) {
                platform::cursor::reset();
            } else {
                unsafe { window_loop::arm_mouse_leave(hwnd, &mut m.shell.scrolling.tracking) };
                platform::cursor::update(m);
            }
        }
        CAPTURE_LOST => {
            let _ = window_loop::take_capture_lost();
            m.leave_pointer(true);
            platform::cursor::reset();
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let horizontal = msg.message == WM_MOUSEHWHEEL;
            let delta = (msg.wParam.0 >> 16) as i16 as f32;
            let rows = if horizontal { delta / 120. } else { -delta / 120. };
            let mut pt = POINT {
                x: msg.lParam.0 as i16 as i32,
                y: (msg.lParam.0 >> 16) as i16 as i32,
            };
            if !unsafe { ScreenToClient(hwnd, &mut pt) }.as_bool() {
                return false;
            }
            m.cursor = (pt.x as f32 * scale - inset, pt.y as f32 * scale - inset);
            return window_loop::handle_wheel(m, rows, h, horizontal, msg.wParam.0 & 4 != 0);
        }
        WM_DROPFILES => m.import_paths(window_loop::dropped_files(msg.wParam)),
        WM_KEYDOWN if msg.lParam.0 & (1 << 30) == 0 => match VIRTUAL_KEY(msg.wParam.0 as u16) {
            key if platform::keyboard(m, key) => {}
            VK_ESCAPE => {
                m.up(0., 0., true);
                m.escape();
            }
            VK_RETURN => m.click(Action::Stage),
            VK_SPACE => m.click(Action::Toggle),
            VK_RIGHT => m.click(Action::Step(1)),
            VK_LEFT => m.click(Action::Step(-1)),
            VK_T if !m.stage.open => m.click(Action::Theme),
            VK_HOME if !m.stage.open => m.click(Action::Home),
            _ => return false,
        },
        WM_PAINT | WM_DISPLAYCHANGE => {}
        _ => return false,
    }
    true
}
