// 交换链帧延迟同步、等待句柄 RAII 与非 VSync 绝对截止防空转保护。
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::WaitForSingleObject,
    UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT, QS_MOUSEMOVE, QS_TIMER,
        QUEUE_STATUS_FLAGS,
    },
};

/// 判定连续无背压空转的最小帧间隔与单帧耗时阈值（低于 480 Hz 周期，绝不误伤 239/360 Hz）。
const UNTHROTTLED_INTERVAL: Duration = Duration::from_micros(2_000);
/// 等待对象实际产生同步阻塞的最小耗时。
const WAIT_BLOCKED_THRESHOLD: Duration = Duration::from_micros(300);
/// 异常/无等待句柄路径的绝对截止兜底周期（4.167 ms ≈ 240 Hz）。
const DEFAULT_FALLBACK_PERIOD: Duration = Duration::from_micros(4_167);
/// 动画期未呈帧时的轻量防空转间隔。
const SKIPPED_FRAME_GUARD: Duration = Duration::from_millis(2);

/// DXGI 帧延迟等待对象 RAII 封装，防止初始化中途失败或销毁时泄漏裸句柄。
#[derive(Default)]
pub struct WaitableHandle(HANDLE);

impl WaitableHandle {
    pub fn new(handle: HANDLE) -> Self {
        Self(handle)
    }

    pub fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for WaitableHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
            self.0 = HANDLE::default();
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WaitOutcome {
    #[default]
    Skipped,
    InvalidHandle,
    Signaled(Duration),
    TimedOut(Duration),
    Failed,
}

pub fn wait_frame(handle: &WaitableHandle, timeout_ms: u32) -> WaitOutcome {
    let raw = handle.raw();
    if raw.is_invalid() {
        return WaitOutcome::InvalidHandle;
    }
    let start = Instant::now();
    let res = unsafe { WaitForSingleObject(raw, timeout_ms) };
    let elapsed = start.elapsed();
    if res == WAIT_OBJECT_0 {
        WaitOutcome::Signaled(elapsed)
    } else if res == WAIT_TIMEOUT {
        WaitOutcome::TimedOut(elapsed)
    } else {
        WaitOutcome::Failed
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

/// 可被离散输入唤醒的短等待，屏蔽高频鼠标移动与定时器以免空转惊群。
pub fn wait_pacing(remaining: Duration) {
    let ms = remaining.as_micros().div_ceil(1000);
    if ms == 0 {
        return;
    }
    let wake_mask = QUEUE_STATUS_FLAGS(QS_ALLINPUT.0 & !(QS_MOUSEMOVE.0 | QS_TIMER.0));
    unsafe {
        let _ = MsgWaitForMultipleObjectsEx(
            None,
            ms.min(u128::from(u32::MAX - 1)) as u32,
            wake_mask,
            MWMO_INPUTAVAILABLE,
        );
    }
}

/// 将连续呈帧节流至不低于 `min_ms` 间隔（用于零尺寸窗口等退化分支）。
pub fn pace_frame(last_present: Instant, min_ms: u32) {
    let remaining = frame_remaining_ms(last_present, min_ms);
    if remaining == 0 {
        return;
    }
    wait_pacing(Duration::from_millis(u64::from(remaining)));
}

/// 原生刷新率节拍保护器：健康 VSync 路径零额外睡眠；仅在句柄失效或连续无背压空转时启用绝对截止兜底。
pub struct FramePacer {
    period: Duration,
    last_present: Option<Instant>,
    deadline: Option<Instant>,
    fast_streak: u8,
    unhealthy: bool,
}

impl FramePacer {
    pub fn new() -> Self {
        Self::with_period(DEFAULT_FALLBACK_PERIOD)
    }

    pub fn with_period(period: Duration) -> Self {
        Self {
            period,
            last_present: None,
            deadline: None,
            fast_streak: 0,
            unhealthy: false,
        }
    }

    pub fn reset_idle(&mut self) {
        self.deadline = None;
        self.fast_streak = 0;
        self.unhealthy = false;
    }

    pub fn record_idle_present(&mut self, now: Instant) {
        self.last_present = Some(now);
        self.deadline = None;
        self.fast_streak = 0;
        self.unhealthy = false;
    }

    /// 兜底节流生效且尚未到达绝对截止时刻时返回剩余等待时长，离散消息可更新输入但不得提前放行呈帧。
    pub fn pending_wait(&self, now: Instant) -> Option<Duration> {
        self.deadline.and_then(|d| d.checked_duration_since(now)).filter(|d| !d.is_zero())
    }

    /// 结算本帧结果：返回需要补足的等待时长，`None` 表示健康 VSync 路径零额外睡眠。
    pub fn record_frame(
        &mut self,
        frame_start: Instant,
        now: Instant,
        presented: bool,
        wait: WaitOutcome,
    ) -> Option<Duration> {
        if !presented {
            let target = now + SKIPPED_FRAME_GUARD;
            self.deadline = Some(target);
            return Some(SKIPPED_FRAME_GUARD);
        }
        let interval = self.last_present.map(|prev| now.saturating_duration_since(prev));
        let frame_elapsed = now.saturating_duration_since(frame_start);
        self.last_present = Some(now);

        let handle_broken = matches!(wait, WaitOutcome::InvalidHandle | WaitOutcome::Failed);
        let wait_blocked = matches!(
            wait,
            WaitOutcome::Signaled(d) | WaitOutcome::TimedOut(d) if d >= WAIT_BLOCKED_THRESHOLD
        );

        if handle_broken {
            self.unhealthy = true;
            self.fast_streak = 0;
            return self.schedule_absolute(frame_start, now);
        }

        if wait_blocked || frame_elapsed >= self.period {
            self.fast_streak = 0;
            self.unhealthy = false;
            self.deadline = None;
            return None;
        }

        if self.unhealthy {
            if frame_elapsed < UNTHROTTLED_INTERVAL {
                return self.schedule_absolute(frame_start, now);
            }
            self.unhealthy = false;
            self.fast_streak = 0;
            self.deadline = None;
            return None;
        }

        if interval.is_some_and(|dt| dt < UNTHROTTLED_INTERVAL)
            && frame_elapsed < UNTHROTTLED_INTERVAL
        {
            self.fast_streak = self.fast_streak.saturating_add(1);
            if self.fast_streak >= 2 {
                self.unhealthy = true;
                return self.schedule_absolute(frame_start, now);
            }
        } else {
            self.fast_streak = 0;
        }
        self.deadline = None;
        None
    }

    fn schedule_absolute(&mut self, frame_start: Instant, now: Instant) -> Option<Duration> {
        let anchor = self
            .deadline
            .filter(|&d| frame_start >= d && frame_start.saturating_duration_since(d) < self.period)
            .unwrap_or(frame_start);
        let target = anchor + self.period;
        if target > now {
            self.deadline = Some(target);
            Some(target - now)
        } else {
            self.deadline = None;
            None
        }
    }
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
    fn healthy_239hz_vsync_never_adds_extra_sleep() {
        let mut pacer = FramePacer::new();
        let t0 = Instant::now();
        for i in 0..8u64 {
            let start = t0 + Duration::from_micros(i * 4_184);
            let end = start + Duration::from_micros(4_184);
            let wait = pacer.record_frame(
                start,
                end,
                true,
                WaitOutcome::Signaled(Duration::from_micros(3_100)),
            );
            assert_eq!(wait, None);
            assert_eq!(pacer.pending_wait(end), None);
        }
    }

    #[test]
    fn fast_600us_frame_does_not_stall_past_239hz_budget() {
        let mut pacer = FramePacer::new();
        let t0 = Instant::now();
        // 空闲首帧：等待对象已就绪，渲染耗时 0.6ms，不得额外睡 4ms 导致超过 4.184ms。
        let f1_start = t0 + Duration::from_millis(50);
        let f1_end = f1_start + Duration::from_micros(600);
        assert_eq!(
            pacer.record_frame(
                f1_start,
                f1_end,
                true,
                WaitOutcome::Signaled(Duration::from_micros(10)),
            ),
            None
        );

        // 慢帧后的偶发 0.6ms 快帧也不得误触发 4ms 惩罚睡眠。
        let slow_start = f1_end;
        let slow_end = slow_start + Duration::from_millis(8);
        assert_eq!(
            pacer.record_frame(
                slow_start,
                slow_end,
                true,
                WaitOutcome::Signaled(Duration::from_micros(50)),
            ),
            None
        );
        let fast_start = slow_end;
        let fast_end = fast_start + Duration::from_micros(600);
        assert_eq!(
            pacer.record_frame(
                fast_start,
                fast_end,
                true,
                WaitOutcome::Signaled(Duration::from_micros(10)),
            ),
            None
        );

        // 随后恢复正常 VSync 阻塞帧，连续计数清零。
        let vsync_start = fast_end;
        let vsync_end = vsync_start + Duration::from_micros(4_180);
        assert_eq!(
            pacer.record_frame(
                vsync_start,
                vsync_end,
                true,
                WaitOutcome::Signaled(Duration::from_micros(3_400)),
            ),
            None
        );
    }

    #[test]
    fn unthrottled_850us_spin_engages_absolute_deadline_and_resists_early_wake() {
        let mut pacer = FramePacer::new();
        let mut cursor = Instant::now();
        let frame_cost = Duration::from_micros(850);

        // 前两帧建立连续无背压观测，第三帧立即切入绝对截止兜底，避免 1000+ FPS 空转。
        for _ in 0..2 {
            let start = cursor;
            cursor += frame_cost;
            assert_eq!(
                pacer.record_frame(
                    start,
                    cursor,
                    true,
                    WaitOutcome::Signaled(Duration::from_micros(10)),
                ),
                None
            );
        }

        let start3 = cursor;
        cursor += frame_cost;
        let wait3 = pacer
            .record_frame(
                start3,
                cursor,
                true,
                WaitOutcome::Signaled(Duration::from_micros(10)),
            )
            .expect("连续 0.85ms 无背压呈帧必须触发兜底等待");
        // 按帧起点锚定绝对截止：4.167ms - 0.85ms = 3.317ms，绝不重置到帧尾。
        assert_eq!(wait3, DEFAULT_FALLBACK_PERIOD - frame_cost);

        // 中途被离散消息唤醒时，pending_wait 仍拒绝提前放行呈帧。
        let early_wake = cursor + Duration::from_millis(1);
        assert_eq!(
            pacer.pending_wait(early_wake),
            Some(wait3 - Duration::from_millis(1))
        );

        // 到达截止时刻后进入下一帧，因仍无 VSync 背压，继续稳态按 4.167ms 绝对周期节流。
        let start4 = cursor + wait3;
        assert_eq!(pacer.pending_wait(start4), None);
        let end4 = start4 + frame_cost;
        let wait4 = pacer
            .record_frame(
                start4,
                end4,
                true,
                WaitOutcome::Signaled(Duration::from_micros(10)),
            )
            .expect("持续无背压应保持绝对截止节流");
        assert_eq!(wait4, DEFAULT_FALLBACK_PERIOD - frame_cost);
    }

    #[test]
    fn failed_handle_caps_unthrottled_frames_without_penalizing_blocking_present() {
        let mut pacer = FramePacer::new();
        let t0 = Instant::now();
        // 句柄失效且 Present 无阻塞（0.85ms）：首帧立即按绝对截止补足至 4.167ms。
        let end1 = t0 + Duration::from_micros(850);
        assert_eq!(
            pacer.record_frame(t0, end1, true, WaitOutcome::InvalidHandle),
            Some(DEFAULT_FALLBACK_PERIOD - Duration::from_micros(850))
        );

        // 句柄失效但 Present(1,0) 自身已正常阻塞 4.184ms：零额外睡眠。
        let start2 = t0 + Duration::from_millis(20);
        let end2 = start2 + Duration::from_micros(4_184);
        assert_eq!(
            pacer.record_frame(start2, end2, true, WaitOutcome::Failed),
            None
        );
    }

    #[test]
    fn wait_frame_reports_invalid_handle() {
        assert_eq!(
            wait_frame(&WaitableHandle::default(), 5),
            WaitOutcome::InvalidHandle
        );
    }
}
