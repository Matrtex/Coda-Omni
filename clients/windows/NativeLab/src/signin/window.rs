// 原生无边框连续圆角插件登录窗，复用主窗 24 DIP 外壳、系统掩码编辑器与置顶唤回。
mod chrome;
mod layout;
mod paint;
mod two_factor;
use super::{
    active, Choice, Input, ManualOptions, Method, PasswordAccountMode, Result, SubmitError,
    SubmitOutcome, TwoFactorState,
};
use layout::*;
pub(crate) use layout::{px, work_area};
pub(crate) use paint::Canvas;
use std::{
    cell::{Cell, RefCell},
    sync::mpsc,
    thread,
    time::Instant,
};
use windows::{
    core::{w, Error, Result as WinResult, HSTRING},
    Win32::{
        Foundation::{GetLastError, COLORREF, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{DRAWITEMSTRUCT, EM_EMPTYUNDOBUFFER, EM_SETLIMITTEXT, EM_SETPASSWORDCHAR, EM_SETSEL, MEASUREITEMSTRUCT, WM_MOUSELEAVE},
            HiDpi::*, Input::KeyboardAndMouse::*, Shell::ShellExecuteW, WindowsAndMessaging::*,
        },
    },
};
const SUBMIT: i32 = 1;
const CANCEL: i32 = 2;
const COUNTRY: i32 = 100;
const ACCOUNT: i32 = 101;
const SECRET: i32 = 102;
const LIST: i32 = 103;
const SEND: i32 = 104;
const PASTE: i32 = 105;
const CLOSE_BTN: i32 = 106;
const OPEN_WEB: i32 = 107;
const CLOSED: &str = "已取消登录";
const FAILED: &str = "无法打开登录窗口";
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_SYSMENU.0 | WS_CLIPCHILDREN.0);

struct View {
    layout: Layout,
    canvas: Canvas,
    chrome: RefCell<Option<chrome::ChromeSurface>>,
    framed: Cell<bool>,
    name: String,
    identity: String,
    web_url: String,
    accounts: Vec<String>,
    action: Cell<i32>,
    hovered: Cell<HWND>,
    focus: Cell<HWND>,
    tooltip: Cell<HWND>,
    details: HSTRING,
    invalid: Cell<i32>,
    country_hidden: Cell<bool>,
    line_h: Cell<i32>,
    font: Cell<HFONT>,
    dpi: Cell<u32>,
    #[cfg(test)]
    drawn: RefCell<Vec<(i32, bool, i32, i32)>>,
}

struct Form {
    hwnd: HWND,
    view: Box<View>,
}

unsafe fn set(h: HWND, s: &str) {
    let _ = SetWindowTextW(h, &HSTRING::from(s));
    let _ = RedrawWindow(Some(h), None, None, RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW);
}

unsafe fn text(h: HWND) -> String {
    let mut buf = vec![0u16; GetWindowTextLengthW(h).clamp(0, 65536) as usize + 1];
    let size = GetWindowTextW(h, &mut buf);
    let result = String::from_utf16(&buf[..size as usize]).unwrap_or_default();
    buf.fill(0);
    std::hint::black_box(buf);
    result
}

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(v) = (GetWindowLongPtrW(h, GWLP_USERDATA) as *const View).as_ref() else {
        return DefWindowProcW(h, msg, w, l);
    };
    match msg {
        WM_CLOSE => v.action.set(CANCEL),
        active::WM_RAISE => {
            active::handle_raise_on_owner_thread(h, w.0 != 0);
            if IsWindowEnabled(v.focus.get()).as_bool() {
                let _ = SetFocus(Some(v.focus.get()));
            }
            v.repaint_chrome(h);
            v.redraw_children(h);
        }
        WM_SHOWWINDOW if w.0 != 0 => {
            v.repaint_chrome(h);
            v.redraw_children(h);
        }
        WM_NCHITTEST => {
            let mut pt = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
            if ScreenToClient(h, &mut pt).as_bool() {
                let scale = 96.0 / v.dpi.get().max(96) as f32;
                let (lx, ly) = (pt.x as f32 * scale - v.inset() as f32, pt.y as f32 * scale - v.inset() as f32);
                if lx < 0.0 || ly < 0.0 || lx > WIDTH as f32 || ly > v.layout.height as f32 {
                    return LRESULT(HTNOWHERE as isize);
                }
                let [cx, cy, cw, ch] = CLOSE_RECT.map(|n| n as f32);
                let on_close = lx >= cx && lx <= cx + cw && ly >= cy && ly <= cy + ch;
                return LRESULT((if ly < 83.0 && !on_close { HTCAPTION } else { HTCLIENT }) as isize);
            }
        }
        WM_ACTIVATE if w.0 as u16 == WA_INACTIVE as u16 => {
            let focus = GetFocus();
            if IsChild(h, focus).as_bool() {
                v.focus.set(focus);
            }
        }
        WM_ACTIVATE if IsWindowEnabled(v.focus.get()).as_bool() => {
            let _ = SetFocus(Some(v.focus.get()));
        }
        WM_COMMAND => {
            let id = (w.0 & 0xffff) as i32;
            let code = (w.0 >> 16) as u32;
            if code == BN_CLICKED
                && matches!(id, CANCEL | CLOSE_BTN | SUBMIT | SEND | PASTE | OPEN_WEB)
            {
                v.action.set(if id == CLOSE_BTN { CANCEL } else { id });
            } else if matches!(code, EN_SETFOCUS | EN_KILLFOCUS) {
                v.repaint_chrome(h);
                let _ = InvalidateRect(Some(h), None, false);
            } else if code == EN_CHANGE {
                if id == ACCOUNT {
                    v.sync_country_visibility(h);
                }
                if !v.layout.is_blocked() && v.invalid.replace(0) != 0 {
                    if let Ok(notice) = GetDlgItem(Some(h), NOTICE) {
                        set(notice, &v.layout.hint);
                    }
                    v.repaint_chrome(h);
                    let _ = InvalidateRect(Some(h), None, false);
                }
            }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
            let off = px(v.inset(), v.dpi.get());
            for c in v.layout.controls.iter().filter(|c| c.edit()) {
                let Some(area) = v.effective_area(c) else {
                    continue;
                };
                let [left, top, width, height] = area.map(|d| px(d, v.dpi.get()));
                let (left, top) = (left + off, top + off);
                if (left..left + width).contains(&x) && (top..top + height).contains(&y) {
                    if let Ok(child) = GetDlgItem(Some(h), c.id) {
                        let _ = SetFocus(Some(child));
                    }
                }
            }
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            if v.chrome.borrow().is_some() {
                v.repaint_chrome(h);
            } else {
                let _ = v.draw_body(h, dc);
            }
            let _ = EndPaint(h, &ps);
        }
        WM_PRINTCLIENT => {
            let _ = v.draw_body(h, HDC(w.0 as *mut _));
        }
        WM_DRAWITEM if l.0 != 0 => {
            v.handle_draw_item(&*(l.0 as *const DRAWITEMSTRUCT));
            return LRESULT(1);
        }
        WM_MEASUREITEM if w.0 == LIST as usize && l.0 != 0 => {
            (*(l.0 as *mut MEASUREITEMSTRUCT)).itemHeight = px(ROW, v.dpi.get()) as u32;
            return LRESULT(1);
        }
        WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX | WM_CTLCOLORBTN => {
            let edit = msg == WM_CTLCOLOREDIT
                || (msg == WM_CTLCOLORSTATIC
                    && matches!(
                        GetDlgCtrlID(HWND(l.0 as *mut _)),
                        ACCOUNT | COUNTRY | SECRET
                    ));
            return v.canvas.brush(HDC(w.0 as *mut _), edit);
        }
        WM_DPICHANGED if l.0 != 0 => {
            let rect = *(l.0 as *const RECT);
            if v.resize(h, (w.0 as u16 as u32).max(96), rect, false)
                .is_err()
            {
                v.action.set(CANCEL);
            }
        }
        _ => return DefWindowProcW(h, msg, w, l),
    }
    LRESULT(0)
}

impl Drop for Form {
    fn drop(&mut self) {
        unsafe {
            *self.view.chrome.borrow_mut() = None;
            if IsWindow(Some(self.hwnd)).as_bool() {
                self.clear();
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
            if !self.view.font.get().is_invalid() {
                let _ = DeleteObject(self.view.font.get().into());
            }
        }
    }
}

impl Form {
    unsafe fn new(
        name: &str,
        identity: &str,
        methods: &[Method],
        manual: &ManualOptions,
        light: bool,
    ) -> WinResult<Self> {
        let form = Self::create(name, identity, methods, manual, light, true)?;
        if form.view.chrome.borrow().is_some() {
            return Ok(form);
        }
        // 首次构建 DirectComposition 外壳失败时重建普通窗口，彻底脱离 WS_EX_NOREDIRECTIONBITMAP。
        drop(form);
        Self::create(name, identity, methods, manual, light, false)
    }

    unsafe fn create(
        name: &str,
        identity: &str,
        methods: &[Method],
        manual: &ManualOptions,
        light: bool,
        framed: bool,
    ) -> WinResult<Self> {
        let class = if crate::product::LAB { w!("CodaNativeLabSignIn") } else { w!("CodaOmniSignIn") };
        let instance = GetModuleHandleW(None)?;
        if RegisterClassW(&WNDCLASSW {
            hInstance: instance.into(), lpszClassName: class, hIcon: crate::platform::app_icon()?,
            hCursor: LoadCursorW(None, IDC_ARROW)?, lpfnWndProc: Some(proc), ..Default::default()
        }) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::from_thread());
        }
        let (work, dpi) = work_area()?;
        let method = methods.first().ok_or_else(Error::empty)?;
        let layout = Layout::new(method, methods.len(), manual);
        let accounts = methods
            .iter()
            .filter_map(|m| match m { Method::Account(_, label) => Some(label.clone()), _ => None })
            .collect();
        let country_hidden = !layout.password_mode.shows_country_code();
        let view = Box::new(View {
            canvas: Canvas::new(light, layout.icon)?, chrome: RefCell::new(None),
            framed: Cell::new(framed), layout, name: name.to_string(),
            identity: identity.to_string(), web_url: manual.web_url.clone(), accounts,
            action: Cell::new(0), hovered: Cell::default(), focus: Cell::default(),
            tooltip: Cell::default(), details: HSTRING::from(format!("{name}\n{identity}")),
            invalid: Cell::new(0), country_hidden: Cell::new(country_hidden),
            line_h: Cell::new(18), font: Cell::default(), dpi: Cell::new(dpi),
            #[cfg(test)]
            drawn: RefCell::new(Vec::new()),
        });
        let ex_style = if framed { WS_EX_NOREDIRECTIONBITMAP } else { WINDOW_EX_STYLE::default() };
        // 不跨线程绑定主窗 owner HWND，避免隐式 AttachThreadInput 死锁；唤回改由异步 WM_RAISE 驱动。
        let hwnd = CreateWindowExW(
            ex_style, class, w!("Coda-Omni  ·  插件登录"), STYLE,
            work.left, work.top, 1, 1, None, None, Some(instance.into()), None,
        )?;
        let form = Self { hwnd, view };
        // View 装箱后地址固定。销毁 HWND 前解除关联，回调只借用共享引用。
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, std::ptr::from_ref(&*form.view) as isize);
        crate::window_rect::apply_dwm_chrome(hwnd, !light, framed);
        for c in &form.view.layout.controls {
            c.create(hwnd, framed)?;
        }
        if let Ok(list) = GetDlgItem(Some(hwnd), LIST) {
            for label in &form.view.accounts {
                let label = HSTRING::from(label);
                if SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(label.as_ptr() as isize))).0 < 0 {
                    return Err(Error::from_thread());
                }
            }
            SendMessageW(list, LB_SETCURSEL, Some(WPARAM(0)), None);
        }
        form.view.resize(hwnd, GetDpiForWindow(hwnd).max(96), work, true)?;
        if form.view.layout.is_blocked() {
            form.apply_blocked_ui();
        }
        Ok(form)
    }

    unsafe fn field(&self, id: i32) -> HWND {
        GetDlgItem(Some(self.hwnd), id).unwrap_or_default()
    }

    unsafe fn clear(&self) {
        if let Ok(secret) = GetDlgItem(Some(self.hwnd), SECRET) {
            set(secret, "");
            SendMessageW(secret, EM_EMPTYUNDOBUFFER, None, None);
        }
    }

    unsafe fn status(&self, message: &str, invalid: i32) {
        self.view.invalid.set(invalid);
        if invalid != 0 && invalid != NOTICE {
            let _ = SetFocus(Some(self.field(invalid)));
        }
        set(self.field(NOTICE), message);
        self.view.repaint_chrome(self.hwnd);
        let _ = InvalidateRect(Some(self.hwnd), None, false);
    }

    unsafe fn key(&self, key: VIRTUAL_KEY) -> Option<i32> {
        let focus = GetFocus();
        match key {
            VK_ESCAPE => Some(CANCEL),
            VK_A if GetKeyState(VK_CONTROL.0 as i32) < 0
                && matches!(GetDlgCtrlID(focus), ACCOUNT | SECRET | COUNTRY) =>
            {
                SendMessageW(focus, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                Some(0)
            }
            VK_RETURN => Some(match GetDlgCtrlID(focus) {
                SEND => SEND,
                PASTE => PASTE,
                OPEN_WEB => OPEN_WEB,
                CANCEL | CLOSE_BTN => CANCEL,
                _ => SUBMIT,
            }),
            VK_TAB => {
                let reverse = GetKeyState(VK_SHIFT.0 as i32) < 0;
                if let Ok(next) = GetNextDlgTabItem(self.hwnd, Some(focus), reverse) {
                    let _ = SetFocus(Some(next));
                }
                Some(0)
            }
            _ => None,
        }
    }

    unsafe fn action(&self) -> Result<i32> {
        let mut msg = MSG::default();
        for _ in 0..48 {
            let action = self.view.action.take();
            if action != 0 {
                return Ok(action);
            }
            if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                break;
            }
            if msg.message == WM_QUIT {
                return Err(CLOSED);
            }
            if matches!(msg.message, WM_MOUSEMOVE | WM_MOUSELEAVE)
                && matches!(
                    GetDlgCtrlID(msg.hwnd),
                    SEND | CANCEL | PASTE | SUBMIT | OPEN_WEB | CLOSE_BTN
                )
            {
                let hovered = &self.view.hovered;
                if msg.message == WM_MOUSEMOVE && hovered.get() != msg.hwnd {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: msg.hwnd,
                        ..Default::default()
                    };
                    if TrackMouseEvent(&mut track).is_ok() {
                        hovered.set(msg.hwnd);
                        let _ = InvalidateRect(Some(msg.hwnd), None, false);
                    }
                } else if msg.message == WM_MOUSELEAVE {
                    if hovered.get() == msg.hwnd {
                        hovered.set(HWND::default());
                    }
                    let _ = InvalidateRect(Some(msg.hwnd), None, false);
                }
            }
            if msg.message == WM_KEYDOWN && !crate::platform::composing(msg.hwnd) {
                if let Some(action) = self.key(VIRTUAL_KEY(msg.wParam.0 as u16)) {
                    return Ok(action);
                }
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(0)
    }

    unsafe fn run(
        &self,
        source_id: &str,
        methods: &[Method],
        active_fn: impl Fn() -> bool,
        send: mpsc::SyncSender<Input>,
        recv: mpsc::Receiver<std::result::Result<SubmitOutcome, SubmitError>>,
    ) -> Result<Choice> {
        let method = methods.first().ok_or(FAILED)?;
        let start = if self.view.layout.is_blocked() {
            CANCEL
        } else {
            match method {
                Method::Account(..) => LIST,
                Method::Manual => SECRET,
                _ => ACCOUNT,
            }
        };
        let _guard = active::register(source_id, self.hwnd);
        let _ = ShowWindow(self.hwnd, SW_SHOWNORMAL);
        let _ = BringWindowToTop(self.hwnd);
        let _ = SetForegroundWindow(self.hwnd);
        let _ = SetFocus(Some(self.field(start)));
        self.view.focus.set(self.field(start));
        self.view.repaint_chrome(self.hwnd);
        self.view.redraw_children(self.hwnd);
        let mut pending = None::<bool>;
        let mut cooldown = None::<Instant>;
        let mut two_factor = TwoFactorState::default();
        let mut last_account = (String::new(), String::new());
        let mut last = None;
        let mut closed = false;
        while active_fn() && IsWindow(Some(self.hwnd)).as_bool() {
            if let Some(sms) = pending {
                match recv.try_recv() {
                    Ok(Ok(SubmitOutcome::Done)) if !sms => return Ok(Choice::Done),
                    Ok(_) if closed => return Err(CLOSED),
                    Ok(reply) => {
                        pending = None;
                        match reply {
                            Ok(SubmitOutcome::Done) => {
                                self.busy(false, two_factor.is_active());
                                cooldown = Some(Instant::now());
                                self.status("验证码已发送，请输入收到的短信验证码。", 0);
                                let _ = SetFocus(Some(self.field(SECRET)));
                            }
                            Ok(outcome @ SubmitOutcome::TwoFactorRequired { .. }) => {
                                let (msg, is_retry) = match &outcome {
                                    SubmitOutcome::TwoFactorRequired {
                                        message,
                                        is_retry_error,
                                        ..
                                    } => (message.clone(), *is_retry_error),
                                    SubmitOutcome::Done => (String::new(), false),
                                };
                                two_factor.apply_outcome(&last_account.0, &last_account.1, &outcome);
                                self.busy(false, two_factor.is_active());
                                self.apply_two_factor_ui(true, &msg, is_retry);
                            }
                            Err(err) => {
                                let reset = two_factor.apply_error(&err);
                                self.busy(false, two_factor.is_active());
                                if reset {
                                    self.apply_two_factor_ui(false, &err.message, true);
                                } else {
                                    self.status(&err.message, if sms { ACCOUNT } else { SECRET });
                                }
                            }
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => (),
                    _ => return Err(FAILED),
                }
            }
            let seconds = cooldown.map_or(0, |at| 60u64.saturating_sub(at.elapsed().as_secs()));
            let clickable = pending.is_none() && seconds == 0;
            if *method == Method::Sms && last != Some((seconds, clickable)) {
                last = Some((seconds, clickable));
                let sms = self.field(SEND);
                let _ = EnableWindow(sms, clickable);
                set(
                    sms,
                    &if seconds == 0 {
                        "获取验证码".into()
                    } else {
                        format!("{seconds} 秒后重发")
                    },
                );
            }
            let action = self.action()?;
            if action == CANCEL {
                if pending.is_none() {
                    return Err(CLOSED);
                }
                let _ = ShowWindow(self.hwnd, SW_HIDE);
                closed = true;
            } else if pending.is_none() {
                if action == OPEN_WEB && !self.view.web_url.is_empty() {
                    let res = ShellExecuteW(
                        Some(self.hwnd), w!("open"), &HSTRING::from(&self.view.web_url),
                        None, None, SW_SHOWNORMAL,
                    );
                    if res.0 as usize <= 32 {
                        self.status("未能打开系统浏览器，请手动访问官方登录页。", 0);
                    }
                } else if action == PASTE && *method == Method::Manual {
                    let secret = self.field(SECRET);
                    let _ = SetFocus(Some(secret));
                    SendMessageW(secret, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                    SendMessageW(secret, WM_PASTE, None, None);
                    SendMessageW(secret, EM_EMPTYUNDOBUFFER, None, None);
                } else if action == SUBMIT || (action == SEND && clickable && *method == Method::Sms) {
                    if start == LIST {
                        let idx = SendMessageW(self.field(LIST), LB_GETCURSEL, None, None).0 as usize;
                        return match methods.get(idx) {
                            Some(Method::Account(index, _)) => Ok(Choice::Account(*index)),
                            _ => Err("请选择可用账号"),
                        };
                    }
                    if let Some(input) = self.input(method, action == SEND, &two_factor) {
                        last_account = (input.account.clone(), input.country.clone());
                        self.clear();
                        self.busy(true, two_factor.is_active());
                        self.status(if input.send_sms { "正在发送验证码…" } else { "正在验证…" }, 0);
                        pending = Some(input.send_sms);
                        send.try_send(input).map_err(|_| FAILED)?;
                    }
                }
            }
            let wait_ms = if pending.is_some() { 16 } else { 50 };
            MsgWaitForMultipleObjectsEx(None, wait_ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
        Err(CLOSED)
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn choose(
    source_id: &str,
    name: &str,
    identity: &str,
    methods: &[Method],
    manual: &ManualOptions,
    light: bool,
    active_fn: impl Fn() -> bool,
    submit: impl Fn(Input) -> std::result::Result<SubmitOutcome, SubmitError> + Send,
) -> Result<Choice> {
    if !active_fn() {
        return Err(CLOSED);
    }
    match methods {
        [Method::Web] => return Ok(Choice::Web),
        [Method::Qr(channel, _)] => return Ok(Choice::Qr(channel.clone())),
        [Method::Local] => return Ok(Choice::Local),
        [] => return Err("插件未提供可用的授权方式"),
        [Method::Sms | Method::Password | Method::Manual] => (),
        _ if methods.iter().all(|m| matches!(m, Method::Account(..))) => (),
        _ => return Err("请重新选择登录方式"),
    }
    let form =
        unsafe { Form::new(name, identity, methods, manual, light) }.map_err(|_| FAILED)?;
    thread::scope(move |scope| {
        let (send, queue) = mpsc::sync_channel(1);
        let (results, recv) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("native-login-request".into())
            .spawn_scoped(scope, move || {
                while let Ok(input) = queue.recv() {
                    if results.send(submit(input)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| FAILED)?;
        unsafe { form.run(source_id, methods, active_fn, send, recv) }
    })
}

#[cfg(test)]
mod password_ux_tests;
#[cfg(test)]
mod tests;
