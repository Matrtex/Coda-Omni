// 按时间推进悬停与按压，越过目标值后仍保留余下的回弹，并提供停留期休眠的跑马灯状态机。
use crate::paint::Rect;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Tween {
    pub v: f32,
    start: f32,
    target: f32,
    t: f32,
}
impl Tween {
    pub fn step(&mut self, on: bool, dt: f32, enter: f32, exit: f32) {
        self.spring(on, dt, enter, exit, 0.);
    }
    pub fn spring(&mut self, on: bool, dt: f32, enter: f32, exit: f32, amplitude: f32) {
        let goal = if on { 1. } else { 0. };
        if goal != self.target {
            self.target = goal;
            self.start = self.v;
            self.t = 0.;
        }
        if !self.active() {
            return;
        }
        self.t = (self.t + dt / if on { enter } else { exit }).min(1.);
        self.v = if self.t >= 1. {
            goal
        } else if on && amplitude > 0. {
            self.start + (goal - self.start) * crate::motion::back(self.t, amplitude)
        } else {
            goal + (self.start - goal) * (1. - self.t).powi(3)
        };
    }
    pub fn active(&self) -> bool {
        self.t < 1. && self.target != self.start
    }
}

/// 长标题悬停就地跑马灯状态：滚动/回程段驱动刷新，静止停留段报告未运动并交由定时器精准唤醒。
#[derive(Default)]
pub struct Marquee {
    active_key: Option<u64>,
    active_rect: Option<Rect>,
    elapsed: f32,
    overflow: f32,
    seen: bool,
    dwell_anchor: Option<(Instant, f32)>,
}

impl Marquee {
    const HOLD_START: f32 = 0.45;
    const SPEED: f32 = 42.0;
    const HOLD_END: f32 = 0.90;
    const RETURN_SEC: f32 = 0.45;
    const HOLD_REST: f32 = 0.55;
    const MAX_CYCLES: u32 = 2;

    fn cycle_metrics(&self) -> (f32, f32, f32) {
        let travel = (self.overflow + 6.0).max(0.0);
        let scroll_sec = (travel / Self::SPEED).max(0.35);
        let cycle =
            Self::HOLD_START + scroll_sec + Self::HOLD_END + Self::RETURN_SEC + Self::HOLD_REST;
        (travel, scroll_sec, cycle)
    }

    /// 末轮回程归零后即结束，无需再等待无意义的末尾静置段。
    fn total_duration(&self) -> f32 {
        let (_, scroll_sec, cycle) = self.cycle_metrics();
        let active_span = Self::HOLD_START + scroll_sec + Self::HOLD_END + Self::RETURN_SEC;
        cycle * (Self::MAX_CYCLES - 1) as f32 + active_span
    }

    /// 返回当前时刻是否处于文字位移段，以及若处于静止停留段时距离下一位移段的剩余秒数。
    fn phase_state(&self) -> (bool, Option<f32>) {
        if self.active_key.is_none() || self.overflow <= 1.0 {
            return (false, None);
        }
        let total = self.total_duration();
        if self.elapsed >= total - 0.0005 {
            return (false, None);
        }
        let (_, scroll_sec, cycle) = self.cycle_metrics();
        let t = self.elapsed % cycle;
        let scroll_end = Self::HOLD_START + scroll_sec;
        let hold_end = scroll_end + Self::HOLD_END;
        let return_end = hold_end + Self::RETURN_SEC;
        if t < Self::HOLD_START {
            (false, Some((Self::HOLD_START - t).max(0.0)))
        } else if t < scroll_end {
            (true, None)
        } else if t < hold_end {
            (false, Some((hold_end - t).max(0.0)))
        } else if t < return_end {
            (true, None)
        } else {
            let rem = (cycle - t).min(total - self.elapsed).max(0.0);
            (false, Some(rem))
        }
    }

    pub fn begin_frame(&mut self) {
        if !self.seen {
            self.reset();
        }
        self.seen = false;
    }

    pub fn reset(&mut self) {
        self.active_key = None;
        self.active_rect = None;
        self.elapsed = 0.0;
        self.overflow = 0.0;
        self.seen = false;
        self.dwell_anchor = None;
    }

    pub fn active_rect(&self) -> Option<Rect> {
        self.active_key.and(self.active_rect)
    }

    pub fn observe(&mut self, key: u64, overflow: f32, bounds: Rect) -> f32 {
        if overflow <= 1.0 {
            return 0.0;
        }
        // 同帧仅允许一个稳定目标占用跑马灯，避免重叠区域反复归零计时。
        if self.seen && self.active_key != Some(key) {
            return 0.0;
        }
        self.seen = true;
        self.active_rect = Some(bounds);
        if self.active_key != Some(key) {
            self.active_key = Some(key);
            self.elapsed = 0.0;
            self.overflow = overflow;
            self.dwell_anchor = Some((Instant::now(), 0.0));
        } else {
            self.overflow = overflow;
        }
        self.offset()
    }

    pub fn offset(&self) -> f32 {
        if self.active_key.is_none() || self.overflow <= 1.0 {
            return 0.0;
        }
        let (travel, scroll_sec, cycle) = self.cycle_metrics();
        if self.elapsed >= self.total_duration() {
            return 0.0;
        }
        let t = self.elapsed % cycle;
        if t < Self::HOLD_START {
            0.0
        } else if t < Self::HOLD_START + scroll_sec {
            travel * ((t - Self::HOLD_START) / scroll_sec)
        } else if t < Self::HOLD_START + scroll_sec + Self::HOLD_END {
            travel
        } else if t < Self::HOLD_START + scroll_sec + Self::HOLD_END + Self::RETURN_SEC {
            let p = (t - Self::HOLD_START - scroll_sec - Self::HOLD_END) / Self::RETURN_SEC;
            travel * (1.0 - p).powi(3)
        } else {
            0.0
        }
    }

    /// 仅在文字实际移动段返回 true；静止停留段返回 false，由定时器唤醒以避免整页空转。
    pub fn moving(&self) -> bool {
        self.phase_state().0
    }

    /// 静止停留段返回下一次需要唤醒开始滚动的剩余时长。
    pub fn dwell_remaining(&self) -> Option<Duration> {
        self.phase_state()
            .1
            .filter(|&rem| rem > 0.0005)
            .map(Duration::from_secs_f32)
    }

    pub fn tick(&mut self, dt: f32) -> bool {
        self.tick_at(dt, Instant::now())
    }

    pub(crate) fn tick_at(&mut self, dt: f32, now: Instant) -> bool {
        if self.active_key.is_none() || self.overflow <= 1.0 {
            self.dwell_anchor = None;
            return false;
        }
        let total = self.total_duration();
        if self.elapsed >= total - 0.0005 {
            self.elapsed = total;
            self.dwell_anchor = None;
            return false;
        }
        let prev_offset = self.offset();
        let (was_moving, dwell_rem) = self.phase_state();
        if !was_moving {
            let phase_end = self.elapsed + dwell_rem.unwrap_or(0.0);
            let wall_elapsed = match self.dwell_anchor {
                Some((anchor_t, anchor_elapsed)) => {
                    anchor_elapsed + now.saturating_duration_since(anchor_t).as_secs_f32()
                }
                None => {
                    self.dwell_anchor = Some((now, self.elapsed));
                    self.elapsed
                }
            };
            let dt_elapsed = self.elapsed + dt.max(0.0);
            let next = if wall_elapsed > dt_elapsed {
                // 休眠唤醒跨过停留终点时，将超调收敛到小步长，保证滚动起笔平顺不跳帧。
                if wall_elapsed >= phase_end {
                    phase_end + (wall_elapsed - phase_end).min(0.032)
                } else {
                    wall_elapsed
                }
            } else {
                dt_elapsed
            };
            self.elapsed = next.min(total);
            if self.moving() {
                self.dwell_anchor = None;
            }
        } else {
            self.dwell_anchor = None;
            self.elapsed = (self.elapsed + dt.max(0.0)).min(total);
            if !self.moving() && self.dwell_remaining().is_some() {
                self.dwell_anchor = Some((now, self.elapsed));
            }
        }
        self.offset().to_bits() != prev_offset.to_bits() || self.moving()
    }

    pub fn hash_state(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.active_key.hash(h);
        self.offset().to_bits().hash(h);
    }
}

#[cfg(test)]
mod marquee_tests {
    use super::*;
    use crate::paint::rect;

    #[test]
    fn marquee_dwells_sleep_and_only_moving_segments_drive_frames() {
        let mut mq = Marquee::default();
        let r = rect(300., 200., 160., 22.);
        assert!(!mq.moving());
        assert_eq!(mq.dwell_remaining(), None);

        // 1. 起始停留 0.45s：不报告 moving，但给出定时器唤醒剩余时间。
        assert_eq!(mq.observe(1, 84.0, r), 0.0);
        assert!(!mq.moving());
        let rem = mq.dwell_remaining().expect("起始停留应请求定时唤醒");
        assert!(rem >= Duration::from_millis(440) && rem <= Duration::from_millis(460));

        // 2. 仍在起始停留段内保持静止；跨过 0.45s 后进入滚动段并开始移动。
        mq.tick(0.20);
        assert!(!mq.moving());
        assert_eq!(mq.offset(), 0.0);
        mq.tick(0.30);
        assert!(mq.moving());
        assert!(mq.offset() > 0.0);
        assert_eq!(mq.dwell_remaining(), None);

        // 3. 到达终点停留 0.90s：再次停止 moving，交由定时器唤醒。
        mq.tick(2.20);
        assert!(!mq.moving());
        assert!((mq.offset() - 90.0).abs() < 0.05);
        assert!(mq.dwell_remaining().is_some());

        // 4. 超过两轮上限后彻底收敛并停止唤醒。
        mq.tick(20.0);
        assert!(!mq.moving());
        assert_eq!(mq.dwell_remaining(), None);
        assert_eq!(mq.offset(), 0.0);

        // 5. 指针移开后下一帧立即归零。
        mq.begin_frame();
        mq.observe(2, 60.0, r);
        mq.tick(0.60);
        assert!(mq.moving());
        mq.begin_frame();
        mq.begin_frame();
        assert!(!mq.moving());
        assert_eq!(mq.offset(), 0.0);
    }

    #[test]
    fn marquee_wall_clock_wakes_out_of_dwell_and_keeps_single_target_per_frame() {
        let mut mq = Marquee::default();
        let r1 = rect(300., 200., 160., 22.);
        let r2 = rect(300., 240., 160., 22.);
        let t0 = Instant::now();
        mq.observe(10, 84.0, r1);
        // 同帧内其他元素调用 observe 不得覆盖当前目标或重置计时。
        assert_eq!(mq.observe(20, 84.0, r2), 0.0);
        assert_eq!(mq.active_key, Some(10));

        // 休眠 480ms 后唤醒，即使主循环 dt 被截断为 0.1s 也能立即跨过 0.45s 停留段起滚。
        let woke = t0 + Duration::from_millis(480);
        assert!(mq.tick_at(0.1, woke));
        assert!(mq.moving());
        assert!(mq.offset() > 0.0);
    }
}
