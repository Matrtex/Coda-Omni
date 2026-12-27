// 维护当前活跃的独立登录窗口，通过纯异步 WM_RAISE 置顶唤回，避免跨线程同步消息或 owner HWND 死锁。
use std::sync::Mutex;
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::*,
};

pub const WM_RAISE: u32 = WM_APP + 21;

pub(crate) const WM_LOGIN_THEME: u32 = WM_APP + 122;

pub(crate) fn theme_changed(light: bool) {
    if let Some((main, popup)) = snapshot(None) {
        for hwnd in [Some(main), popup].into_iter().flatten() {
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_LOGIN_THEME, WPARAM(light as usize), LPARAM(0));
            }
        }
    }
}

static ACTIVE: Mutex<Option<Entry>> = Mutex::new(None);

struct Entry {
    source_id: String,
    hwnd: isize,
    popup: isize,
}

pub struct Guard {
    hwnd: isize,
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Ok(mut slot) = ACTIVE.lock() {
            if slot.as_ref().is_some_and(|e| e.hwnd == self.hwnd) {
                *slot = None;
            }
        }
    }
}

pub fn register(source_id: &str, hwnd: HWND) -> Guard {
    let raw = hwnd.0 as isize;
    if let Ok(mut slot) = ACTIVE.lock() {
        *slot = Some(Entry {
            source_id: source_id.to_owned(),
            hwnd: raw,
            popup: 0,
        });
    }
    Guard { hwnd: raw }
}

pub fn set_popup(owner: HWND, popup: Option<HWND>) {
    let raw_owner = owner.0 as isize;
    let raw_popup = popup.map_or(0, |h| h.0 as isize);
    if let Ok(mut slot) = ACTIVE.lock() {
        if let Some(entry) = slot.as_mut().filter(|e| e.hwnd == raw_owner) {
            entry.popup = raw_popup;
        }
    }
}

unsafe fn bring_forward(hwnd: HWND, restore_minimized: bool) -> bool {
    if hwnd.is_invalid() || !IsWindow(Some(hwnd)).as_bool() {
        return false;
    }
    let iconic = IsIconic(hwnd).as_bool();
    if iconic && !restore_minimized {
        return false;
    }
    // 严格只投递异步消息，由目标窗口所属线程执行恢复、置顶与聚焦，杜绝跨线程同步激活死锁。
    PostMessageW(
        Some(hwnd),
        WM_RAISE,
        WPARAM(usize::from(restore_minimized)),
        LPARAM(0),
    )
    .is_ok()
}

/// 在窗口所属线程内同步恢复最小化状态并置顶聚焦，消除跨线程同步消息死锁风险。
pub unsafe fn handle_raise_on_owner_thread(hwnd: HWND, restore_minimized: bool) {
    if !IsWindow(Some(hwnd)).as_bool() {
        return;
    }
    if IsIconic(hwnd).as_bool() {
        if !restore_minimized {
            return;
        }
        let _ = ShowWindow(hwnd, SW_RESTORE);
    } else if !IsWindowVisible(hwnd).as_bool() {
        let _ = ShowWindow(hwnd, SW_SHOW);
    }
    let _ = SetWindowPos(
        hwnd,
        Some(HWND_TOP),
        0,
        0,
        0,
        0,
        SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );
    let _ = BringWindowToTop(hwnd);
    let _ = SetForegroundWindow(hwnd);
}

fn snapshot(source: Option<&str>) -> Option<(HWND, Option<HWND>)> {
    let mut slot = ACTIVE.lock().ok()?;
    let entry = slot.as_ref()?;
    let hwnd = HWND(entry.hwnd as *mut _);
    if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
        *slot = None;
        return None;
    }
    if source.is_some_and(|id| entry.source_id != id) {
        return None;
    }
    let popup = (entry.popup != 0)
        .then_some(HWND(entry.popup as *mut _))
        .filter(|h| unsafe { IsWindow(Some(*h)).as_bool() });
    Some((hwnd, popup))
}

pub fn has_active_for(source_id: &str) -> bool {
    snapshot(Some(source_id)).is_some()
}

pub fn raise_for_source(source_id: &str) -> bool {
    let Some((hwnd, popup)) = snapshot(Some(source_id)) else {
        return false;
    };
    unsafe {
        let raised = bring_forward(hwnd, true);
        if let Some(child) = popup {
            let _ = bring_forward(child, true);
        }
        raised
    }
}

pub fn raise_any(restore_minimized: bool) -> bool {
    let Some((hwnd, popup)) = snapshot(None) else {
        return false;
    };
    unsafe {
        let raised = bring_forward(hwnd, restore_minimized);
        if let Some(child) = popup {
            let _ = bring_forward(child, restore_minimized);
        }
        raised
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;

    static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn active_guard_tracks_source_and_restores_minimized_window() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use windows::Win32::Foundation::COLORREF;
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("STATIC"),
                w!("ActiveLoginTest"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
            let guard = register("demo-source", hwnd);
            assert!(has_active_for("demo-source"));
            assert!(!has_active_for("other-source"));
            assert!(raise_for_source("demo-source"));
            assert!(!raise_for_source("other-source"));
            let mut msg = MSG::default();
            let got_raise =
                PeekMessageW(&mut msg, Some(hwnd), WM_RAISE, WM_RAISE, PM_REMOVE).as_bool();
            assert!(got_raise);
            assert_eq!(msg.message, WM_RAISE);
            drop(guard);
            assert!(!has_active_for("demo-source"));
            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn cross_thread_raise_posts_async_without_blocking() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use windows::Win32::Foundation::COLORREF;
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                w!("STATIC"),
                w!("CrossThreadRaiseTest"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA);
            let guard = register("cross-thread", hwnd);
            // 目标线程不泵消息期间，工作线程调用 raise_for_source 必须立即异步返回且不死锁。
            let raised = std::thread::spawn(|| raise_for_source("cross-thread"))
                .join()
                .unwrap();
            assert!(raised);
            let mut msg = MSG::default();
            assert!(
                PeekMessageW(&mut msg, Some(hwnd), WM_RAISE, WM_RAISE, PM_REMOVE).as_bool()
            );
            assert_eq!(msg.wParam.0, 1);
            drop(guard);
            let _ = DestroyWindow(hwnd);
        }
    }
}
