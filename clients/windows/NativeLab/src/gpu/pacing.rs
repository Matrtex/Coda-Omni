// 交换链帧延迟同步与主动动画帧率节流，避免无限制空转同时保持输入零延迟唤醒。
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::HANDLE,
    System::Threading::WaitForSingleObject,
    UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT},
};

pub fn wait_frame(handle: HANDLE, timeout_ms: u32) {
    if !handle.is_invalid() {
        unsafe {
            let _ = WaitForSingleObject(handle, timeout_ms);
        }
    }
}

/// 将连续动画限制在不低于 `min_ms` 的帧间隔内，并在有新窗口消息时立刻提前唤醒。
pub fn pace_frame(last_present: Instant, min_ms: u32) {
    let budget = Duration::from_millis(u64::from(min_ms));
    let elapsed = last_present.elapsed();
    if elapsed >= budget {
        return;
    }
    let remaining = (budget - elapsed).as_millis().min(u128::from(min_ms)) as u32;
    if remaining == 0 {
        return;
    }
    unsafe {
        let _ = MsgWaitForMultipleObjectsEx(None, remaining, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pace_frame_returns_immediately_when_budget_elapsed() {
        let past = Instant::now() - Duration::from_millis(32);
        let start = Instant::now();
        pace_frame(past, 16);
        assert!(start.elapsed() < Duration::from_millis(10));
    }

    #[test]
    fn wait_frame_ignores_invalid_handle() {
        wait_frame(HANDLE::default(), 5);
    }
}
