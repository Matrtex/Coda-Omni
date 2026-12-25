// 独立 Win32 登录方式选择框，使用原生掩码编辑器，后台提交时继续响应窗口消息。
use super::{Choice, Input, Method, Result};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, Result as WinResult, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::{EM_EMPTYUNDOBUFFER, EM_SETLIMITTEXT},
            HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem},
            Input::KeyboardAndMouse::{EnableWindow, GetFocus, SetFocus, VK_ESCAPE, VK_RETURN},
            WindowsAndMessaging::*,
        },
    },
};

const SELECT: i32 = 101;
const SEND: i32 = 102;
const SUBMIT: i32 = 1;
const CANCEL: i32 = 2;
const CLOSED: &str = "已取消登录";
const FAILED: &str = "无法打开登录窗口";

unsafe extern "system" fn proc(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_CLOSE || msg == WM_COMMAND {
        let id = if msg == WM_CLOSE {
            CANCEL
        } else {
            (w.0 & 0xffff) as i32
        };
        let action = (w.0 >> 16) as u32;
        if (id == SELECT && action == CBN_SELCHANGE)
            || (matches!(id, CANCEL | SUBMIT | SEND) && action == BN_CLICKED)
        {
            SetWindowLongPtrW(h, GWLP_USERDATA, id as isize);
        }
        return LRESULT(0);
    }
    DefWindowProcW(h, msg, w, l)
}

struct Host(HWND, HFONT);

impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(Some(self.0)).as_bool() {
                let _ = DestroyWindow(self.0);
            }
            let _ = DeleteObject(self.1.into());
        }
    }
}

struct Form {
    host: Host,
    modes: HWND,
    account: HWND,
    account_label: HWND,
    country: HWND,
    secret: HWND,
    secret_label: HWND,
    sms: HWND,
    explanation: HWND,
    status: HWND,
    confirm: HWND,
}

unsafe fn set(h: HWND, s: &str) {
    let _ = SetWindowTextW(h, &HSTRING::from(s));
}

unsafe fn text(h: HWND) -> String {
    let mut buf = vec![0u16; GetWindowTextLengthW(h).clamp(0, 65536) as usize + 1];
    let size = GetWindowTextW(h, &mut buf);
    let result = String::from_utf16(&buf[..size as usize]).unwrap_or_default();
    buf.fill(0);
    std::hint::black_box(buf);
    result
}

unsafe fn show(h: HWND, visible: bool) {
    let _ = ShowWindow(h, if visible { SW_SHOWNA } else { SW_HIDE });
}

impl Form {
    unsafe fn new(name: &str, identity: &str, methods: &[Method]) -> WinResult<Self> {
        let class = w!("CodaNativeLabSignIn");
        let instance = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            hInstance: instance.into(),
            lpszClassName: class,
            hIcon: crate::platform::app_icon()?,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            lpfnWndProc: Some(proc),
            ..Default::default()
        });
        let dpi = GetDpiForSystem().max(96);
        let px = |dip: i32| (dip * dpi as i32 + 48) / 96;
        let style = WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        let mut r = RECT {
            right: px(468),
            bottom: px(370),
            ..Default::default()
        };
        AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE::default(), dpi)?;
        let mut area = RECT::default();
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut area as *mut RECT).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS::default(),
        )?;
        let (width, height) = (r.right - r.left, r.bottom - r.top);
        let h = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Coda-Omni  ·  插件登录"),
            style,
            area.left + (area.right - area.left - width).max(0) / 2,
            area.top + (area.bottom - area.top - height).max(0) / 2,
            width,
            height,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let font = CreateFontW(
            -px(14),
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Microsoft YaHei UI"),
        );
        let host = Host(h, font);
        let child = |cls: PCWSTR,
                     title: &str,
                     id: i32,
                     style: WINDOW_STYLE,
                     pos: [i32; 4]|
         -> WinResult<HWND> {
            let [x, y, w, hgt] = pos.map(px);
            let c = CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                cls,
                &HSTRING::from(title),
                WS_CHILD | WS_VISIBLE | style,
                x,
                y,
                w,
                hgt,
                Some(h),
                Some(HMENU(id as usize as *mut _)),
                Some(instance.into()),
                None,
            )?;
            SendMessageW(c, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
            Ok(c)
        };
        let label = |s: &str, pos| child(w!("STATIC"), s, 0, WINDOW_STYLE(0x80), pos);
        let edit = |pwd: bool, limit: usize, pos| -> WinResult<HWND> {
            let e = child(
                w!("EDIT"),
                "",
                0,
                WS_TABSTOP
                    | WS_BORDER
                    | WINDOW_STYLE((ES_AUTOHSCROLL | if pwd { ES_PASSWORD } else { 0 }) as u32),
                pos,
            )?;
            SendMessageW(e, EM_SETLIMITTEXT, Some(WPARAM(limit)), None);
            Ok(e)
        };
        label(name, [22, 17, 424, 23])?;
        label(identity, [22, 42, 424, 23])?;
        label("登录方式", [22, 84, 81, 24])?;
        let modes = child(
            w!("COMBOBOX"),
            "",
            SELECT,
            WS_TABSTOP | WS_VSCROLL | WINDOW_STYLE(CBS_DROPDOWNLIST as u32),
            [107, 79, 338, 256],
        )?;
        for method in methods {
            let label = HSTRING::from(method.label());
            SendMessageW(
                modes,
                CB_ADDSTRING,
                None,
                Some(LPARAM(label.as_ptr() as isize)),
            );
        }
        SendMessageW(modes, CB_SETCURSEL, Some(WPARAM(0)), None);
        let account_label = label("账号", [22, 130, 79, 24])?;
        let country = edit(false, 5, [107, 124, 53, 29])?;
        let account = edit(false, 256, [169, 124, 276, 29])?;
        let secret_label = label("密码", [22, 175, 79, 24])?;
        let secret = edit(true, 65536, [107, 169, 338, 29])?;
        let sms = child(
            w!("BUTTON"),
            "获取验证码",
            SEND,
            WS_TABSTOP,
            [317, 212, 128, 31],
        )?;
        let explanation = label("", [22, 216, 287, 61])?;
        let status = label("", [22, 279, 423, 26])?;
        child(
            w!("BUTTON"),
            "取消",
            CANCEL,
            WS_TABSTOP,
            [213, 317, 105, 32],
        )?;
        let confirm = child(
            w!("BUTTON"),
            "继续",
            SUBMIT,
            WS_TABSTOP | WINDOW_STYLE(BS_DEFPUSHBUTTON as u32),
            [328, 317, 117, 32],
        )?;
        Ok(Self {
            host,
            modes,
            account,
            account_label,
            country,
            secret,
            secret_label,
            sms,
            explanation,
            status,
            confirm,
        })
    }

    unsafe fn clear(&self) {
        set(self.secret, "");
        SendMessageW(self.secret, EM_EMPTYUNDOBUFFER, None, None);
    }

    unsafe fn setup(&self, m: &Method) {
        self.clear();
        let sms = *m == Method::Sms;
        let account = matches!(m, Method::Sms | Method::Password);
        let input = account || *m == Method::Manual;
        for h in [self.account, self.country, self.account_label] {
            show(h, account);
        }
        for h in [self.secret, self.secret_label] {
            show(h, input);
        }
        show(self.sms, sms);
        set(self.status, "");
        set(self.country, "86");
        let _ = EnableWindow(self.country, !sms);
        set(self.account_label, if sms { "手机号" } else { "账号" });
        set(
            self.secret_label,
            match m {
                Method::Sms => "验证码",
                Method::Password => "密码",
                _ => "凭据",
            },
        );
        let (hint, button) = match m {
            Method::Web => ("请在独立授权页中完成登录。", "打开授权页"),
            Method::Qr(..) => ("请在对应应用中扫码确认。", "显示二维码"),
            Method::Sms => ("验证码由所选插件发送。仅向可信插件提交资料。", "验证并登录"),
            Method::Password => (
                "区号和账号请分别填写。所选插件将收到你的密码，仅向可信插件提交。",
                "登录",
            ),
            Method::Manual => (
                "仅填写该插件支持的授权凭据。请勿填写账号密码，凭据将交给所选插件。",
                "验证凭据",
            ),
        };
        set(self.explanation, hint);
        set(self.confirm, button);
    }

    unsafe fn busy(&self, m: &Method, loading: bool) {
        for h in [self.modes, self.account, self.secret, self.confirm] {
            let _ = EnableWindow(h, !loading);
        }
        let _ = EnableWindow(self.country, !loading && *m != Method::Sms);
    }

    unsafe fn action(&self) -> Result<i32> {
        let h = self.host.0;
        let mut msg = MSG::default();
        for _ in 0..48 {
            let action = SetWindowLongPtrW(h, GWLP_USERDATA, 0) as i32;
            if action != 0 {
                return Ok(action);
            }
            if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                break;
            }
            if msg.message == WM_QUIT {
                return Err(CLOSED);
            }
            if msg.message == WM_KEYDOWN
                && !crate::platform::composing(msg.hwnd)
                && SendMessageW(self.modes, CB_GETDROPPEDSTATE, None, None).0 == 0
            {
                if msg.wParam.0 == VK_ESCAPE.0 as usize {
                    return Ok(CANCEL);
                }
                if msg.wParam.0 == VK_RETURN.0 as usize {
                    return Ok(match GetDlgCtrlID(GetFocus()) {
                        SEND => SEND,
                        CANCEL => CANCEL,
                        _ => SUBMIT,
                    });
                }
            }
            if !IsDialogMessageW(h, &msg).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Ok(0)
    }

    unsafe fn run(
        &self,
        methods: &[Method],
        active: impl Fn() -> bool,
        send: mpsc::SyncSender<Input>,
        recv: mpsc::Receiver<Result<()>>,
    ) -> Result<Choice> {
        let mut selected = methods.first().ok_or(FAILED)?;
        self.setup(selected);
        let _ = ShowWindow(self.host.0, SW_SHOWNORMAL);
        let _ = SetFocus(Some(self.modes));
        let mut pending = None;
        let mut cooldown = None::<Instant>;
        let mut last = None;
        while active() && IsWindow(Some(self.host.0)).as_bool() {
            if let Some(sms) = pending {
                match recv.try_recv() {
                    Ok(reply) => {
                        self.busy(selected, false);
                        pending = None;
                        match reply {
                            Ok(()) if sms => {
                                cooldown = Some(Instant::now());
                                set(self.status, "验证码已发送，请在上方填写");
                                let _ = SetFocus(Some(self.secret));
                            }
                            Ok(()) => return Ok(Choice::Done),
                            Err(err) => set(self.status, err),
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => (),
                    _ => return Err(FAILED),
                }
            }
            let seconds = cooldown.map_or(0, |at| 60u64.saturating_sub(at.elapsed().as_secs()));
            let clickable = pending.is_none() && seconds == 0;
            if last != Some((seconds, clickable)) {
                last = Some((seconds, clickable));
                let _ = EnableWindow(self.sms, clickable);
                let title = if seconds == 0 {
                    "获取验证码".into()
                } else {
                    format!("{seconds}s 后重发")
                };
                set(self.sms, &title);
            }
            let action = self.action()?;
            if pending.is_some() {
                if action == CANCEL {
                    set(self.status, "请求已提交，正在等待插件确认…");
                }
            } else if action == CANCEL {
                return Err(CLOSED);
            } else if action == SELECT {
                let idx = SendMessageW(self.modes, CB_GETCURSEL, None, None).0 as usize;
                selected = methods.get(idx).ok_or(FAILED)?;
                self.setup(selected);
            } else if action == SUBMIT || (action == SEND && clickable && *selected == Method::Sms)
            {
                match selected {
                    Method::Web => return Ok(Choice::Web),
                    Method::Qr(channel, _) => return Ok(Choice::Qr(channel.clone())),
                    _ => (),
                }
                let mut input = Input {
                    method: selected.clone(),
                    send_sms: action == SEND,
                    account: text(self.account),
                    secret: if action == SEND {
                        String::new()
                    } else {
                        text(self.secret)
                    },
                    country: text(self.country),
                };
                if let Err(e) = input.validate() {
                    set(self.status, e);
                } else {
                    self.clear();
                    self.busy(selected, true);
                    set(
                        self.status,
                        if input.send_sms {
                            "正在发送验证码…"
                        } else {
                            "正在验证…"
                        },
                    );
                    pending = Some(input.send_sms);
                    send.try_send(input).map_err(|_| FAILED)?;
                }
            }
            thread::sleep(Duration::from_millis(16));
        }
        Err(CLOSED)
    }
}

pub(crate) fn choose(
    name: &str,
    identity: &str,
    methods: &[Method],
    active: impl Fn() -> bool,
    submit: impl Fn(Input) -> Result<()> + Send,
) -> Result<Choice> {
    match methods {
        [Method::Web] => return Ok(Choice::Web),
        [Method::Qr(channel, _)] => return Ok(Choice::Qr(channel.clone())),
        [] => return Err("插件未提供可用的授权方式"),
        _ => (),
    }
    let form = unsafe { Form::new(name, identity, methods) }.map_err(|_| FAILED)?;
    thread::scope(|scope| {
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
        unsafe { form.run(methods, active, send, recv) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_signin_controls_are_masked_and_cleared() {
        unsafe {
            let modes = [
                Method::Qr("one".into(), "通道一".into()),
                Method::Sms,
                Method::Password,
                Method::Manual,
            ];
            let f = Form::new("本地模拟插件", "demo", &modes).unwrap();
            assert!(!IsWindowVisible(f.host.0).as_bool());
            assert_eq!(SendMessageW(f.modes, CB_GETCOUNT, None, None).0, 4);
            f.setup(&modes[2]);
            assert_ne!(GetWindowLongW(f.secret, GWL_STYLE) & ES_PASSWORD, 0);
            set(f.secret, "测试占位字符");
            f.setup(&modes[3]);
            assert!(text(f.secret).is_empty());
            SendMessageW(f.host.0, WM_CLOSE, None, None);
            assert_eq!(f.action().unwrap(), CANCEL);
        }
    }
}
