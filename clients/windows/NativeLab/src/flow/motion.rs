// 封面流二阶弹簧阻尼滑轨、连续滚轮惯性、边界回弹、拖拽抛滑与按钮卡片微动画。
use std::collections::VecDeque;
use std::f32::consts::PI;

const OMEGA_SETTLE: f32 = 15.5;
const ZETA_SETTLE: f32 = 0.78;
const ZETA_BURST: f32 = 0.90;
const OMEGA_EDGE: f32 = 18.0;
const ZETA_EDGE: f32 = 0.74;
const BURST_WINDOW: f32 = 0.18;
const MAX_VELOCITY: f32 = 22.0;
const MAX_DRAG_OVERSHOOT: f32 = 0.34;
const TEXT_DURATION: f32 = 0.22;

/// 对应 WPF BackEase (EaseOut)，用于按钮与卡片微弹悬停。
pub(super) fn back_ease_out(t: f32, amplitude: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let u = 1. - t;
    1. - u.powi(3) + amplitude * u * (PI * t).sin()
}

/// 对应 WPF CubicEase (EaseOut)，用于平滑退场与文字切换。
pub(super) fn cubic_ease_out(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    1. - (1. - t).powi(3)
}

/// 解析二阶阻尼谐振子推进，跨 60/120/144/240Hz 刷新率保持完全一致的轨迹与回弹。
pub(super) fn step_spring(
    pos: f32,
    vel: f32,
    target: f32,
    omega: f32,
    zeta: f32,
    dt: f32,
) -> (f32, f32) {
    let x0 = pos - target;
    if dt <= 0. {
        return (pos, vel);
    }
    if zeta < 1. - 1e-4 {
        let wd = omega * (1. - zeta * zeta).sqrt();
        let decay = (-zeta * omega * dt).exp();
        let (sin, cos) = (wd * dt).sin_cos();
        let c1 = x0;
        let c2 = (vel + zeta * omega * x0) / wd;
        let x = decay * (c1 * cos + c2 * sin);
        let v = decay * ((c2 * wd - c1 * zeta * omega) * cos - (c1 * wd + c2 * zeta * omega) * sin);
        (target + x, v)
    } else {
        let decay = (-omega * dt).exp();
        let c2 = vel + omega * x0;
        let x = decay * (x0 + c2 * dt);
        let v = decay * (c2 - omega * (x0 + c2 * dt));
        (target + x, v)
    }
}

/// 单个可逆微交互补间，悬停进入带 BackEase 微回弹，退出平滑回落。
#[derive(Clone, Copy)]
struct ReboundTween {
    value: f32,
    start: f32,
    target: f32,
    t: f32,
}

impl Default for ReboundTween {
    fn default() -> Self {
        Self {
            value: 0.,
            start: 0.,
            target: 0.,
            t: 1.,
        }
    }
}

impl ReboundTween {
    fn set_target(&mut self, on: bool) {
        let goal = if on { 1. } else { 0. };
        if (goal - self.target).abs() > 1e-4 {
            self.start = self.value;
            self.target = goal;
            self.t = 0.;
        }
    }

    fn step(&mut self, dt: f32, enter: f32, exit: f32, amplitude: f32) {
        if self.t >= 1. {
            self.value = self.target;
            return;
        }
        let duration = if self.target > 0.5 { enter } else { exit };
        self.t = (self.t + dt / duration.max(0.01)).min(1.);
        let eased = if self.target > 0.5 && amplitude > 0. {
            back_ease_out(self.t, amplitude)
        } else {
            cubic_ease_out(self.t)
        };
        self.value = self.start + (self.target - self.start) * eased;
        if self.t >= 1. {
            self.value = self.target;
        }
    }

    fn active(&self) -> bool {
        self.t < 1.
    }

    fn reset(&mut self) {
        *self = Self::default();
    }
}

/// 对应 CodaButtons.xaml 的胶囊按钮微动画状态（悬停微弹上浮 + 按压轻缩 + 玻璃光泽）。
#[derive(Clone, Copy, Default)]
pub(super) struct ButtonMotion {
    hover: ReboundTween,
    press: ReboundTween,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ButtonPose {
    pub(super) scale: f32,
    pub(super) dy: f32,
    pub(super) glow: f32,
    pub(super) opacity: f32,
}

impl ButtonMotion {
    pub(super) fn set(&mut self, hovered: bool, pressed: bool) {
        self.hover.set_target(hovered);
        self.press.set_target(pressed);
    }

    pub(super) fn tick(&mut self, dt: f32, primary: bool) {
        if primary {
            self.hover.step(dt, 0.26, 0.22, 0.36);
        } else {
            self.hover.step(dt, 0.25, 0.20, 0.34);
        }
        self.press.step(dt, 0.10, 0.16, 0.);
    }

    pub(super) fn active(&self) -> bool {
        self.hover.active() || self.press.active()
    }

    pub(super) fn pose(&self, primary: bool) -> ButtonPose {
        let h = self.hover.value;
        let p = self.press.value.clamp(0., 1.);
        if primary {
            let hover_scale = 1. + 0.035 * h;
            let scale = hover_scale + (0.96 - hover_scale) * p;
            let dy = -1.5 * h * (1. - p);
            let opacity = (1. - 0.06 * h.clamp(0., 1.)) * (1. - 0.06 * p);
            ButtonPose {
                scale,
                dy,
                glow: 0.,
                opacity,
            }
        } else {
            let hover_scale = 1. + 0.032 * h;
            let scale = hover_scale + (0.965 - hover_scale) * p;
            let dy = -1.2 * h * (1. - p);
            let h_clamped = h.clamp(0., 1.);
            let glow = (0.68 * h_clamped * (1. - p) + 0.95 * p).clamp(0., 1.);
            let opacity = 1. - 0.12 * p;
            ButtonPose {
                scale,
                dy,
                glow,
                opacity,
            }
        }
    }

    pub(super) fn reset(&mut self) {
        self.hover.reset();
        self.press.reset();
    }
}

/// 卡片悬停与按压的轻量 3D 触感状态。
#[derive(Clone, Copy, Default)]
pub(super) struct CardPose {
    pub(super) hover: f32,
    pub(super) press: f32,
}

#[derive(Clone, Copy)]
struct CardEntry {
    index: usize,
    hover: ReboundTween,
    press: ReboundTween,
}

/// 底部标题与元信息随唱片切换时的柔顺滑入淡变过渡。
pub(super) struct TextSwap {
    pub(super) old_title: String,
    pub(super) old_meta: String,
    pub(super) direction: f32,
    pub(super) progress: f32,
}

impl Default for TextSwap {
    fn default() -> Self {
        Self {
            old_title: String::new(),
            old_meta: String::new(),
            direction: 0.,
            progress: 1.,
        }
    }
}

impl TextSwap {
    pub(super) fn trigger(&mut self, old_title: String, old_meta: String, direction: f32) {
        if old_title.is_empty() {
            return;
        }
        self.old_title = old_title;
        self.old_meta = old_meta;
        self.direction = if direction < 0. { -1. } else { 1. };
        self.progress = 0.;
    }

    pub(super) fn tick(&mut self, dt: f32) {
        if self.progress < 1. {
            self.progress = (self.progress + dt / TEXT_DURATION).min(1.);
            if self.progress >= 1. {
                self.old_title.clear();
                self.old_meta.clear();
            }
        }
    }

    pub(super) fn active(&self) -> bool {
        self.progress < 1.
    }

    pub(super) fn reset(&mut self) {
        self.old_title.clear();
        self.old_meta.clear();
        self.direction = 0.;
        self.progress = 1.;
    }
}

/// 聚合封面流滑轨速度、连续滚轮惯性、拖拽采样、卡片与按钮微动画状态。
pub(super) struct Motion {
    pub(super) velocity: f32,
    pub(super) clock: f32,
    burst_timer: f32,
    burst_dir: i32,
    drag_samples: VecDeque<(f32, f32)>,
    drag_raw: f32,
    pub(super) buttons: [ButtonMotion; 4],
    cards: Vec<CardEntry>,
    pub(super) text: TextSwap,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            velocity: 0.,
            clock: 0.,
            burst_timer: 0.,
            burst_dir: 0,
            drag_samples: VecDeque::with_capacity(8),
            drag_raw: 0.,
            buttons: [ButtonMotion::default(); 4],
            cards: Vec::new(),
            text: TextSwap::default(),
        }
    }
}

impl Motion {
    pub(super) fn moving(&self, visual: f32, active: usize, dragging: bool) -> bool {
        (!dragging && ((visual - active as f32).abs() > 0.0012 || self.velocity.abs() > 0.015))
            || self.text.active()
            || self.buttons.iter().any(ButtonMotion::active)
            || self
                .cards
                .iter()
                .any(|c| c.hover.active() || c.press.active())
    }

    /// 连续滚轮或按键步进：同向快滚保留动量，边界触发轻柔回弹。
    pub(super) fn on_step(&mut self, requested: i32, moved: i32, at_edge: bool) {
        if requested == 0 {
            return;
        }
        let dir = requested.signum();
        if at_edge {
            self.burst_timer = 0.;
            self.burst_dir = 0;
            self.velocity = (self.velocity * 0.35 + dir as f32 * 3.6).clamp(-5.5, 5.5);
            return;
        }
        let consecutive = self.burst_timer > 0. && self.burst_dir == dir;
        self.burst_timer = BURST_WINDOW;
        self.burst_dir = dir;
        if consecutive {
            let boost = moved as f32 * 4.2;
            self.velocity = (self.velocity + boost).clamp(-MAX_VELOCITY, MAX_VELOCITY);
        } else if self.velocity.signum() == (moved as f32).signum() && self.velocity.abs() > 0.5 {
            self.velocity = (self.velocity + moved as f32 * 2.2).clamp(-MAX_VELOCITY, MAX_VELOCITY);
        }
    }

    pub(super) fn begin_drag(&mut self, visual: f32) {
        self.drag_raw = visual;
        self.drag_samples.clear();
        self.velocity = 0.;
        self.burst_timer = 0.;
    }

    /// 拖拽时允许超出边界产生橡胶阻尼，记录近期帧位移供松手抛滑。
    pub(super) fn drag(&mut self, delta_cards: f32, max_index: f32) -> f32 {
        self.drag_raw += delta_cards;
        self.drag_samples.push_back((self.clock, delta_cards));
        while self.drag_samples.len() > 10
            || (self.drag_samples.len() > 2 && self.clock - self.drag_samples[1].0 >= 0.085)
        {
            self.drag_samples.pop_front();
        }
        rubber_band(self.drag_raw, 0., max_index)
    }

    /// 松手时按近期指针轨迹计算抛滑速度与落点，停顿后松手直接吸附当前卡片。
    pub(super) fn release(&mut self, visual: f32, max_index: f32) -> usize {
        let mut vel = 0.0f32;
        if self.drag_samples.len() >= 2 {
            let first_t = self.drag_samples.front().unwrap().0;
            let last_t = self.drag_samples.back().unwrap().0;
            let span = last_t - first_t;
            let idle = self.clock - last_t;
            if span >= 0.008 && idle <= 0.075 {
                let sum: f32 = self.drag_samples.iter().map(|(_, d)| *d).sum();
                vel = (sum / span).clamp(-16., 16.);
            }
        }
        self.drag_samples.clear();
        let clamped = visual.clamp(0., max_index);
        if (visual - clamped).abs() > 0.001 {
            // 超出首尾边界时仅回弹归位，不再叠加反向甩出。
            self.velocity = vel * 0.25;
            clamped.round_ties_even() as usize
        } else if vel.abs() > 1.25 {
            self.velocity = vel;
            (visual + vel * 0.16).clamp(0., max_index).round_ties_even() as usize
        } else {
            self.velocity = vel * 0.35;
            clamped.round_ties_even() as usize
        }
    }

    pub(super) fn sync_buttons(&mut self, states: [(bool, bool); 4]) {
        for (btn, (hovered, pressed)) in self.buttons.iter_mut().zip(states) {
            btn.set(hovered, pressed);
        }
    }

    pub(super) fn sync_card_pointer(&mut self, hovered: Option<usize>, pressed: Option<usize>) {
        for index in [hovered, pressed].into_iter().flatten() {
            if !self.cards.iter().any(|c| c.index == index) {
                self.cards.push(CardEntry {
                    index,
                    hover: ReboundTween::default(),
                    press: ReboundTween::default(),
                });
            }
        }
        for entry in &mut self.cards {
            entry.hover.set_target(hovered == Some(entry.index));
            entry.press.set_target(pressed == Some(entry.index));
        }
    }

    pub(super) fn card_pose(&self, index: usize) -> CardPose {
        self.cards
            .iter()
            .find(|c| c.index == index)
            .map_or(CardPose::default(), |c| CardPose {
                hover: c.hover.value,
                press: c.press.value.clamp(0., 1.),
            })
    }

    /// 随高速翻阅产生的轻柔 3D 惯性偏航角，静止时严格归零。
    pub(super) fn velocity_tilt(&self) -> f32 {
        if self.velocity.abs() < 0.15 {
            0.
        } else {
            (self.velocity * 0.72).clamp(-6.0, 6.0)
        }
    }

    pub(super) fn tick(
        &mut self,
        dt: f32,
        visual: &mut f32,
        active: usize,
        max_index: f32,
        dragging: bool,
    ) {
        let dt = dt.clamp(0., 0.05);
        self.clock += dt;
        self.burst_timer = (self.burst_timer - dt).max(0.);
        if self.burst_timer == 0. {
            self.burst_dir = 0;
        }
        self.text.tick(dt);
        for (i, btn) in self.buttons.iter_mut().enumerate() {
            btn.tick(dt, i == 1);
        }
        for entry in &mut self.cards {
            entry.hover.step(dt, 0.26, 0.22, 0.28);
            entry.press.step(dt, 0.10, 0.16, 0.);
        }
        self.cards.retain(|c| {
            c.hover.active()
                || c.press.active()
                || c.hover.value.abs() > 1e-4
                || c.press.value.abs() > 1e-4
        });
        if dragging || dt <= 0. {
            return;
        }
        let target = active as f32;
        if (*visual - target).abs() < 0.0012 && self.velocity.abs() < 0.015 {
            *visual = target;
            self.velocity = 0.;
            return;
        }
        let outside = *visual < -0.001 || *visual > max_index + 0.001;
        let (omega, zeta) = if outside {
            (OMEGA_EDGE, ZETA_EDGE)
        } else if self.burst_timer > 0. && (*visual - target).abs() > 0.65 {
            (OMEGA_SETTLE, ZETA_BURST)
        } else {
            (OMEGA_SETTLE, ZETA_SETTLE)
        };
        let (next_pos, next_vel) = step_spring(*visual, self.velocity, target, omega, zeta, dt);
        *visual = next_pos.clamp(-MAX_DRAG_OVERSHOOT, max_index + MAX_DRAG_OVERSHOOT);
        self.velocity = next_vel.clamp(-MAX_VELOCITY, MAX_VELOCITY);
        if (*visual - target).abs() < 0.0012 && self.velocity.abs() < 0.015 {
            *visual = target;
            self.velocity = 0.;
        }
    }

    pub(super) fn suspend(&mut self) {
        self.velocity = 0.;
        self.burst_timer = 0.;
        self.burst_dir = 0;
        self.drag_samples.clear();
        self.cards.clear();
        self.text.reset();
        for btn in &mut self.buttons {
            btn.reset();
        }
    }
}

fn rubber_band(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        let over = min - value;
        min - (over / (1. + over * 3.2)).min(MAX_DRAG_OVERSHOOT)
    } else if value > max {
        let over = value - max;
        max + (over / (1. + over * 3.2)).min(MAX_DRAG_OVERSHOOT)
    } else {
        value
    }
}
