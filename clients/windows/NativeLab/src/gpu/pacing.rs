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
/// 纯背景微动效（跑马灯、滚动条淡出、唱片墙缓慢漂移、加载条）的低功耗节拍周期（16.667 ms ≈ 60 Hz）。
pub const LOW_RATE_PERIOD: Duration = Duration::from_micros(16_667);
/// 高刷显示器 VSync 二分频唤醒提前量：在下一目标 VBlank 前约 0.7 ms 唤醒渲染，避免错帧掉档。
const VSYNC_LEAD_MARGIN: Duration = Duration::from_micros(700);
/// 动画期未呈帧时的轻量防空转间隔。
const SKIPPED_FRAME_GUARD: Duration = Duration::from_millis(2);

/// 按显示器刷新率计算活跃动画的整数 VSync 分频：144/165 Hz 及以下保持原生 VSync，180 Hz+ 自动分频至 ~120 Hz。
pub fn active_sync_interval(refresh_hz: u32) -> u32 {
    if refresh_hz >= 180 {
        ((refresh_hz + 60) / 120).clamp(2, 4)
    } else {
        1
    }
}

/// 180 Hz+ 高刷显示器返回约 120 Hz 的目标帧周期，确保即使 DWM 忽略 SyncInterval>1 仍稳定在 ~120 Hz。
pub fn active_ceiling_period(refresh_hz: u32) -> Option<Duration> {
    if refresh_hz < 180 {
        return None;
    }
    let divisor = active_sync_interval(refresh_hz);
    let exact_us = (1_000_000u64 * u64::from(divisor)) / u64::from(refresh_hz);
    Some(Duration::from_micros(exact_us.max(6_500)))
}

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

/// 分层刷新率节拍保护器：60/120/144 Hz 走原生 VSync，180 Hz+ 活跃动画稳态限顶 ~120 Hz，纯背景微动效降至 60 Hz。
pub struct FramePacer {
    period: Duration,
    active_ceiling: Option<Duration>,
    last_present: Option<Instant>,
    deadline: Option<Instant>,
    fast_streak: u8,
    unhealthy: bool,
    low_rate: bool,
}

impl FramePacer {
    pub fn new() -> Self {
        Self::with_period(DEFAULT_FALLBACK_PERIOD)
    }

    pub fn with_period(period: Duration) -> Self {
        Self {
            period,
            active_ceiling: None,
            last_present: None,
            deadline: None,
            fast_streak: 0,
            unhealthy: false,
            low_rate: false,
        }
    }

    /// 按当前显示器刷新率更新活跃动画上限周期（返回推荐的 DXGI Present SyncInterval）。
    pub fn set_display_hz(&mut self, refresh_hz: u32) -> u32 {
        self.active_ceiling = active_ceiling_period(refresh_hz);
        active_sync_interval(refresh_hz)
    }

    pub fn reset_idle(&mut self) {
        self.deadline = None;
        self.fast_streak = 0;
        self.unhealthy = false;
        self.low_rate = false;
    }

    pub fn record_idle_present(&mut self, now: Instant) {
        self.last_present = Some(now);
        self.deadline = None;
        self.fast_streak = 0;
        self.unhealthy = false;
        self.low_rate = false;
    }

    /// 新输入触发高刷交互（滚动、悬停、转场）时立刻取消 60 Hz 背景等待，确保零唤醒延迟。
    pub fn promote_high_refresh(&mut self) {
        if self.low_rate {
            self.deadline = None;
            self.low_rate = false;
        }
    }

    /// 兜底节流生效且尚未到达绝对截止时刻时返回剩余等待时长，离散消息可更新输入但不得提前放行呈帧。
    pub fn pending_wait(&self, now: Instant) -> Option<Duration> {
        self.deadline.and_then(|d| d.checked_duration_since(now)).filter(|d| !d.is_zero())
    }

    /// 结算本帧结果（高刷默认入口）：返回需要补足的等待时长，`None` 表示健康 VSync 路径零额外睡眠。
    #[cfg(test)]
    pub fn record_frame(
        &mut self,
        frame_start: Instant,
        now: Instant,
        presented: bool,
        wait: WaitOutcome,
    ) -> Option<Duration> {
        self.record_frame_tiered(frame_start, now, presented, wait, true)
    }

    /// 分层节拍结算：`high_refresh = true` 走原生高刷 VSync；`false` 对纯背景微动效锁定 60 Hz。
    pub fn record_frame_tiered(
        &mut self,
        frame_start: Instant,
        now: Instant,
        presented: bool,
        wait: WaitOutcome,
        high_refresh: bool,
    ) -> Option<Duration> {
        if !presented {
            let guard = if high_refresh {
                SKIPPED_FRAME_GUARD
            } else {
                LOW_RATE_PERIOD
            };
            self.low_rate = !high_refresh;
            self.deadline = Some(now + guard);
            return Some(guard);
        }
        if !high_refresh {
            self.last_present = Some(now);
            self.fast_streak = 0;
            self.unhealthy = false;
            self.low_rate = true;
            return self.schedule_with_period(frame_start, now, LOW_RATE_PERIOD);
        }
        self.low_rate = false;
        let interval = self.last_present.map(|prev| now.saturating_duration_since(prev));
        let frame_elapsed = now.saturating_duration_since(frame_start);
        self.last_present = Some(now);

        let handle_broken = matches!(wait, WaitOutcome::InvalidHandle | WaitOutcome::Failed);
        let wait_blocked = matches!(
            wait,
            WaitOutcome::Signaled(d) | WaitOutcome::TimedOut(d) if d >= WAIT_BLOCKED_THRESHOLD
        );

        let effective_period = self.active_ceiling.unwrap_or(self.period);

        if handle_broken {
            self.unhealthy = true;
            self.fast_streak = 0;
            return self.schedule_with_period(frame_start, now, effective_period);
        }

        if let Some(ceil) = self.active_ceiling {
            let lead_target = ceil.saturating_sub(VSYNC_LEAD_MARGIN);
            if wait_blocked {
                self.fast_streak = 0;
                self.unhealthy = false;
                if frame_elapsed >= lead_target {
                    self.deadline = None;
                    return None;
                }
                // DWM 仅等待 1 个 VBlank（如 239 Hz 的 4.184 ms）时补齐至第 2 个 VBlank 前唤醒，稳锁 ~120 Hz。
                return self.schedule_with_period(frame_start, now, lead_target);
            }
            if frame_elapsed >= ceil {
                self.fast_streak = 0;
                self.unhealthy = false;
                self.deadline = None;
                return None;
            }
        } else if wait_blocked || frame_elapsed >= self.period {
            self.fast_streak = 0;
            self.unhealthy = false;
            self.deadline = None;
            return None;
        }

        if self.unhealthy {
            if frame_elapsed < UNTHROTTLED_INTERVAL {
                return self.schedule_with_period(frame_start, now, effective_period);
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
                return self.schedule_with_period(frame_start, now, effective_period);
            }
        } else {
            self.fast_streak = 0;
        }
        if let Some(ceil) = self.active_ceiling {
            let lead_target = ceil.saturating_sub(VSYNC_LEAD_MARGIN);
            if frame_elapsed < lead_target {
                return self.schedule_with_period(frame_start, now, lead_target);
            }
        }
        self.deadline = None;
        None
    }

    fn schedule_with_period(
        &mut self,
        frame_start: Instant,
        now: Instant,
        period: Duration,
    ) -> Option<Duration> {
        let anchor = self
            .deadline
            .filter(|&d| frame_start >= d && frame_start.saturating_duration_since(d) < period)
            .unwrap_or(frame_start);
        let target = anchor + period;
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

    #[test]
    fn background_micro_animation_paces_at_60hz_and_promotes_immediately_on_interaction() {
        let mut pacer = FramePacer::new();
        let t0 = Instant::now();
        let end = t0 + Duration::from_micros(600);
        let wait = pacer
            .record_frame_tiered(
                t0,
                end,
                true,
                WaitOutcome::Signaled(Duration::from_micros(300)),
                false,
            )
            .expect("纯背景微动效应锁定 60 Hz 节拍");
        assert_eq!(wait, LOW_RATE_PERIOD - Duration::from_micros(600));
        assert!(pacer.pending_wait(end + Duration::from_millis(2)).is_some());

        // 交互事件到来后立即升档至原生高刷，不得残留 60 Hz 等待。
        pacer.promote_high_refresh();
        assert_eq!(pacer.pending_wait(end + Duration::from_millis(2)), None);
        let hi_start = end + Duration::from_millis(2);
        let hi_end = hi_start + Duration::from_micros(4_184);
        assert_eq!(
            pacer.record_frame_tiered(
                hi_start,
                hi_end,
                true,
                WaitOutcome::Signaled(Duration::from_micros(3_200)),
                true,
            ),
            None
        );
    }

    #[test]
    fn high_refresh_display_caps_active_animations_at_120hz_while_keeping_60_120_144_native() {
        assert_eq!(active_sync_interval(60), 1);
        assert_eq!(active_sync_interval(120), 1);
        assert_eq!(active_sync_interval(144), 1);
        assert_eq!(active_sync_interval(239), 2);
        assert_eq!(active_sync_interval(240), 2);
        assert_eq!(active_sync_interval(360), 3);
        assert_eq!(active_ceiling_period(144), None);

        let mut pacer = FramePacer::new();
        assert_eq!(pacer.set_display_hz(239), 2);
        let t0 = Instant::now();
        // 情况 A：Present(2, 0) 已等待完整 2 个 VBlank（8.368 ms），零额外睡眠。
        assert_eq!(
            pacer.record_frame_tiered(
                t0,
                t0 + Duration::from_micros(8_368),
                true,
                WaitOutcome::Signaled(Duration::from_micros(7_800)),
                true,
            ),
            None
        );
        // 情况 B：DWM 只等待 1 个 VBlank（4.184 ms），补足至第 2 个 VBlank 前 0.7 ms 唤醒（~119.5 Hz）。
        let t1 = t0 + Duration::from_millis(20);
        let wait = pacer
            .record_frame_tiered(
                t1,
                t1 + Duration::from_micros(4_184),
                true,
                WaitOutcome::Signaled(Duration::from_micros(3_500)),
                true,
            )
            .expect("239 Hz 单 VBlank 呈帧应补足至 ~120 Hz");
        assert!(wait >= Duration::from_micros(3_000) && wait <= Duration::from_micros(4_200));
    }
}
