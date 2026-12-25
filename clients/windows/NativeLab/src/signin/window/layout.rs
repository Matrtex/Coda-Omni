// 依据插件授权方式构建控件和内容尺寸，坐标统一使用与主程序相同的 DIP。
use super::*;

pub(super) const WIDTH: i32 = 440;
pub(super) const ROW: i32 = 48;
pub(super) const LABEL: i32 = 200;
pub(super) const NOTICE: i32 = 204;
pub(super) const PREFIX: i32 = 205;
const SS_OWNERDRAW: u32 = 13;
const BODY: i32 = 100;
const MARGIN: i32 = 24;
const INNER: i32 = WIDTH - MARGIN * 2;

#[derive(Clone, Copy)]
pub(super) struct Control {
    pub id: i32,
    pub label: &'static str,
    pub area: [i32; 4],
}

impl Control {
    pub fn edit(&self) -> bool {
        matches!(self.id, COUNTRY | ACCOUNT | SECRET)
    }

    pub unsafe fn create(&self, parent: HWND) -> WinResult<()> {
        let (class, style) = match self.id {
            COUNTRY | ACCOUNT | SECRET => {
                let mask = if self.id == SECRET { ES_PASSWORD } else { 0 };
                (
                    w!("EDIT"),
                    WS_TABSTOP | WINDOW_STYLE((ES_AUTOHSCROLL | mask) as u32),
                )
            }
            LIST => (
                w!("LISTBOX"),
                WS_TABSTOP
                    | WS_VSCROLL
                    | WINDOW_STYLE(
                        (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT | LBS_NOTIFY)
                            as u32,
                    ),
            ),
            SUBMIT | CANCEL | SEND | PASTE => {
                (w!("BUTTON"), WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32))
            }
            _ => (w!("STATIC"), WINDOW_STYLE(SS_OWNERDRAW)),
        };
        let child = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            &HSTRING::from(self.label),
            WS_CHILD | WS_VISIBLE | style,
            0,
            0,
            0,
            0,
            Some(parent),
            Some(HMENU(self.id as usize as *mut _)),
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?;
        if self.edit() {
            let limit = match self.id {
                COUNTRY => 5,
                ACCOUNT => 256,
                _ => 65536,
            };
            SendMessageW(child, EM_SETLIMITTEXT, Some(WPARAM(limit)), None);
            if self.id == SECRET {
                SendMessageW(child, EM_SETPASSWORDCHAR, Some(WPARAM('●' as usize)), None);
            }
        }
        Ok(())
    }
}

pub(super) struct Layout {
    pub title: &'static str,
    pub icon: &'static str,
    pub controls: Vec<Control>,
    pub height: i32,
    pub hint: &'static str,
}

impl Layout {
    pub fn new(method: &Method, count: usize) -> Self {
        let mut controls = vec![];
        let mut add = |id, label, area| controls.push(Control { id, label, area });
        let mut y = BODY;
        let (title, icon, confirm, hint) = match method {
            Method::Sms => (
                "短信验证",
                "comments",
                "验证并登录",
                "仅向你信任的插件提交手机号和验证码。",
            ),
            Method::Password => (
                "账号密码",
                "lock",
                "登录",
                "插件将收到你的账号和密码，请先核对来源。",
            ),
            Method::Manual => (
                "手动凭据",
                "lock",
                "验证凭据",
                "仅向可信插件提供自己的会话凭据，请勿输入密码。",
            ),
            _ => (
                "本机登录",
                "platforms",
                "确认登录",
                "请核对账号尾号，确认后将向此插件授权。",
            ),
        };
        if matches!(method, Method::Account(..)) {
            let height = count.clamp(1, 4) as i32 * ROW;
            add(LABEL, "选择本机账号", [MARGIN, y, INNER, 20]);
            add(LIST, "", [MARGIN, y + 24, INNER, height]);
            y += height + 24;
        } else {
            let sms = *method == Method::Sms;
            if *method != Method::Manual {
                add(LABEL, "区号", [MARGIN, y, 80, 20]);
                add(
                    if sms { PREFIX } else { COUNTRY },
                    "+86",
                    [MARGIN, y + 26, 80, 42],
                );
                add(
                    LABEL + 1,
                    if sms { "手机号" } else { "账号" },
                    [116, y, INNER - 92, 20],
                );
                add(ACCOUNT, "", [116, y + 26, INNER - 92, 42]);
                y += 84;
            }
            let (caption, extra) = match method {
                Method::Sms => ("短信验证码（4 至 6 位）", Some((SEND, "获取验证码"))),
                Method::Manual => ("会话凭据", Some((PASTE, "粘贴凭据"))),
                _ => ("密码", None),
            };
            add(LABEL + 2, caption, [MARGIN, y, INNER, 20]);
            let width = if extra.is_some() { INNER - 124 } else { INNER };
            add(SECRET, "", [MARGIN, y + 26, width, 42]);
            if let Some((id, name)) = extra {
                add(id, name, [MARGIN + width + 12, y + 26, 112, 42]);
            }
            y += 68;
        }
        add(NOTICE, hint, [MARGIN, y + 12, INNER, 24]);
        add(CANCEL, "取消", [MARGIN, y + 50, 124, 42]);
        add(SUBMIT, confirm, [MARGIN + 136, y + 50, INNER - 136, 42]);
        Self {
            title,
            icon,
            controls,
            height: y + 116,
            hint,
        }
    }
}

pub(super) fn px(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + 48) / 96
}

pub(super) unsafe fn work_area() -> WinResult<(RECT, u32)> {
    let mut point = POINT::default();
    GetCursorPos(&mut point)?;
    let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    GetMonitorInfoW(monitor, &mut info).ok()?;
    let (mut x, mut y) = (0, 0);
    if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_err() {
        x = GetDpiForSystem();
    }
    Ok((info.rcWork, x.max(96)))
}

impl View {
    unsafe fn identity_tip(&self, hwnd: HWND, dpi: u32) -> WinResult<()> {
        use windows::{core::PWSTR, Win32::UI::Controls::*};
        let mut tooltip = self.tooltip.get();
        let create = tooltip.is_invalid();
        if create {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_WIN95_CLASSES,
            })
            .ok()?;
            tooltip = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_NOACTIVATE,
                TOOLTIPS_CLASSW,
                None,
                WS_POPUP | WINDOW_STYLE(TTS_ALWAYSTIP | TTS_NOPREFIX),
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                Some(GetModuleHandleW(None)?.into()),
                None,
            )?;
            self.tooltip.set(tooltip);
        }
        let info = TTTOOLINFOW {
            // 未激活新版公共控件的进程要求 v2 结构长度。
            cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
            hwnd,
            uId: 1,
            uFlags: TTF_SUBCLASS,
            rect: RECT {
                right: px(WIDTH, dpi),
                bottom: px(84, dpi),
                ..Default::default()
            },
            lpszText: PWSTR(self.details.as_ptr().cast_mut()),
            ..Default::default()
        };
        SendMessageW(
            tooltip,
            TTM_SETMAXTIPWIDTH,
            None,
            Some(LPARAM(px(420, dpi) as isize)),
        );
        let message = if create {
            TTM_ADDTOOLW
        } else {
            TTM_NEWTOOLRECTW
        };
        SendMessageW(
            tooltip,
            message,
            None,
            Some(LPARAM(std::ptr::from_ref(&info) as isize)),
        );
        Ok(())
    }

    pub unsafe fn resize(&self, hwnd: HWND, dpi: u32, anchor: RECT, center: bool) -> WinResult<()> {
        let px = |d| px(d, dpi);
        let mut r = RECT {
            right: px(WIDTH),
            bottom: px(self.layout.height),
            ..Default::default()
        };
        AdjustWindowRectExForDpi(&mut r, STYLE, false, WINDOW_EX_STYLE::default(), dpi)?;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (mut x, mut y) = (anchor.left, anchor.top);
        if center {
            x += (anchor.right - x - w).max(0) / 2;
            y += (anchor.bottom - y - h).max(0) / 2;
        }
        self.dpi.set(dpi);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(hwnd, None, x, y, w, h, flags)?;
        let font = CreateFontW(
            -px(15),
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
        if font.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        let dc = GetDC(Some(hwnd));
        let old = SelectObject(dc, font.into());
        let mut metrics = TEXTMETRICW::default();
        let _ = GetTextMetricsW(dc, &mut metrics);
        SelectObject(dc, old);
        ReleaseDC(Some(hwnd), dc);
        let previous = self.font.replace(font);
        for c in &self.layout.controls {
            if let Ok(child) = GetDlgItem(Some(hwnd), c.id) {
                let [mut x, mut y, mut w, mut h] = c.area.map(px);
                if c.edit() {
                    x += px(12);
                    w -= px(24);
                    let line = (metrics.tmHeight + 1).max(px(18));
                    y += (h - line) / 2;
                    h = line;
                }
                SendMessageW(child, WM_SETFONT, Some(WPARAM(font.0 as usize)), None);
                if c.id == LIST {
                    let row = px(ROW);
                    h = row * (c.area[3] / ROW);
                    SendMessageW(child, LB_SETITEMHEIGHT, None, Some(LPARAM(row as isize)));
                }
                let _ = SetWindowPos(child, None, x, y, w, h, flags);
                let _ = InvalidateRect(Some(child), None, false);
            }
        }
        if !previous.is_invalid() {
            let _ = DeleteObject(previous.into());
        }
        let _ = self.identity_tip(hwnd, dpi);
        let _ = InvalidateRect(Some(hwnd), None, false);
        Ok(())
    }
}
