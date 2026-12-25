// 交换链帧延迟同步与非 VSync 防空转保护：动态期跟随原生 VSync 刷新率，稳态交由 WaitMessage 休眠。
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::HANDLE,
    System::Threading::WaitForSingleObject,
    UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT, QS_MOUSEMOVE, QS_TIMER,
        QUEUE_STATUS_FLAGS,
    },
};

const UNTHROTTLED_PRESENT_THRESHOLD: Duration = Duration::from_micros(800);

pub fn wait_frame(handle: HANDLE, timeout_ms: u32) {
    if !handle.is_invalid() {
        unsafe {
            let _ = WaitForSingleObject(handle, timeout_ms);
        }
    }
}

/// 计算距离下一次允许呈帧的剩余毫秒数；预算已耗尽返回 0。
pub fn frame_remaining_ms(last_present: Instant, min_ms: u32) -> u32 {
    let budget = Duration::from_millis(u64::from(min_ms));
    let elapsed = last_present.elapsed();
    if elapsed >= budget {
        return 0;
    }
    let rem = budget - elapsed;
    rem.as_micros().div_ceil(1000).min(u128::from(min_ms)) as u32
}

/// 将连续呈帧节流至不低于 `min_ms` 间隔：屏蔽高频鼠标移动与定时器唤醒以自然合批，离散输入仍即刻响应。
pub fn pace_frame(last_present: Instant, min_ms: u32) {
    let remaining = frame_remaining_ms(last_present, min_ms);
    if remaining == 0 {
        return;
    }
    let wake_mask = QUEUE_STATUS_FLAGS(QS_ALLINPUT.0 & !(QS_MOUSEMOVE.0 | QS_TIMER.0));
    unsafe {
        let _ = MsgWaitForMultipleObjectsEx(None, remaining, wake_mask, MWMO_INPUTAVAILABLE);
    }
}

/// 动画期原生刷新率防空转兜底：真实 VSync 阻塞呈帧零睡眠，仅在跳过呈帧或无阻断呈帧时短休眠防占满 CPU。
pub fn anti_spin_wait(last_present: Instant, presented: bool, frame_elapsed: Duration) -> bool {
    if presented && frame_elapsed >= UNTHROTTLED_PRESENT_THRESHOLD {
        return false;
    }
    let guard_ms = if presented { 4 } else { 2 };
    pace_frame(last_present, guard_ms);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pace_frame_returns_immediately_when_budget_elapsed() {
        let past = Instant::now() - Duration::from_millis(32);
        assert_eq!(frame_remaining_ms(past, 16), 0);
        let start = Instant::now();
        pace_frame(past, 16);
        assert!(start.elapsed() < Duration::from_millis(10));
    }

    #[test]
    fn frame_remaining_ms_reports_positive_budget_before_deadline() {
        let now = Instant::now();
        let rem = frame_remaining_ms(now, 16);
        assert!((1..=16).contains(&rem));
    }

    #[test]
    fn anti_spin_wait_does_not_cap_real_vsync_frames() {
        // 239 Hz 显示器每帧约 4.18ms，真实 VSync 呈帧不得额外睡眠。
        let now = Instant::now();
        assert!(!anti_spin_wait(now, true, Duration::from_micros(4180)));
        assert!(now.elapsed() < Duration::from_millis(2));
        // 未呈帧或无阻断假呈帧触发轻量防空转兜底。
        assert!(anti_spin_wait(
            Instant::now() - Duration::from_millis(10),
            false,
            Duration::ZERO
        ));
        assert!(anti_spin_wait(
            Instant::now() - Duration::from_millis(10),
            true,
            Duration::from_micros(200)
        ));
    }

    #[test]
    fn wait_frame_ignores_invalid_handle() {
        wait_frame(HANDLE::default(), 5);
    }
}
