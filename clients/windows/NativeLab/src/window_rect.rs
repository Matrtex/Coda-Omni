// 根据显示器可用范围放置窗口，保留任务栏及原版逻辑尺寸。
use windows::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
};

fn monitor_info(h: HMONITOR) -> Option<MONITORINFO> {
    let mut m = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(h, &mut m).as_bool().then_some(m) }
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
        x: (1000 * dpi / 96).min(info.ptMaxSize.x),
        y: (660 * dpi / 96).min(info.ptMaxSize.y),
    };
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
