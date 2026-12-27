// 交换链帧延迟同步、等待句柄 RAII、用户可选动画帧率档位与非 VSync 绝对截止防空转保护。
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::WaitForSingleObject,
    UI::WindowsAndMessaging::{
        MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT, QS_TIMER, QUEUE_STATUS_FLAGS,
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
/// 窗口失焦（后台播放舞台歌词等）时的柔和低频节拍周期（33.333 ms ≈ 30 Hz），聚焦或输入时立即提频。
pub const UNFOCUSED_PERIOD: Duration = Duration::from_micros(33_333);
/// 高刷显示器 VSync 二分频唤醒提前量：在下一目标 VBlank 前约 0.7 ms 唤醒渲染，避免错帧掉档。
const VSYNC_LEAD_MARGIN: Duration = Duration::from_micros(700);
/// 动画期未呈帧时的轻量防空转间隔。
const SKIPPED_FRAME_GUARD: Duration = Duration::from_millis(2);

/// 设置页可选的动画帧率档位（支持旧配置缺省与未知字符串平滑回退 120 Hz 默认均衡档）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationFps {
    Fps60,
    #[default]
    Fps120,
    Native,
}

impl<'de> Deserialize<'de> for AnimationFps {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer).unwrap_or_default();
        Ok(match raw.trim().to_ascii_lowercase().as_str() {
            "fps60" | "60" | "60hz" => Self::Fps60,
            "native" | "240" | "240hz" => Self::Native,
            _ => Self::Fps120,
        })
    }
}

/// 按显示器刷新率与用户动画帧率档位计算活跃动画的整数 VSync 分频。
pub fn active_sync_interval_for(refresh_hz: u32, mode: AnimationFps) -> u32 {
    match mode {
        AnimationFps::Native => 1,
        AnimationFps::Fps120 => {
            if refresh_hz >= 180 {
                ((refresh_hz + 60) / 120).clamp(2, 4)
            } else {
                1
            }
        }
        AnimationFps::Fps60 => {
            if refresh_hz >= 90 {
                ((refresh_hz + 30) / 60).clamp(2, 4)
            } else {
                1
            }
        }
    }
}

/// 计算当前刷新率与帧率档位下的活跃动画目标帧周期上限，`None` 表示不额外限顶（走原生 VSync）。
pub fn active_ceiling_period_for(refresh_hz: u32, mode: AnimationFps) -> Option<Duration> {
    match mode {
        AnimationFps::Native => None,
        AnimationFps::Fps120 => {
            if refresh_hz < 180 {
                return None;
            }
            let divisor = active_sync_interval_for(refresh_hz, mode);
            let exact_us = (1_000_000u64 * u64::from(divisor)) / u64::from(refresh_hz);
            Some(Duration::from_micros(exact_us.max(6_500)))
        }
        AnimationFps::Fps60 => {
            if refresh_hz > 0 && refresh_hz <= 65 {
                return None;
            }
            let exact_us = if refresh_hz >= 90 {
                let divisor = active_sync_interval_for(refresh_hz, mode);
                (1_000_000u64 * u64::from(divisor)) / u64::from(refresh_hz)
            } else {
                LOW_RATE_PERIOD.as_micros() as u64
            };
            Some(Duration::from_micros(exact_us.max(16_000)))
        }
    }
}

/// 按显示器刷新率计算默认 120 Hz 档位的整数 VSync 分频。
#[cfg(test)]
pub fn active_sync_interval(refresh_hz: u32) -> u32 {
    active_sync_interval_for(refresh_hz, AnimationFps::Fps120)
}

/// 按显示器刷新率返回默认 120 Hz 档位的活跃动画目标帧周期上限。
#[cfg(test)]
pub fn active_ceiling_period(refresh_hz: u32) -> Option<Duration> {
    active_ceiling_period_for(refresh_hz, AnimationFps::Fps120)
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

// 动画期间主定时器停用。若等待时排除鼠标移动，长时间无消息时 Windows 可能把仍在泵消息的窗口判为挂起。
const PACING_WAKE_MASK: QUEUE_STATUS_FLAGS = QUEUE_STATUS_FLAGS(QS_ALLINPUT.0 & !QS_TIMER.0);

/// 接受完整输入唤醒，提前醒来时由 FramePacer::pending_wait 继续约束呈帧截止时间。
pub fn wait_pacing(remaining: Duration) {
    let ms = remaining.as_micros().div_ceil(1000);
    if ms == 0 {
        return;
    }
    unsafe {
        let _ = MsgWaitForMultipleObjectsEx(
            None,
            ms.min(u128::from(u32::MAX - 1)) as u32,
            PACING_WAKE_MASK,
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
    mode: AnimationFps,
    active_ceiling: Option<Duration>,
    last_present: Option<Instant>,
    deadline: Option<Instant>,
    fast_streak: u8,
    unhealthy: bool,
    low_rate: bool,
    foreground: bool,
}

impl FramePacer {
    pub fn new() -> Self {
        Self::with_period(DEFAULT_FALLBACK_PERIOD)
    }

    pub fn with_period(period: Duration) -> Self {
        Self {
            period,
            mode: AnimationFps::default(),
            active_ceiling: None,
            last_present: None,
            deadline: None,
            fast_streak: 0,
            unhealthy: false,
            low_rate: false,
            foreground: true,
        }
    }

    /// 同步窗口前后台聚焦态：重新回到前台时立刻解除低频等待，保证交互与切回零延迟。
    pub fn set_foreground(&mut self, foreground: bool) {
        if foreground && !self.foreground {
            self.promote_high_refresh();
        }
        self.foreground = foreground;
    }

    /// 按当前显示器刷新率与动画帧率档位即时更新限顶周期并返回推荐 DXGI SyncInterval。
    pub fn set_pacing(&mut self, refresh_hz: u32, mode: AnimationFps) -> u32 {
        if self.mode != mode {
            self.deadline = None;
            self.fast_streak = 0;
            self.unhealthy = false;
        }
        self.mode = mode;
        self.active_ceiling = active_ceiling_period_for(refresh_hz, mode);
        active_sync_interval_for(refresh_hz, mode)
    }

    /// 按当前显示器刷新率沿用现有帧率档位更新上限周期。
    #[cfg(test)]
    pub fn set_display_hz(&mut self, refresh_hz: u32) -> u32 {
        self.set_pacing(refresh_hz, self.mode)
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
        self.deadline
            .and_then(|d| d.checked_duration_since(now))
            .filter(|d| !d.is_zero())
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

    /// 分层节拍结算：`high_refresh = true` 走原生高刷 VSync；`false` 降至 60 Hz；窗口失焦时进一步降至 30 Hz。
    pub fn record_frame_tiered(
        &mut self,
        frame_start: Instant,
        now: Instant,
        presented: bool,
        wait: WaitOutcome,
        high_refresh: bool,
    ) -> Option<Duration> {
        if !presented {
            let guard = if !self.foreground {
                UNFOCUSED_PERIOD
            } else if high_refresh {
                SKIPPED_FRAME_GUARD
            } else {
                LOW_RATE_PERIOD
            };
            self.low_rate = !self.foreground || !high_refresh;
            self.deadline = Some(now + guard);
            return Some(guard);
        }
        if !self.foreground {
            self.last_present = Some(now);
            self.fast_streak = 0;
            self.unhealthy = false;
            self.low_rate = true;
            return self.schedule_with_period(frame_start, now, UNFOCUSED_PERIOD);
        }
        if !high_refresh {
            self.last_present = Some(now);
            self.fast_streak = 0;
            self.unhealthy = false;
            self.low_rate = true;
            return self.schedule_with_period(frame_start, now, LOW_RATE_PERIOD);
        }
        self.low_rate = false;
        let interval = self
            .last_present
            .map(|prev| now.saturating_duration_since(prev));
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
#[path = "pacing_tests.rs"]
mod tests;
