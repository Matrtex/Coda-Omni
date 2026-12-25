// 设置原生向导的标题、应用图标和系统配色，布局与 DPI 缩放由对话框管理器负责。
use super::{BROWSE, HEADING, LOCATION, LOGO, SUBTITLE};
use std::{cell::Cell, mem::size_of};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::LoadIconWithScaleDown, HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::GetFocus, WindowsAndMessaging::*,
        },
    },
};

#[derive(Default)]
pub(super) struct Appearance {
    heading: Cell<HFONT>,
    logo: Cell<HICON>,
}

impl Drop for Appearance {
    fn drop(&mut self) {
        unsafe {
            if !self.heading.get().is_invalid() {
                let _ = DeleteObject(self.heading.get().into());
            }
            if !self.logo.get().is_invalid() {
                let _ = DestroyIcon(self.logo.get());
            }
        }
    }
}

impl Appearance {
    pub(super) unsafe fn refresh(&self, win: HWND) {
        let dpi = GetDpiForWindow(win) as i32;
        let mut logo_size = (48 * dpi + 48) / 96;
        let base = SendMessageW(win, WM_GETFONT, None, None);
        let mut info = LOGFONTW::default();
        if GetObjectW(
            HGDIOBJ(base.0 as _),
            size_of::<LOGFONTW>() as i32,
            Some((&mut info as *mut LOGFONTW).cast()),
        ) != 0
        {
            // 对话框字体也可能独立于显示缩放放大。
            logo_size = logo_size.max(info.lfHeight.abs() * 4);
            info.lfWeight = FW_SEMIBOLD.0 as i32;
            info.lfHeight = info.lfHeight * 5 / 3;
            let font = CreateFontIndirectW(&info);
            if !font.is_invalid() {
                SendDlgItemMessageW(win, HEADING, WM_SETFONT, WPARAM(font.0 as _), LPARAM(1));
                let previous = self.heading.replace(font);
                if !previous.is_invalid() {
                    let _ = DeleteObject(previous.into());
                }
            }
        }

        let Ok(module) = GetModuleHandleW(None) else {
            return;
        };
        let resource = PCWSTR(1 as _);
        for (kind, size) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
            let size = (size * dpi + 48) / 96;
            if let Ok(icon) = LoadImageW(
                Some(module.into()),
                resource,
                IMAGE_ICON,
                size,
                size,
                LR_SHARED,
            ) {
                SendMessageW(
                    win,
                    WM_SETICON,
                    Some(WPARAM(kind as _)),
                    Some(LPARAM(icon.0 as _)),
                );
            }
        }
        if let Ok(icon) = LoadIconWithScaleDown(Some(module.into()), resource, logo_size, logo_size)
        {
            SendDlgItemMessageW(
                win,
                LOGO,
                STM_SETIMAGE,
                WPARAM(IMAGE_ICON.0 as _),
                LPARAM(icon.0 as _),
            );
            let previous = self.logo.replace(icon);
            if !previous.is_invalid() {
                let _ = DestroyIcon(previous);
            }
        }
    }
}

unsafe fn bounds(win: HWND, id: i32) -> windows::core::Result<RECT> {
    let mut rect = RECT::default();
    GetWindowRect(GetDlgItem(Some(win), id)?, &mut rect)?;
    let mut origin = POINT {
        x: rect.left,
        y: rect.top,
    };
    let _ = ScreenToClient(win, &mut origin);
    let (x, y) = (origin.x - rect.left, origin.y - rect.top);
    let _ = OffsetRect(&mut rect, x, y);
    Ok(rect)
}

unsafe fn inset(win: HWND) -> i32 {
    (3 * GetDpiForWindow(win) as i32 + 48) / 96
}

unsafe fn location_frame(win: HWND) -> windows::core::Result<RECT> {
    let mut area = bounds(win, LOCATION)?;
    let inset = inset(win);
    let _ = InflateRect(&mut area, inset, inset);
    Ok(area)
}

pub(super) unsafe fn invalidate_location(win: HWND) {
    if let Ok(area) = location_frame(win) {
        let _ = InvalidateRect(Some(win), Some(&area), true);
    }
}

pub(super) unsafe fn expand_location(win: HWND) {
    if let (Ok(edit), Ok(path), Ok(button)) = (
        GetDlgItem(Some(win), LOCATION),
        bounds(win, LOCATION),
        bounds(win, BROWSE),
    ) {
        let _ = SetWindowPos(
            edit,
            None,
            0,
            0,
            button.right - path.left - inset(win),
            path.bottom - path.top,
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

pub(super) unsafe fn background(win: HWND, wp: WPARAM) {
    let dc = HDC(wp.0 as _);
    let mut area = RECT::default();
    let _ = GetClientRect(win, &mut area);
    FillRect(dc, &area, GetSysColorBrush(COLOR_WINDOW));
    if let Ok(frame) = location_frame(win) {
        let color = if GetDlgCtrlID(GetFocus()) == LOCATION {
            COLOR_HIGHLIGHT
        } else {
            COLOR_3DSHADOW
        };
        FrameRect(dc, &frame, GetSysColorBrush(color));
    }
    if let Ok(button) = bounds(win, IDOK.0) {
        area.top = button.top - (area.bottom - button.bottom);
        FillRect(dc, &area, GetSysColorBrush(COLOR_BTNFACE));
        area.bottom = area.top + 1;
        FillRect(dc, &area, GetSysColorBrush(COLOR_3DLIGHT));
    }
}

pub(super) unsafe fn control_brush(wp: WPARAM, lp: LPARAM) -> isize {
    let id = GetDlgCtrlID(HWND(lp.0 as _));
    let dc = HDC(wp.0 as _);
    let mut fg = GetSysColor(COLOR_WINDOWTEXT);
    let bg = GetSysColor(COLOR_WINDOW);
    if id == SUBTITLE && fg == 0 && bg == 0xffffff {
        fg = 0x595959;
    }
    SetTextColor(dc, COLORREF(fg));
    SetBkColor(dc, COLORREF(bg));
    GetSysColorBrush(COLOR_WINDOW).0 as _
}
