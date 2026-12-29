// 根据显示器可用范围放置窗口、计算圆角外框布局、DPI 命中测试与 DWM 外观属性。
use std::{ffi::c_void, sync::OnceLock};
use windows::{
    core::HRESULT,
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
        UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
};

pub const SHADOW_MARGIN: f32 = 10.0;
pub const CORNER_RADIUS: f32 = 24.0;
pub const RESIZE_GRIP: f32 = 7.0;
pub const RESIZE_OUTER_SLACK: f32 = 4.0;
const CAPTION_HEIGHT: f32 = 36.0;
const LOGO_CAPTION_HEIGHT: f32 = 48.0;
const SIDEBAR_WIDTH: f32 = 240.0;
const CAPTION_CONTROLS_RESERVE: f32 = 198.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameLayout {
    pub total_w_px: u32,
    pub total_h_px: u32,
    pub content_w_px: u32,
    pub content_h_px: u32,
    pub inset_px: u32,
    pub dpi: u32,
    pub inset_dip: f32,
    pub content_w_dip: f32,
    pub content_h_dip: f32,
    pub radius_dip: f32,
    pub framed: bool,
    pub maximized: bool,
}

impl FrameLayout {
    pub fn plain(width: u32, height: u32, dpi: u32) -> Self {
        Self::new(width, height, dpi, false, false)
    }

    pub fn new(total_w_px: u32, total_h_px: u32, dpi: u32, framed: bool, maximized: bool) -> Self {
        let dpi = dpi.max(1);
        let scale = dpi as f32 / 96.0;
        let inv = 96.0 / dpi as f32;
        let inset_px = if framed && !maximized {
            let max_inset = total_w_px.min(total_h_px).saturating_sub(1) / 2;
            ((SHADOW_MARGIN * scale).round() as u32).min(max_inset)
        } else {
            0
        };
        let content_w_px = total_w_px.saturating_sub(inset_px * 2).max(1);
        let content_h_px = total_h_px.saturating_sub(inset_px * 2).max(1);
        let radius_dip = if framed && !maximized {
            CORNER_RADIUS
        } else {
            0.0
        };
        Self {
            total_w_px,
            total_h_px,
            content_w_px,
            content_h_px,
            inset_px,
            dpi,
            inset_dip: inset_px as f32 * inv,
            content_w_dip: content_w_px as f32 * inv,
            content_h_dip: content_h_px as f32 * inv,
            radius_dip,
            framed,
            maximized,
        }
    }

    pub fn has_chrome(&self) -> bool {
        self.framed && !self.maximized && self.radius_dip > 0.05
    }
}

fn monitor_info(h: HMONITOR) -> Option<MONITORINFO> {
    let mut m = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(h, &mut m).as_bool().then_some(m) }
}

/// 查询窗口所在显示器的当前垂直刷新率（Hz）；查询失败时返回 0 以便回退原生单帧 VSync。
pub fn monitor_refresh_hz(hwnd: HWND) -> u32 {
    unsafe {
        let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if mon.is_invalid() {
            return 0;
        }
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        if !GetMonitorInfoW(mon, &mut info.monitorInfo as *mut _).as_bool() {
            return 0;
        }
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        if EnumDisplaySettingsW(
            windows::core::PCWSTR(info.szDevice.as_ptr()),
            ENUM_CURRENT_SETTINGS,
            &mut mode,
        )
        .as_bool()
            && mode.dmDisplayFrequency > 1
        {
            mode.dmDisplayFrequency
        } else {
            0
        }
    }
}

fn centered(r: RECT, dpi: i32) -> RECT {
    let w = (r.right - r.left).min(1300 * dpi / 96);
    let h = (r.bottom - r.top).min(840 * dpi / 96);
    let left = r.left + (r.right - r.left - w) / 2;
    let top = r.top + (r.bottom - r.top - h) / 2;
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}

fn ceil_dip(dip: i32, dpi: i32) -> i32 {
    (dip * dpi + 95) / 96
}

pub fn initial(dpi: i32) -> RECT {
    unsafe {
        let primary = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let work = monitor_info(primary)
            .map(|m| m.rcWork)
            .unwrap_or_else(|| RECT {
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
                ..Default::default()
            });
        centered(work, dpi)
    }
}

fn fit_to_work(r: RECT, work: RECT) -> RECT {
    let w = (r.right - r.left).clamp(1, (work.right - work.left).max(1));
    let h = (r.bottom - r.top).clamp(1, (work.bottom - work.top).max(1));
    let left = r.left.clamp(work.left, work.right - w);
    let top = r.top.clamp(work.top, work.bottom - h);
    RECT { left, top, right: left + w, bottom: top + h }
}

pub unsafe fn fit_to_monitor(r: RECT) -> RECT {
    monitor_info(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST))
        .map_or(r, |m| fit_to_work(r, m.rcWork))
}

// 手动放大时尽量保留当前窗口，只在放不下最小布局时扩大到工作区允许的尺寸。
pub unsafe fn make_room(hwnd: HWND, dpi: u32) {
    let Some((work, _)) = work_and_monitor(hwnd) else { return };
    let mut r = RECT::default();
    if GetWindowRect(hwnd, &mut r).is_err() { return; }
    let pad = 2 * (SHADOW_MARGIN * dpi as f32 / 96.).round() as i32;
    let min = |n| ceil_dip(n as i32, dpi as i32) + pad;
    let w = (r.right - r.left).max(min(crate::ui_scale::MIN_W));
    let h = (r.bottom - r.top).max(min(crate::ui_scale::MIN_H));
    let next = fit_to_work(RECT { right: r.left + w, bottom: r.top + h, ..r }, work);
    if next != r {
        let _ = SetWindowPos(hwnd, None, next.left, next.top, next.right - next.left,
            next.bottom - next.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

fn work_and_monitor(hwnd: HWND) -> Option<(RECT, RECT)> {
    let mon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let info = monitor_info(mon).or_else(|| {
        let primary = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
        monitor_info(primary)
    })?;
    Some((info.rcWork, info.rcMonitor))
}

fn maximized_limits_for(work: RECT, monitor: RECT, dpi: i32) -> (POINT, POINT, POINT) {
    let max_pos = POINT {
        x: work.left - monitor.left,
        y: work.top - monitor.top,
    };
    let max_size = POINT {
        x: (work.right - work.left).max(1),
        y: (work.bottom - work.top).max(1),
    };
    let min_track = POINT {
        x: ceil_dip(1000, dpi).min(max_size.x),
        y: ceil_dip(660, dpi).min(max_size.y),
    };
    (max_pos, max_size, min_track)
}

fn clamp_maximized_rect(work: RECT) -> (i32, i32, i32, i32) {
    (
        work.left,
        work.top,
        (work.right - work.left).max(1),
        (work.bottom - work.top).max(1),
    )
}

pub unsafe fn limits(hwnd: HWND, info: &mut MINMAXINFO) {
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let Some((work, monitor)) = work_and_monitor(hwnd) else {
        return;
    };
    let (pos, size, min_track) = maximized_limits_for(work, monitor, dpi);
    info.ptMaxPosition = pos;
    info.ptMaxSize = size;
    info.ptMinTrackSize = min_track;
}

/// 拦截系统对最大化无边框窗口越过工作区的尺寸提议，防止 WS_POPUP 覆盖任务栏触发全屏遮挡。
pub unsafe fn clamp_window_pos(hwnd: HWND, pos: &mut WINDOWPOS) {
    if !IsZoomed(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return;
    }
    if (pos.flags.0 & SWP_NOSIZE.0) != 0 && (pos.flags.0 & SWP_NOMOVE.0) != 0 {
        return;
    }
    let Some((work, _)) = work_and_monitor(hwnd) else {
        return;
    };
    let (x, y, cx, cy) = clamp_maximized_rect(work);
    pos.x = x;
    pos.y = y;
    pos.cx = cx;
    pos.cy = cy;
}

/// 无标题栏自定义窗口的非客户区裁剪：最大化时将客户区严格锁定在显示器工作区内，绝不越界覆盖任务栏。
pub unsafe fn nc_calc_size(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if wp.0 != 0 && IsZoomed(hwnd).as_bool() && !IsIconic(hwnd).as_bool() {
        if let Some((work, _)) = work_and_monitor(hwnd) {
            let params = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
            params.rgrc[0] = work;
        }
    }
    LRESULT(0)
}

// 对齐 DwmGlassHelper.HitTestResizeBorder：外扩 4 DIP 容差 + 内缩 7 DIP 八向缩放区，最大化时关闭缩放边框。
pub fn hit_test_local(pt_dip: (f32, f32), layout: FrameLayout, stage_or_panel: bool) -> u32 {
    let lx = pt_dip.0 - layout.inset_dip;
    let ly = pt_dip.1 - layout.inset_dip;
    let fw = layout.content_w_dip;
    let fh = layout.content_h_dip;

    if layout.framed && !layout.maximized {
        if lx < -RESIZE_OUTER_SLACK
            || ly < -RESIZE_OUTER_SLACK
            || lx > fw + RESIZE_OUTER_SLACK
            || ly > fh + RESIZE_OUTER_SLACK
        {
            return HTNOWHERE;
        }
        let left = lx <= RESIZE_GRIP;
        let right = lx >= fw - RESIZE_GRIP;
        let top = ly <= RESIZE_GRIP;
        let bottom = ly >= fh - RESIZE_GRIP;
        match (left, right, top, bottom) {
            (true, _, true, _) => return HTTOPLEFT,
            (_, true, true, _) => return HTTOPRIGHT,
            (true, _, _, true) => return HTBOTTOMLEFT,
            (_, true, _, true) => return HTBOTTOMRIGHT,
            (true, _, _, _) => return HTLEFT,
            (_, true, _, _) => return HTRIGHT,
            (_, _, true, _) => return HTTOP,
            (_, _, _, true) => return HTBOTTOM,
            _ => {}
        }
    }

    if !stage_or_panel {
        if (0.0..CAPTION_HEIGHT).contains(&ly)
            && lx > SIDEBAR_WIDTH
            && lx < fw - CAPTION_CONTROLS_RESERVE
        {
            return HTCAPTION;
        }
        // 侧栏左上角静态品牌 Logo 区自然作为顶部窗口拖动区，更新徽标等交互热点由 control_hit 自动抠除。
        if (0.0..LOGO_CAPTION_HEIGHT).contains(&ly) && (8.0..=SIDEBAR_WIDTH).contains(&lx) {
            return HTCAPTION;
        }
    }

    HTCLIENT
}

#[derive(Default, Clone, Copy)]
struct Caption {
    maximize: Option<crate::paint::Rect>,
    interactive: [Option<crate::paint::Rect>; 8],
    stage: bool,
}

thread_local! {
    static CAPTION: std::cell::Cell<Caption> = const {
        std::cell::Cell::new(Caption {
            maximize: None,
            interactive: [None; 8],
            stage: false,
        })
    };
}

pub fn remember_controls(m: &crate::model::Model) {
    use crate::{model::Action, shell::Cmd};
    let free = (m.shell.panel.is_none() || crate::stage::inline_panel(m).is_some())
        && m.shell.edit.is_none();
    let maximize = m
        .hotspots
        .iter()
        .rev()
        .find_map(|(r, a)| (free && matches!(a, Action::Do(Cmd::Maximize))).then_some(*r));
    let mut interactive = [None; 8];
    let mut count = 0usize;
    if free {
        for (r, a) in m.hotspots.iter().rev() {
            if count >= interactive.len() {
                break;
            }
            if r.top >= LOGO_CAPTION_HEIGHT || r.bottom <= 0.0 || r.right <= r.left {
                continue;
            }
            if matches!(
                a,
                Action::Pan
                    | Action::WallAlbum(_)
                    | Action::Do(Cmd::Block | Cmd::Maximize | Cmd::LyricArea)
            ) {
                continue;
            }
            interactive[count] = Some(*r);
            count += 1;
        }
    }
    CAPTION.set(Caption {
        maximize,
        interactive,
        stage: m.stage.open && free,
    });
}

fn control_hit(layout: FrameLayout, point: (f32, f32), blocked: bool, state: Caption) -> u32 {
    let kind = hit_test_local(point, layout, blocked);
    let (x, y) = (point.0 - layout.inset_dip, point.1 - layout.inset_dip);
    if kind == HTCAPTION
        && state
            .interactive
            .iter()
            .flatten()
            .any(|r| crate::paint::inside(*r, x, y))
    {
        return HTCLIENT;
    }
    if kind != HTCLIENT {
        return kind;
    }
    // 复用当帧控制簇真实位置，让系统接管最大化键的 Snap Layout 提示。
    if state
        .maximize
        .is_some_and(|r| crate::paint::inside(r, x, y))
    {
        return HTMAXBUTTON;
    }
    if state
        .interactive
        .iter()
        .flatten()
        .any(|r| crate::paint::inside(*r, x, y))
    {
        return HTCLIENT;
    }
    let width = layout.content_w_dip;
    if state.stage
        && (0.0..CAPTION_HEIGHT).contains(&y)
        && x > 76.
        && x < width - 130.
        && (x - width * 0.5).abs() > 50.
    {
        return HTCAPTION;
    }
    kind
}

pub unsafe fn hit(hwnd: HWND, lp: LPARAM, stage_or_panel: bool) -> LRESULT {
    let mut pt = POINT {
        x: lp.0 as i16 as i32,
        y: (lp.0 >> 16) as i16 as i32,
    };
    if !ScreenToClient(hwnd, &mut pt).as_bool() {
        return LRESULT(HTCLIENT as isize);
    }
    let mut r = RECT::default();
    if GetClientRect(hwnd, &mut r).is_err() || r.right <= 0 || r.bottom <= 0 {
        return LRESULT(HTCLIENT as isize);
    }
    let dpi = crate::ui_scale::current();
    let maximized = IsZoomed(hwnd).as_bool();
    let layout = FrameLayout::new(r.right as u32, r.bottom as u32, dpi, true, maximized);
    let inv = 96.0 / dpi as f32;
    let kind = control_hit(
        layout,
        (pt.x as f32 * inv, pt.y as f32 * inv),
        stage_or_panel,
        CAPTION.get(),
    );
    LRESULT(kind as isize)
}

type DwmSetAttrFn = unsafe extern "system" fn(HWND, u32, *const c_void, u32) -> HRESULT;

fn dwm_set_attr() -> Option<DwmSetAttrFn> {
    static FN: OnceLock<Option<DwmSetAttrFn>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let module: HMODULE = LoadLibraryW(windows::core::w!("dwmapi.dll")).ok()?;
        let proc = GetProcAddress(module, windows::core::s!("DwmSetWindowAttribute"))?;
        Some(std::mem::transmute::<
            unsafe extern "system" fn() -> isize,
            DwmSetAttrFn,
        >(proc))
    })
}

// 同步深浅外观属性；透明圆角窗口关闭 DWM 系统非客户区阴影与边框，标准模态窗显式启用统一圆角与主题边框。
pub unsafe fn apply_dwm_chrome(hwnd: HWND, dark_mode: bool, framed: bool) {
    let Some(set_attr) = dwm_set_attr() else {
        return;
    };
    let dark: i32 = i32::from(dark_mode);
    let _ = set_attr(hwnd, 20, std::ptr::from_ref(&dark).cast(), 4);
    if framed {
        let ncrp_disabled: u32 = 1; // DWMNCRP_DISABLED
        let do_not_round: u32 = 1; // DWMWCP_DONOTROUND
        let border_none: u32 = 0xFFFF_FFFE; // DWMWA_COLOR_NONE
        let _ = set_attr(hwnd, 2, std::ptr::from_ref(&ncrp_disabled).cast(), 4);
        let _ = set_attr(hwnd, 33, std::ptr::from_ref(&do_not_round).cast(), 4);
        let _ = set_attr(hwnd, 34, std::ptr::from_ref(&border_none).cast(), 4);
    } else {
        let round: u32 = 2; // DWMWCP_ROUND（Win11 系统级抗锯齿圆角，Win10 自动忽略）
        let (border, caption, text) = if dark_mode {
            (0x0034_3130_u32, 0x0018_1514_u32, 0x00F8_F5F4_u32)
        } else {
            (0x00E4_E2E0_u32, 0x00FB_FBFA_u32, 0x0018_1514_u32)
        };
        let _ = set_attr(hwnd, 33, std::ptr::from_ref(&round).cast(), 4);
        let _ = set_attr(hwnd, 34, std::ptr::from_ref(&border).cast(), 4);
        let _ = set_attr(hwnd, 35, std::ptr::from_ref(&caption).cast(), 4);
        let _ = set_attr(hwnd, 36, std::ptr::from_ref(&text).cast(), 4);
    }
}

#[cfg(test)]
#[path = "window_rect_tests.rs"]
mod tests;
