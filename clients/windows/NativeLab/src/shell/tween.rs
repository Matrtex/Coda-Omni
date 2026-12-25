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
