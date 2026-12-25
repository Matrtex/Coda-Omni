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
        let dpi = dpi.max(96);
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

pub unsafe fn limits(hwnd: HWND, info: &mut MINMAXINFO) {
    let dpi = GetDpiForWindow(hwnd).max(96) as i32;
    let Some(m) = monitor_info(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)) else {
        return;
    };
    let r = m.rcWork;
    info.ptMaxPosition = POINT {
        x: r.left - m.rcMonitor.left,
        y: r.top - m.rcMonitor.top,
    };
    info.ptMaxSize = POINT {
        x: r.right - r.left,
        y: r.bottom - r.top,
    };
    info.ptMinTrackSize = POINT {
        x: ceil_dip(1000, dpi).min(info.ptMaxSize.x),
        y: ceil_dip(660, dpi).min(info.ptMaxSize.y),
    };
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

    if !stage_or_panel
        && (0.0..CAPTION_HEIGHT).contains(&ly)
        && lx > SIDEBAR_WIDTH
        && lx < fw - CAPTION_CONTROLS_RESERVE
    {
        return HTCAPTION;
    }

    HTCLIENT
}

#[derive(Default, Clone, Copy)]
struct Caption {
    maximize: Option<crate::paint::Rect>,
    stage: bool,
}

thread_local! {
    static CAPTION: std::cell::Cell<Caption> = const {std::cell::Cell::new(Caption{maximize:None,stage:false})};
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
    CAPTION.set(Caption {
        maximize,
        stage: m.stage.open && free,
    });
}

fn control_hit(layout: FrameLayout, point: (f32, f32), blocked: bool, state: Caption) -> u32 {
    let kind = hit_test_local(point, layout, blocked);
    if kind != HTCLIENT {
        return kind;
    }
    let (x, y) = (point.0 - layout.inset_dip, point.1 - layout.inset_dip);
    // 复用当帧控制簇真实位置，让系统接管最大化键的 Snap Layout 提示。
    if state
        .maximize
        .is_some_and(|r| crate::paint::inside(r, x, y))
    {
        return HTMAXBUTTON;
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
    let dpi = GetDpiForWindow(hwnd).max(96);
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
mod tests {
    use super::*;

    #[test]
    fn snap_hit_follows_actual_pill_and_leaves_grabber_draggable() {
        for dpi in [96, 120, 144, 168, 192] {
            for maximized in [false, true] {
                let layout = FrameLayout::new(1800, 1200, dpi, true, maximized);
                let w = layout.content_w_dip;
                let inset = layout.inset_dip;
                let slots = crate::sidebar::caption_slots(w, maximized, 1.0);
                let state = Caption {
                    maximize: Some(slots.max),
                    stage: true,
                };
                let hit = |x, y| control_hit(layout, (x + inset, y + inset), true, state);
                let mid = |r: crate::paint::Rect| ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
                // 最小化、最大化、关闭三键四边与中心点在恢复/最大化双态下全部精确对齐。
                let (mx, my) = mid(slots.max);
                assert_eq!(hit(mx, my), HTMAXBUTTON);
                assert_eq!(hit(slots.max.left + 1., slots.max.top + 1.), HTMAXBUTTON);
                assert_eq!(hit(slots.max.right - 1., slots.max.bottom - 1.), HTMAXBUTTON);
                let (minx, miny) = mid(slots.min);
                assert_eq!(hit(minx, miny), HTCLIENT);
                let (cx, cy) = mid(slots.close);
                assert_eq!(hit(cx, cy), HTCLIENT);
                assert_eq!(hit(slots.close.right - 1., slots.close.top + 1.), HTCLIENT);
                if !maximized {
                    assert_eq!(hit(mx, 4.), HTTOP);
                }
                assert_eq!(hit(w * 0.5, 16.), HTCLIENT);
                assert_eq!(hit(w * 0.25, 16.), HTCAPTION);
            }
        }
    }

    #[test]
    fn compact_work_areas_keep_controls_above_taskbar() {
        for (x, y, width, height, dpi) in [
            (0, 0, 1366, 728, 96),
            (0, 0, 1920, 1020, 144),
            (-2560, -240, 2560, 1400, 120),
            (0, 0, 3840, 2100, 192),
        ] {
            let r = centered(
                RECT {
                    left: x,
                    top: y,
                    right: x + width,
                    bottom: y + height,
                },
                dpi,
            );
            assert!(r.left >= x && r.right <= x + width && r.top >= y && r.bottom <= y + height);
            assert!(((r.left - x) - (x + width - r.right)).abs() <= 1);
            assert!(((r.top - y) - (y + height - r.bottom)).abs() <= 1);
        }
    }

    #[test]
    fn frame_layout_tracks_dpi_and_maximize_restore() {
        for (dpi, expected_inset_px) in [(96, 10), (120, 13), (144, 15), (168, 18), (192, 20)] {
            let w = (1300 * dpi) / 96;
            let h = (840 * dpi) / 96;
            let normal = FrameLayout::new(w, h, dpi, true, false);
            assert!(normal.has_chrome());
            assert_eq!(normal.inset_px, expected_inset_px);
            assert_eq!(normal.content_w_px + normal.inset_px * 2, w);
            assert_eq!(normal.content_h_px + normal.inset_px * 2, h);
            assert_eq!(normal.radius_dip, 24.0);

            let max = FrameLayout::new(w, h, dpi, true, true);
            assert!(!max.has_chrome());
            assert_eq!(max.inset_px, 0);
            assert_eq!(max.inset_dip, 0.0);
            assert_eq!(max.radius_dip, 0.0);
            assert_eq!((max.content_w_px, max.content_h_px), (w, h));
        }
        assert_eq!(ceil_dip(1000, 96), 1000);
        assert_eq!(ceil_dip(1000, 120), 1250);
        assert_eq!(ceil_dip(660, 144), 990);
        assert_eq!(ceil_dip(1000, 125), 1303);
    }

    #[test]
    fn hit_test_matches_wpf_inset_slack_corners_and_maximize() {
        for dpi in [96, 120, 144, 192] {
            let w = 1300 * dpi / 96;
            let h = 840 * dpi / 96;
            let normal = FrameLayout::new(w, h, dpi, true, false);
            let i = normal.inset_dip;
            let fw = normal.content_w_dip;
            let fh = normal.content_h_dip;

            // 10 DIP 外阴影留白超出 4 DIP 容差后不响应命中。
            assert_eq!(hit_test_local((0.5, 0.5), normal, false), HTNOWHERE);
            assert_eq!(
                hit_test_local((i - 4.5, i + 100.0), normal, false),
                HTNOWHERE
            );
            assert_eq!(
                hit_test_local((i + fw + 4.5, i + 100.0), normal, false),
                HTNOWHERE
            );

            // 八方向缩放与 4 DIP 外容差。
            assert_eq!(hit_test_local((i - 3.5, i - 3.5), normal, false), HTTOPLEFT);
            assert_eq!(hit_test_local((i + 6.5, i + 6.5), normal, false), HTTOPLEFT);
            assert_eq!(
                hit_test_local((i + fw + 3.5, i - 3.5), normal, false),
                HTTOPRIGHT
            );
            assert_eq!(
                hit_test_local((i - 3.5, i + fh + 3.5), normal, false),
                HTBOTTOMLEFT
            );
            assert_eq!(
                hit_test_local((i + fw + 3.5, i + fh + 3.5), normal, false),
                HTBOTTOMRIGHT
            );
            assert_eq!(hit_test_local((i - 2.0, i + 200.0), normal, false), HTLEFT);
            assert_eq!(
                hit_test_local((i + fw + 2.0, i + 200.0), normal, false),
                HTRIGHT
            );
            assert_eq!(hit_test_local((i + 400.0, i + 5.0), normal, false), HTTOP);
            assert_eq!(
                hit_test_local((i + 400.0, i + fh - 5.0), normal, false),
                HTBOTTOM
            );

            // 顶栏拖拽区避开侧栏、右上角控制簇与播放舞台。
            assert_eq!(
                hit_test_local((i + 400.0, i + 20.0), normal, false),
                HTCAPTION
            );
            assert_eq!(
                hit_test_local((i + 400.0, i + 20.0), normal, true),
                HTCLIENT
            );
            assert_eq!(
                hit_test_local((i + 120.0, i + 20.0), normal, false),
                HTCLIENT
            );
            assert_eq!(
                hit_test_local((i + fw - 80.0, i + 20.0), normal, false),
                HTCLIENT
            );
            assert_eq!(
                hit_test_local((i + 400.0, i + 200.0), normal, false),
                HTCLIENT
            );

            // 最大化态：无缩放边框，顶部 0..36 DIP 直接可拖放还原。
            let max = FrameLayout::new(w, h, dpi, true, true);
            assert_eq!(hit_test_local((1.0, 1.0), max, false), HTCLIENT);
            assert_eq!(hit_test_local((400.0, 2.0), max, false), HTCAPTION);
            assert_eq!(hit_test_local((400.0, 2.0), max, true), HTCLIENT);
            assert_eq!(
                hit_test_local((max.content_w_dip - 1.0, 200.0), max, false),
                HTCLIENT
            );
        }
    }
}
