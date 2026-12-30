// 依据插件授权方式构建控件和内容尺寸，坐标统一使用与主程序相同的 DIP 与 10 DIP 外阴影留白。
use super::*;
use crate::window_rect::SHADOW_MARGIN;

pub(super) const WIDTH: i32 = 440;
pub(super) const INSET: i32 = SHADOW_MARGIN as i32;
pub(super) const ROW: i32 = 48;
pub(super) const LABEL: i32 = 200;
pub(super) const NOTICE: i32 = 204;
pub(super) const PREFIX: i32 = 205;
pub(super) const PASSWORD_WARNING: i32 = 206;
const SS_OWNERDRAW: u32 = 13;
const BODY: i32 = 100;
pub(super) const MARGIN: i32 = 24;
pub(super) const INNER: i32 = WIDTH - MARGIN * 2;
pub(super) const CLOSE_RECT: [i32; 4] = [WIDTH - MARGIN - 30, 17, 30, 30];

#[derive(Clone)]
pub(super) struct Control {
    pub id: i32,
    pub label: String,
    pub area: [i32; 4],
}

impl Control {
    pub fn edit(&self) -> bool {
        matches!(self.id, COUNTRY | ACCOUNT | SECRET)
    }

    pub unsafe fn create(&self, parent: HWND, layered: bool) -> WinResult<()> {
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
            SUBMIT | CANCEL | SEND | PASTE | OPEN_WEB | CLOSE_BTN => {
                (w!("BUTTON"), WS_TABSTOP | WINDOW_STYLE(BS_OWNERDRAW as u32))
            }
            _ => (w!("STATIC"), WINDOW_STYLE(SS_OWNERDRAW)),
        };
        let ex = if layered {
            WS_EX_LAYERED
        } else {
            WINDOW_EX_STYLE::default()
        };
        let child = CreateWindowExW(
            ex,
            class,
            &HSTRING::from(&self.label),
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
        if layered {
            let _ = SetLayeredWindowAttributes(child, COLORREF(0), 255, LWA_ALPHA);
        }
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
    pub hint: String,
    pub notice_tall: bool,
    pub password_mode: PasswordAccountMode,
    pub blocked_notice: String,
}

impl Layout {
    pub fn is_blocked(&self) -> bool {
        !self.blocked_notice.is_empty()
    }

    pub fn new(method: &Method, count: usize, manual: &ManualOptions) -> Self {
        let mut controls = vec![];
        let mut add = |id, label: String, area| controls.push(Control { id, label, area });
        add(CLOSE_BTN, String::new(), CLOSE_RECT);
        let mut y = BODY;
        let password_mode = if *method == Method::Password {
            manual.password_mode
        } else {
            PasswordAccountMode::Phone
        };
        let blocked_notice = if *method == Method::Password {
            manual.native_addon_notice.trim().to_owned()
        } else {
            String::new()
        };
        let (title, icon, confirm, default_hint) = match method {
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
        let hint = if *method == Method::Manual && !manual.hint.trim().is_empty() {
            manual.hint.trim().to_owned()
        } else if !blocked_notice.is_empty() {
            blocked_notice.clone()
        } else {
            default_hint.to_owned()
        };
        if matches!(method, Method::Account(..)) {
            let height = count.clamp(1, 4) as i32 * ROW;
            add(LABEL, "选择本机账号".into(), [MARGIN, y, INNER, 20]);
            add(LIST, String::new(), [MARGIN, y + 24, INNER, height]);
            y += height + 24;
        } else {
            let sms = *method == Method::Sms;
            if *method != Method::Manual {
                let show_country = sms || password_mode.shows_country_code();
                if show_country {
                    add(LABEL, "区号".into(), [MARGIN, y, 80, 20]);
                    add(
                        if sms { PREFIX } else { COUNTRY },
                        "+86".into(),
                        [MARGIN, y + 26, 80, 42],
                    );
                    add(
                        LABEL + 1,
                        if sms {
                            "手机号"
                        } else {
                            password_mode.account_label()
                        }
                        .into(),
                        [116, y, INNER - 92, 20],
                    );
                    add(ACCOUNT, String::new(), [116, y + 26, INNER - 92, 42]);
                } else {
                    add(
                        LABEL + 1,
                        password_mode.account_label().into(),
                        [MARGIN, y, INNER, 20],
                    );
                    add(ACCOUNT, String::new(), [MARGIN, y + 26, INNER, 42]);
                }
                y += 84;
            } else if !manual.web_url.is_empty() && !manual.web_host.is_empty() {
                add(
                    OPEN_WEB,
                    format!("打开 {}", manual.web_host),
                    [MARGIN, y, INNER, 38],
                );
                y += 52;
            }
            let (caption, extra) = match method {
                Method::Sms => ("短信验证码（4 至 6 位）".into(), Some((SEND, "获取验证码"))),
                Method::Manual => (
                    if manual.token_label.trim().is_empty() {
                        "会话凭据".into()
                    } else {
                        manual.token_label.trim().to_owned()
                    },
                    Some((PASTE, "粘贴凭据")),
                ),
                _ => ("密码".into(), None),
            };
            add(LABEL + 2, caption, [MARGIN, y, INNER, 20]);
            let width = if extra.is_some() { INNER - 124 } else { INNER };
            add(SECRET, String::new(), [MARGIN, y + 26, width, 42]);
            if let Some((id, name)) = extra {
                add(id, name.into(), [MARGIN + width + 12, y + 26, 112, 42]);
            }
            y += 68;
        }
        let notice_tall = hint.chars().count() > 26;
        // 在原有两行提示区内独立保留密码警告。错误与等待消息只能替换第一行。
        let protected = *method == Method::Manual && !manual.password_warning.is_empty();
        let notice_h = if notice_tall || protected { 38 } else { 24 };
        let status_h = if protected { notice_h / 2 } else { notice_h };
        add(NOTICE, hint.clone(), [MARGIN, y + 12, INNER, status_h]);
        if protected {
            add(
                PASSWORD_WARNING,
                manual.password_warning.clone(),
                [MARGIN, y + 12 + status_h, INNER, notice_h - status_h],
            );
        }
        let btn_y = y + notice_h + 26;
        let cancel_label = if blocked_notice.is_empty() {
            "取消"
        } else {
            "关闭"
        };
        add(CANCEL, cancel_label.into(), [MARGIN, btn_y, 124, 42]);
        add(
            SUBMIT,
            confirm.into(),
            [MARGIN + 136, btn_y, INNER - 136, 42],
        );
        Self {
            title,
            icon,
            controls,
            height: btn_y + 66,
            hint,
            notice_tall,
            password_mode,
            blocked_notice,
        }
    }
}

pub(crate) fn px(dip: i32, dpi: u32) -> i32 {
    (dip * dpi as i32 + 48) / 96
}

pub(crate) fn centered_origin(anchor: RECT, work: RECT, w: i32, h: i32) -> (i32, i32) {
    // 严格按父主窗口物理矩形几何中心水平和垂直居中，仅在超出当前显示器工作区时做边界钳制。
    let ideal_x = anchor.left + (anchor.right - anchor.left - w) / 2;
    let ideal_y = anchor.top + (anchor.bottom - anchor.top - h) / 2;
    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);
    (ideal_x.clamp(work.left, max_x), ideal_y.clamp(work.top, max_y))
}

unsafe fn monitor_work_and_dpi(monitor: HMONITOR) -> WinResult<(RECT, u32)> {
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

pub(crate) unsafe fn work_area_for_rect(bounds: RECT) -> Option<RECT> {
    let monitor = MonitorFromRect(&bounds, MONITOR_DEFAULTTONEAREST);
    monitor_work_and_dpi(monitor).ok().map(|(work, _)| work)
}

pub(crate) unsafe fn anchor_work_area() -> WinResult<(RECT, RECT, u32)> {
    if let Some(main) = crate::window_loop::main_hwnd() {
        if IsWindowVisible(main).as_bool() && !IsIconic(main).as_bool() {
            let mut parent = RECT::default();
            if GetWindowRect(main, &mut parent).is_ok()
                && parent.right > parent.left
                && parent.bottom > parent.top
            {
                let monitor = MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST);
                let (work, dpi) = monitor_work_and_dpi(monitor)?;
                return Ok((parent, work, dpi));
            }
        }
    }
    let (work, dpi) = work_area()?;
    Ok((work, work, dpi))
}

pub(crate) unsafe fn work_area() -> WinResult<(RECT, u32)> {
    let mut point = POINT::default();
    GetCursorPos(&mut point)?;
    let monitor = MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST);
    monitor_work_and_dpi(monitor)
}

impl View {
    pub(super) fn inset(&self) -> i32 {
        if self.framed.get() {
            INSET
        } else {
            0
        }
    }

    pub(super) fn total_height(&self) -> i32 {
        self.layout.height + self.tf_panel.borrow().extra_height
    }

    pub(super) fn effective_area(&self, c: &Control) -> Option<[i32; 4]> {
        if self.country_hidden.get() && self.layout.password_mode == PasswordAccountMode::Phone {
            if c.id == COUNTRY || c.id == LABEL {
                return None;
            }
            if c.id == ACCOUNT || c.id == LABEL + 1 {
                return Some([MARGIN, c.area[1], INNER, c.area[3]]);
            }
        }
        let mut area = c.area;
        if matches!(c.id, NOTICE | PASSWORD_WARNING | CANCEL | SUBMIT) {
            area[1] += self.tf_panel.borrow().extra_height;
        }
        Some(area)
    }

    unsafe fn place_control(&self, hwnd: HWND, c: &Control, dpi: u32, line_h: i32, font: Option<HFONT>) {
        let Ok(child) = GetDlgItem(Some(hwnd), c.id) else {
            return;
        };
        let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED;
        let Some(area) = self.effective_area(c) else {
            let _ = ShowWindow(child, SW_HIDE);
            return;
        };
        let off = px(self.inset(), dpi);
        let [mut x, mut y, mut w, mut h] = area.map(|d| px(d, dpi));
        x += off;
        y += off;
        if c.edit() {
            x += px(12, dpi);
            w -= px(24, dpi);
            y += (h - line_h) / 2;
            h = line_h;
        }
        if let Some(f) = font {
            SendMessageW(child, WM_SETFONT, Some(WPARAM(f.0 as usize)), None);
        }
        if c.id == LIST {
            let row = px(ROW, dpi);
            h = row * (area[3] / ROW);
            SendMessageW(child, LB_SETITEMHEIGHT, None, Some(LPARAM(row as isize)));
        }
        let _ = ShowWindow(child, SW_SHOW);
        let _ = SetWindowPos(child, None, x, y, w, h, flags);
        if self.framed.get() {
            let _ = SetLayeredWindowAttributes(child, COLORREF(0), 255, LWA_ALPHA);
        }
        let _ = InvalidateRect(Some(child), None, false);
    }

    pub(super) unsafe fn sync_country_visibility(&self, hwnd: HWND) {
        if self.layout.password_mode != PasswordAccountMode::Phone
            || GetDlgItem(Some(hwnd), COUNTRY).is_err()
        {
            return;
        }
        let Ok(account) = GetDlgItem(Some(hwnd), ACCOUNT) else {
            return;
        };
        let want_hidden = text(account).contains('@');
        if want_hidden == self.country_hidden.get() {
            return;
        }
        self.country_hidden.set(want_hidden);
        if let Ok(lbl) = GetDlgItem(Some(hwnd), LABEL + 1) {
            set(
                lbl,
                if want_hidden {
                    "邮箱"
                } else {
                    self.layout.password_mode.account_label()
                },
            );
        }
        let dpi = self.dpi.get().max(96);
        let line_h = self.line_h.get().max(px(18, dpi));
        for c in &self.layout.controls {
            if matches!(c.id, LABEL | COUNTRY | ACCOUNT) || c.id == LABEL + 1 {
                self.place_control(hwnd, c, dpi, line_h, None);
            }
        }
        self.repaint_chrome(hwnd);
        self.redraw_children(hwnd);
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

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
        let off = px(self.inset(), dpi);
        let info = TTTOOLINFOW {
            // 未激活新版公共控件的进程要求 v2 结构长度。
            cbSize: std::mem::offset_of!(TTTOOLINFOW, lpReserved) as u32,
            hwnd,
            uId: 1,
            uFlags: TTF_SUBCLASS,
            rect: RECT {
                left: off,
                top: off,
                right: off + px(WIDTH - 56, dpi),
                bottom: off + px(84, dpi),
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
        let inset = self.inset();
        let w = px(WIDTH + inset * 2);
        let h = px(self.total_height() + inset * 2);
        let (x, y) = if center {
            let work = work_area_for_rect(anchor).unwrap_or(anchor);
            centered_origin(anchor, work, w, h)
        } else {
            (anchor.left, anchor.top)
        };
        self.dpi.set(dpi);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        SetWindowPos(hwnd, None, x, y, w, h, flags)?;
        if self.framed.get() {
            // 必须先销毁旧 DirectComposition 目标再重建，防止 CreateTargetForHwnd 报 WINDOW_ALREADY_COMPOSED。
            *self.chrome.borrow_mut() = None;
            match chrome::ChromeSurface::new(hwnd, w.max(1) as u32, h.max(1) as u32, dpi) {
                Ok(surface) => *self.chrome.borrow_mut() = Some(surface),
                // 运行期 DPI 变更无法移除已创建窗口的 WS_EX_NOREDIRECTIONBITMAP，直接返回错误让调用方安全关闭。
                Err(err) if !center => return Err(err),
                // 首次创建失败时留空 chrome，由 Form::new 销毁后重建非分层普通窗口。
                Err(_) => return Ok(()),
            }
        }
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
        let line_h = (metrics.tmHeight + 1).max(px(18));
        self.line_h.set(line_h);
        for c in &self.layout.controls {
            self.place_control(hwnd, c, dpi, line_h, Some(font));
        }
        self.place_tf_slots(hwnd, dpi, Some(font));
        if !previous.is_invalid() {
            let _ = DeleteObject(previous.into());
        }
        let _ = self.identity_tip(hwnd, dpi);
        self.repaint_chrome(hwnd);
        if IsWindowVisible(hwnd).as_bool() {
            self.redraw_children(hwnd);
        }
        let _ = InvalidateRect(Some(hwnd), None, false);
        Ok(())
    }

    /// 显式同步重绘全部子控件，避免 WS_EX_NOREDIRECTIONBITMAP 父窗下 WS_EX_LAYERED 子控件首帧空白等待悬停。
    pub(super) unsafe fn redraw_children(&self, hwnd: HWND) {
        for c in &self.layout.controls {
            if let Ok(child) = GetDlgItem(Some(hwnd), c.id) {
                if self.framed.get() {
                    let _ = SetLayeredWindowAttributes(child, COLORREF(0), 255, LWA_ALPHA);
                }
                let _ = RedrawWindow(
                    Some(child),
                    None,
                    None,
                    RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_UPDATENOW,
                );
            }
        }
        for slot in &self.tf_panel.borrow().slots {
            if let Ok(child) = GetDlgItem(Some(hwnd), slot.id) {
                if self.framed.get() {
                    let _ = SetLayeredWindowAttributes(child, COLORREF(0), 255, LWA_ALPHA);
                }
                let _ = RedrawWindow(
                    Some(child),
                    None,
                    None,
                    RDW_INVALIDATE | RDW_ERASE | RDW_FRAME | RDW_UPDATENOW,
                );
            }
        }
    }

    pub(super) unsafe fn handle_draw_item(&self, item: &DRAWITEMSTRUCT) {
        let res = self.draw_item(item);
        #[cfg(test)]
        self.drawn.borrow_mut().push((
            item.CtlID as i32,
            res.is_ok(),
            item.rcItem.right - item.rcItem.left,
            item.rcItem.bottom - item.rcItem.top,
        ));
        let _ = res;
    }
}
