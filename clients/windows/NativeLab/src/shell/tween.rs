// 按时间推进悬停与按压，越过目标值后仍保留余下的回弹。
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

/// 长标题悬停就地跑马灯状态：仅在悬停溢出标题时执行有界滑动，移出或完成后立即归零休眠。
#[derive(Default)]
pub struct Marquee {
    active_key: Option<u64>,
    elapsed: f32,
    overflow: f32,
    seen: bool,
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
        let cycle = Self::HOLD_START + scroll_sec + Self::HOLD_END + Self::RETURN_SEC + Self::HOLD_REST;
        (travel, scroll_sec, cycle)
    }

    fn total_duration(&self) -> f32 {
        self.cycle_metrics().2 * Self::MAX_CYCLES as f32
    }

    pub fn begin_frame(&mut self) {
        if !self.seen {
            self.reset();
        }
        self.seen = false;
    }

    pub fn reset(&mut self) {
        self.active_key = None;
        self.elapsed = 0.0;
        self.overflow = 0.0;
        self.seen = false;
    }

    pub fn observe(&mut self, key: u64, overflow: f32) -> f32 {
        if overflow <= 1.0 {
            return 0.0;
        }
        self.seen = true;
        if self.active_key != Some(key) {
            self.active_key = Some(key);
            self.elapsed = 0.0;
            self.overflow = overflow;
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
        let total = cycle * Self::MAX_CYCLES as f32;
        if self.elapsed >= total {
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

    pub fn moving(&self) -> bool {
        self.active_key.is_some()
            && self.overflow > 1.0
            && self.elapsed < self.total_duration() - 0.0005
    }

    pub fn tick(&mut self, dt: f32) {
        if self.moving() {
            self.elapsed = (self.elapsed + dt).min(self.total_duration());
        }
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

    #[test]
    fn marquee_scrolls_bounded_and_stops_immediately_on_leave() {
        let mut mq = Marquee::default();
        assert!(!mq.moving());
        assert_eq!(mq.observe(1, 84.0), 0.0);
        assert!(mq.moving());
        mq.tick(0.45 + 1.0);
        assert!(mq.offset() > 30.0);
        // 超过有界周期后自动收敛，避免空闲停驻持续占 GPU。
        mq.tick(20.0);
        assert!(!mq.moving());
        assert_eq!(mq.offset(), 0.0);
        // 指针移开后下一帧立即归零。
        mq.observe(2, 60.0);
        mq.tick(1.0);
        assert!(mq.moving());
        mq.begin_frame();
        mq.begin_frame();
        assert!(!mq.moving());
        assert_eq!(mq.offset(), 0.0);
    }
}
