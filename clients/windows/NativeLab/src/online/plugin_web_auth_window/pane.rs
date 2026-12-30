// 独立授权窗口的 Win32 窗口、来源警示卡片、焦点、尺寸与销毁顺序。
use crate::signin::{active, anchor_work_area, centered_origin, px, Canvas};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use windows::{
    core::{w, Result as WinResult, HSTRING},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, WM_MOUSELEAVE},
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            WindowsAndMessaging::*,
        },
    },
};

pub(super) const CANCEL_BTN: i32 = 2;
const CARD: i32 = 3;
const TITLE: i32 = 4;
pub(super) const GRANT: &str =
    "请先核对域名。仅在你同意授权后，插件才会收到登录令牌。不信任此插件请取消。";

#[cfg(test)]
#[path = "ui_tests.rs"]
mod ui_tests;

pub(super) enum FocusMove {
    Programmatic,
    Next,
    Previous,
}

pub(super) trait WebHost {
    unsafe fn set_bounds(&self, rect: RECT) -> WinResult<()>;
    unsafe fn move_focus(&self, dir: FocusMove);
    unsafe fn close(&self);
}

pub(super) struct Pane {
    pub(super) hwnd: HWND,
    host: RefCell<Option<Box<dyn WebHost>>>,
    bounds: Cell<RECT>,
    canvas: RefCell<Canvas>,
    dpi: Cell<u32>,
    pub(super) notice: &'static str,
    hover: Cell<bool>,
    focus_cancel: Cell<bool>,
    top: Cell<i32>,
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let pane = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Pane).as_ref();
    let Some(p) = pane else {
        return DefWindowProcW(hwnd, msg, w, l);
    };
    match msg {
        active::WM_RAISE => {
            active::handle_raise_on_owner_thread(hwnd, w.0 != 0);
            p.restore_focus();
            return LRESULT(0);
        }
        active::WM_LOGIN_THEME => {
            if let Ok(canvas) = Canvas::new(w.0 != 0, "lock") {
                p.canvas.replace(canvas);
                crate::window_rect::apply_dwm_chrome(hwnd, w.0 == 0, false);
                let _ = RedrawWindow(
                    Some(hwnd),
                    None,
                    None,
                    RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
                );
            }
            return LRESULT(0);
        }
        WM_GETMINMAXINFO if l.0 != 0 => {
            let m = &mut *(l.0 as *mut MINMAXINFO);
            m.ptMinTrackSize.x = px(360, p.dpi.get());
            m.ptMinTrackSize.y = px(540, p.dpi.get());
            return LRESULT(0);
        }
        WM_SIZE => {
            let _ = p.resize();
        }
        WM_ACTIVATE => {
            if (w.0 & 0xffff) == WA_INACTIVE as usize {
                p.focus_cancel.set(GetFocus() == p.child(CANCEL_BTN));
            } else {
                DefWindowProcW(hwnd, msg, w, l);
                p.restore_focus();
                return LRESULT(0);
            }
        }
        WM_COMMAND
            if l.0 != 0
                && HWND(l.0 as *mut _) == p.child(CANCEL_BTN)
                && w.0 >> 16 == BN_CLICKED as usize =>
        {
            let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            return LRESULT(0);
        }
        WM_DRAWITEM if l.0 != 0 => {
            let item = &*(l.0 as *const DRAWITEMSTRUCT);
            let c = p.canvas.borrow();
            let dpi = p.dpi.get();
            let result = match item.CtlID as i32 {
                CANCEL_BTN => c.web_button(item, dpi, p.hover.get()),
                TITLE => c.web_title(item, dpi),
                CARD => p.card_height(&c, item.rcItem.right, Some(item)).map(|_| ()),
                _ => return DefWindowProcW(hwnd, msg, w, l),
            };
            return LRESULT(result.is_ok() as isize);
        }
        WM_ERASEBKGND => {
            let dc = HDC(w.0 as *mut _);
            let mut r = RECT::default();
            let _ = GetClientRect(hwnd, &mut r);
            let brush = p.canvas.borrow().brush(dc, false);
            FillRect(dc, &r, HBRUSH(brush.0 as *mut _));
            return LRESULT(1);
        }
        WM_DPICHANGED if l.0 != 0 => {
            p.dpi.set((w.0 as u16 as u32).max(96));
            let r = *(l.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                None,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            let _ = p.resize();
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, w, l)
}

impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
            // 必须先清空 GWLP_USERDATA，防止 host.close() 期间重入 window_proc 借用正在析构的 Pane。
            if IsWindow(Some(self.hwnd)).as_bool() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            }
            if let Some(host) = self.host.take() {
                host.close();
            }
            if IsWindow(Some(self.hwnd)).as_bool() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

impl Pane {
    pub(super) unsafe fn new(
        site: &str,
        notice: &'static str,
        owner: Option<HWND>,
        is_popup: bool,
        light: bool,
        probe: bool,
    ) -> WinResult<Rc<Self>> {
        let instance = GetModuleHandleW(None)?;
        let class = if crate::product::LAB {
            w!("CodaNativeLabPluginWebAuthWindow")
        } else {
            w!("CodaOmniPluginWebAuthWindow")
        };
        let desc = WNDCLASSW {
            hInstance: instance.into(),
            lpszClassName: class,
            hIcon: crate::platform::app_icon()?,
            lpfnWndProc: Some(window_proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&desc);
        let (anchor, area, dpi) = anchor_work_area()?;
        let width = (area.right - area.left).min(px(if is_popup { 540 } else { 680 }, dpi));
        let height = (area.bottom - area.top).min(px(820, dpi));
        let (win_x, win_y) = centered_origin(anchor, area, width, height);
        let canvas = Canvas::new(light, "lock")?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("正在连接"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            win_x,
            win_y,
            width,
            height,
            owner,
            None,
            Some(instance.into()),
            None,
        )?;
        crate::window_rect::apply_dwm_chrome(hwnd, !light, false);
        let pane = Rc::new(Self {
            hwnd,
            host: RefCell::new(None),
            bounds: Cell::new(RECT::default()),
            canvas: RefCell::new(canvas),
            dpi: Cell::new(GetDpiForWindow(hwnd).max(96)),
            notice,
            hover: Cell::new(false),
            focus_cancel: Cell::new(false),
            top: Cell::new(0),
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::as_ptr(&pane) as isize);
        for id in [TITLE, CARD, CANCEL_BTN] {
            let (class, style, caption) = if id == CANCEL_BTN {
                (
                    w!("BUTTON"),
                    WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32),
                    w!("取消  Esc"),
                )
            } else {
                (w!("STATIC"), WINDOW_STYLE(13), w!(""))
            };
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                class,
                caption,
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                0,
                0,
                Some(hwnd),
                Some(HMENU(id as usize as *mut _)),
                Some(instance.into()),
                None,
            )?;
        }
        pane.status(site, "正在连接")?;
        if !probe {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(pane)
    }

    pub(super) unsafe fn child(&self, id: i32) -> HWND {
        GetDlgItem(Some(self.hwnd), id).unwrap_or_default()
    }

    pub(super) fn light(&self) -> bool {
        self.canvas.borrow().light
    }

    pub(super) fn set_host(&self, host: Box<dyn WebHost>) {
        self.host.replace(Some(host));
    }

    pub(super) unsafe fn status(&self, site: &str, title: &str) -> WinResult<()> {
        SetWindowTextW(self.hwnd, &HSTRING::from(format!("{title}  ·  {site}")))?;
        SetWindowTextW(self.child(TITLE), &HSTRING::from(title))?;
        SetWindowTextW(
            self.child(CARD),
            &HSTRING::from(format!("{site}\n{}", self.notice)),
        )?;
        self.resize()?;
        RedrawWindow(
            Some(self.hwnd),
            None,
            None,
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        )
        .ok()
    }

    unsafe fn card_height(
        &self,
        c: &Canvas,
        width: i32,
        draw: Option<&DRAWITEMSTRUCT>,
    ) -> WinResult<i32> {
        let mut label = [0u16; 512];
        let len = GetWindowTextW(self.child(CARD), &mut label);
        let text = String::from_utf16_lossy(&label[..len as usize]);
        let site = text.lines().next().unwrap_or_default();
        let dpi = self.dpi.get();
        c.web_card(
            site,
            self.notice,
            width as f32 * 96. / dpi as f32,
            dpi,
            draw,
        )
    }

    unsafe fn resize(&self) -> WinResult<()> {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r)?;
        if r.right <= 0 || r.bottom <= 0 {
            return Ok(());
        }
        let scale = |v| px(v, self.dpi.get());
        let pad = scale(if r.right < scale(440) { 12 } else { 20 });
        let width = (r.right - 2 * pad).max(1);
        let height = scale(self.card_height(&self.canvas.borrow(), width, None)?);
        let btn = scale(100);
        for (id, x, y, w, h) in [
            (TITLE, pad, scale(12), width - btn - scale(8), scale(34)),
            (CANCEL_BTN, r.right - pad - btn, scale(12), btn, scale(34)),
            (CARD, pad, scale(56), width, height),
        ] {
            SetWindowPos(
                self.child(id),
                None,
                x,
                y,
                w.max(1),
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
        self.top.set(scale(68) + height);
        let _ = InvalidateRect(Some(self.hwnd), None, true);
        self.layout()
    }

    unsafe fn restore_focus(&self) {
        if self.focus_cancel.get() || self.host.borrow().is_none() {
            let _ = SetFocus(Some(self.child(CANCEL_BTN)));
        } else if let Some(host) = self.host.borrow().as_ref() {
            host.move_focus(FocusMove::Programmatic);
        }
    }

    pub(super) unsafe fn input(&self, msg: &MSG) -> bool {
        if msg.hwnd.is_invalid() || (msg.hwnd != self.hwnd && msg.hwnd != self.child(CANCEL_BTN)) {
            return false;
        }
        match msg.message {
            WM_MOUSEMOVE | WM_MOUSELEAVE if msg.hwnd != self.hwnd => {
                let hover = msg.message == WM_MOUSEMOVE;
                if self.hover.replace(hover) != hover {
                    if hover {
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: msg.hwnd,
                            ..Default::default()
                        });
                    }
                    let _ = InvalidateRect(Some(msg.hwnd), None, false);
                }
            }
            WM_KEYDOWN => match VIRTUAL_KEY(msg.wParam.0 as u16) {
                VK_ESCAPE | VK_RETURN => {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    return true;
                }
                VK_TAB => {
                    if let Some(host) = self.host.borrow().as_ref() {
                        let reverse = GetKeyState(VK_SHIFT.0 as i32) < 0;
                        host.move_focus(if reverse {
                            FocusMove::Previous
                        } else {
                            FocusMove::Next
                        });
                    }
                    return true;
                }
                _ => {}
            },
            _ => {}
        }
        false
    }

    pub(super) unsafe fn layout(&self) -> WinResult<()> {
        let mut r = RECT::default();
        GetClientRect(self.hwnd, &mut r)?;
        if r.right <= 0 || r.bottom <= 0 {
            return Ok(());
        }
        r.top = self.top.get();
        r.bottom = r.bottom.max(r.top + 1);
        if let Some(host) = self.host.borrow().as_ref() {
            if r != self.bounds.get() {
                host.set_bounds(r)?;
                self.bounds.set(r);
            }
        }
        Ok(())
    }
}
