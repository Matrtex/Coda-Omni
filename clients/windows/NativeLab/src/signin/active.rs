// 维护主窗口句柄与当前活跃的独立登录窗口，支持重点击或恢复时置顶唤回，避免重复弹出或丢失会话。
use std::sync::{
    atomic::{AtomicIsize, Ordering},
    Mutex,
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    UI::WindowsAndMessaging::*,
};

pub const WM_RAISE: u32 = WM_APP + 21;

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static ACTIVE: Mutex<Option<Entry>> = Mutex::new(None);

struct Entry {
    source_id: String,
    hwnd: isize,
    popup: isize,
}

pub fn set_main_hwnd(hwnd: HWND) {
    MAIN_HWND.store(hwnd.0 as isize, Ordering::Release);
}

pub fn clear_main_hwnd(hwnd: HWND) {
    let _ = MAIN_HWND.compare_exchange(
        hwnd.0 as isize,
        0,
        Ordering::AcqRel,
        Ordering::Acquire,
    );
}

pub fn owner_hwnd() -> Option<HWND> {
    let raw = MAIN_HWND.load(Ordering::Acquire);
    if raw == 0 {
        return None;
    }
    let hwnd = HWND(raw as *mut _);
    unsafe { IsWindow(Some(hwnd)).as_bool().then_some(hwnd) }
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
    if iconic {
        let _ = ShowWindowAsync(hwnd, SW_RESTORE);
    } else if !IsWindowVisible(hwnd).as_bool() {
        let _ = ShowWindowAsync(hwnd, SW_SHOW);
    }
    let _ = BringWindowToTop(hwnd);
    let _ = SetForegroundWindow(hwnd);
    let _ = PostMessageW(Some(hwnd), WM_RAISE, WPARAM(usize::from(restore_minimized)), LPARAM(0));
    true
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

    #[test]
    fn active_guard_tracks_source_and_restores_minimized_window() {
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
}
