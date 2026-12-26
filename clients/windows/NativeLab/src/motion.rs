// 播放舞台的可中断切换、歌词弹簧与滚轮惯性、光学景深及逐字高亮。

use std::collections::VecDeque;
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub y: f32,
    pub scale: f32,
    pub opacity: f32,
    pub bar_opacity: f32,
    pub bar_y: f32,
    pub radius: f32,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            y: 56.0,
            scale: 0.945,
            opacity: 0.0,
            bar_opacity: 1.0,
            bar_y: 0.0,
            radius: 0.0,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Transition {
    #[default]
    Idle,
    Open,
    Drag,
    Return,
    Close,
}

#[derive(Default)]
pub struct Stage {
    pub open: bool,
    pub frame: Frame,
    start: Frame,
    transition: Transition,
    elapsed: f32,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn in_out(t: f32) -> f32 {
    if t < 0.5 {
        4.0 * t.powi(3)
    } else {
        1.0 - 4.0 * (1.0 - t).powi(3)
    }
}

// 对应 WPF BackEase 的 EaseOut 方向，保留末端小幅回弹。
pub(crate) fn back(t: f32, amplitude: f32) -> f32 {
    let u = 1.0 - t;
    out(t) + amplitude * u * (PI * t).sin()
}

impl Stage {
    fn start(&mut self, transition: Transition) {
        self.start = self.frame;
        self.transition = transition;
        self.elapsed = 0.0;
    }

    pub fn set_open(&mut self, open: bool) {
        if self.open == open {
            return;
        }
        self.open = open;
        if open {
            // 只有完全不可见时才重置入场几何；反向操作直接从当前帧接续。
            if self.transition == Transition::Idle {
                self.frame = Frame::default();
            }
            self.start(Transition::Open);
        } else {
            self.start(Transition::Close);
        }
    }

    pub fn drag(&mut self, dy: f32) {
        if !self.open {
            return;
        }
        if self.transition != Transition::Drag {
            self.start(Transition::Drag);
        }
        let dy = dy.max(0.0);
        let ratio = (dy / 420.0).min(1.0);
        self.frame = Frame {
            y: self.start.y + dy * 0.78,
            scale: self.start.scale * (1.0 - ratio * 0.14),
            opacity: self.start.opacity * (1.0 - ratio * 0.24),
            bar_opacity: mix(self.start.bar_opacity, 1.0, (dy / 160.0).min(1.0)),
            bar_y: self.start.bar_y * (1.0 - dy / 140.0).max(0.0),
            radius: (self.start.radius + ratio * 38.0).min(24.0),
        };
    }

    pub fn release(&mut self, dismiss: bool) {
        if dismiss {
            self.set_open(false);
        } else if self.transition == Transition::Drag {
            self.start(Transition::Return);
        }
    }

    pub fn moving(&self) -> bool {
        !matches!(self.transition, Transition::Idle | Transition::Drag)
    }

    pub fn tick(&mut self, dt: f32) {
        if !self.moving() {
            return;
        }
        self.elapsed += dt.max(0.0);
        let progress = |duration: f32| (self.elapsed / duration).min(1.0);
        let a = self.start;
        let duration = match self.transition {
            Transition::Open | Transition::Return => {
                let entering = self.transition == Transition::Open;
                let (duration, amplitude, fade, bar) = if entering {
                    (0.380, 0.11, 0.220, 0.160)
                } else {
                    (0.300, 0.22, 0.200, 0.180)
                };
                let pos = back(progress(duration), amplitude);
                self.frame = Frame {
                    y: mix(a.y, 0.0, pos),
                    scale: mix(a.scale, 1.0, pos),
                    opacity: mix(a.opacity, 1.0, out(progress(fade))),
                    bar_opacity: mix(a.bar_opacity, 0.0, out(progress(bar))),
                    bar_y: mix(a.bar_y, 20.0, out(progress(0.190))),
                    radius: mix(a.radius, 0.0, out(progress(duration))),
                };
                duration
            }
            Transition::Close => {
                let pos = in_out(progress(0.250));
                self.frame = Frame {
                    y: mix(a.y, (a.y + 48.0).max(56.0), pos),
                    scale: mix(a.scale, 0.91, pos),
                    opacity: mix(a.opacity, 0.0, in_out(progress(0.210))),
                    bar_opacity: mix(a.bar_opacity, 1.0, in_out(progress(0.240))),
                    bar_y: mix(a.bar_y, 0.0, back(progress(0.290), 0.22)),
                    radius: a.radius,
                };
                0.290
            }
            _ => return,
        };
        if self.elapsed >= duration {
            self.transition = Transition::Idle;
        }
    }
}

const RESUME_DELAY: f32 = 2.6;
const OMEGA: f32 = 10.5;
const FRICTION: f32 = 4.6;

#[derive(Default, PartialEq)]
enum Scroll {
    #[default]
    Idle,
    Follow,
    Wheel,
    Drag,
    Inertia,
}

#[derive(Default)]
struct Pointer {
    origin: f32,
    offset: f32,
    time: f32,
    idle: f32,
    samples: VecDeque<(f32, f32)>,
}

impl Pointer {
    fn sample(&mut self, y: f32, dt: f32) {
        self.time += dt.max(0.0);
        self.idle = 0.0;
        self.samples.push_back((self.time, y));
        while self.samples.len() > 64
            || (self.samples.len() > 2 && self.time - self.samples[1].0 >= 0.055)
        {
            self.samples.pop_front();
        }
    }

    fn velocity(&self) -> f32 {
        // 以松手前约 55 ms 的指针轨迹估计速度，停住后松手时不再惯性滑动。
        let (Some(&(time, from)), Some(&(_, to))) = (self.samples.front(), self.samples.back())
        else {
            return 0.0;
        };
        let dt = self.time - time;
        if dt < 0.006 || self.idle > 0.090 {
            return 0.0;
        }
        ((from - to) / dt).clamp(-3200.0, 3200.0)
    }
}

pub struct Lyrics {
    pub offset: f32,
    pub manual: bool,
    mode: Scroll,
    max: f32,
    target: f32,
    velocity: f32,
    resume: f32,
    clarity: f32,
    playing: bool,
    pointer: Option<Pointer>,
}

impl Default for Lyrics {
    fn default() -> Self {
        Self {
            offset: 0.0,
            manual: false,
            mode: Scroll::Idle,
            max: f32::MAX,
            target: 0.0,
            velocity: 0.0,
            resume: 0.0,
            clarity: 0.0,
            playing: true,
            pointer: None,
        }
    }
}

impl Lyrics {
    pub fn reset(&mut self, offset: f32) {
        *self = Self {
            offset: offset.max(0.0),
            playing: self.playing,
            ..Self::default()
        };
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
    }

    pub fn moving(&self) -> bool {
        self.mode != Scroll::Idle
            || self.manual && (self.playing || self.resume > 0.0)
            || self.clarity != if self.manual { 1.0 } else { 0.0 }
    }

    pub fn wheel(&mut self, delta_rows: f32, row_height: f32) {
        if delta_rows == 0.0 || self.pointer.is_some() {
            return;
        }
        let base = if self.mode == Scroll::Wheel {
            self.target
        } else {
            self.offset
        };
        self.target = (base + delta_rows * row_height).clamp(0.0, self.max);
        self.mode = Scroll::Wheel;
        self.manual = true;
        self.resume = RESUME_DELAY;
        self.velocity = 0.0;
    }

    pub fn start_drag(&mut self, y: f32) {
        let mut pointer = Pointer {
            origin: y,
            offset: self.offset,
            ..Pointer::default()
        };
        pointer.sample(y, 0.0);
        self.pointer = Some(pointer);
    }

    pub fn drag(&mut self, y: f32, elapsed_seconds: f32) {
        let Some(pointer) = &mut self.pointer else {
            return;
        };
        pointer.sample(y, elapsed_seconds);
        let dy = y - pointer.origin;
        if self.mode != Scroll::Drag && dy.abs() < 5.0 {
            return;
        }
        self.mode = Scroll::Drag;
        self.manual = true;
        self.offset = (pointer.offset - dy).clamp(0.0, self.max);
        self.velocity = 0.0;
    }

    pub fn end_drag(&mut self) {
        let Some(pointer) = self.pointer.take() else {
            return;
        };
        if self.mode != Scroll::Drag {
            return;
        }
        self.velocity = pointer.velocity();
        if self.velocity.abs() > 36.0 {
            self.mode = Scroll::Inertia;
        } else {
            self.stop();
        }
        self.resume = RESUME_DELAY;
    }

    fn stop(&mut self) {
        self.velocity = 0.0;
        self.mode = Scroll::Idle;
    }

    pub fn tick(&mut self, dt: f32, target_offset: f32, max_offset: f32) {
        self.max = max_offset.max(0.0);
        self.offset = self.offset.min(self.max);
        self.target = self.target.min(self.max);
        let mut dt = dt.max(0.0);
        if let Some(pointer) = &mut self.pointer {
            pointer.idle += dt;
        }
        if self.manual && self.mode != Scroll::Drag {
            let wait = self.resume.min(dt);
            self.resume -= wait;
            if self.resume <= 0.0 && self.playing {
                // 一帧跨过恢复时刻时，先按浏览状态运动到计时终点，再切回当前句。
                self.advance(wait, target_offset);
                self.manual = false;
                dt -= wait;
                self.stop();
            }
        }
        self.advance(dt, target_offset);
        // 按下后尚未达到拖动阈值，跟随动画仍可继续，接管时从已经显示的位置起算。
        if self.mode != Scroll::Drag {
            if let Some(pointer) = &mut self.pointer {
                pointer.offset = self.offset;
            }
        }
    }

    fn advance(&mut self, dt: f32, target_offset: f32) {
        let (clarity, rate) = if self.manual { (1.0, 14.0) } else { (0.0, 6.5) };
        self.clarity = mix(clarity, self.clarity, (-dt * rate).exp());
        if (self.clarity - clarity).abs() < 0.004 {
            self.clarity = clarity;
        }

        if !self.manual {
            self.target = target_offset.clamp(0.0, self.max);
            if self.offset != self.target {
                self.mode = Scroll::Follow;
            }
        }
        let diff = self.target - self.offset;
        match self.mode {
            Scroll::Follow => {
                // 临界阻尼方程的解析解保留换句瞬间的速度，避免跨刷新率时积分步长不同。
                let decay = (-OMEGA * dt).exp();
                let step = (self.velocity - OMEGA * diff) * dt;
                self.offset = (self.target + (step - diff) * decay).clamp(0.0, self.max);
                self.velocity = (self.velocity - OMEGA * step) * decay;
                if (self.target - self.offset).abs() < 0.35 && self.velocity.abs() < 4.0 {
                    self.offset = self.target;
                    self.stop();
                }
            }
            Scroll::Wheel => {
                let last = self.offset;
                self.offset += diff * (1.0 - (-15.0 * dt).exp());
                if diff.abs() < 0.35 || (last == self.offset && dt > 0.) {
                    self.offset = self.target;
                    self.stop();
                }
            }
            Scroll::Inertia => {
                let decay = (-FRICTION * dt).exp();
                self.offset =
                    (self.offset + self.velocity * (1.0 - decay) / FRICTION).clamp(0.0, self.max);
                self.velocity *= decay;
                if self.velocity.abs() < 12.0 || self.offset == 0.0 || self.offset == self.max {
                    self.stop();
                }
            }
            Scroll::Idle | Scroll::Drag => {}
        }
    }

    /// 按与聚焦带的行距返回当前渲染缩放、透明度、模糊半径，避免行高变化打断滚动。
    pub fn focus(&self, distance: f32, active: bool) -> (f32, f32, f32) {
        let d = distance.abs();
        let weight = (-d * d * 1.45).exp();
        let scale = mix(
            0.91 + 0.23 * (-d * 0.95).exp(),
            0.92 + 0.16 * (-d * 0.98).exp(),
            self.clarity,
        );
        let falloff = (-d * 0.56).exp();
        let opacity = if active {
            0.76 + 0.24 * weight
        } else {
            0.08 + 0.50 * falloff + 0.42 * weight
        };
        let opacity = mix(opacity, 0.14 + 0.46 * falloff + 0.38 * weight, self.clarity);
        let blur = if active {
            ((d - 0.38).max(0.0).powf(1.08) * 1.55).min(4.8)
        } else {
            ((d - 0.12).max(0.0).powf(1.08) * 1.85).min(7.6)
        };
        let browse = ((d - 0.20).max(0.0).powf(1.06) * 1.52).min(6.4);
        let blur = mix(blur, browse, self.clarity);
        (scale, opacity, if blur <= 0.08 { 0.0 } else { blur })
    }
}

/// 逐行 LRC 根据字数限制演唱时长，防止长间奏拖慢最后几字的高亮。
pub fn sung_cursor(chars: usize, elapsed: f32, duration: f32) -> f32 {
    let count = chars as f32;
    let estimate = (count * 0.340).clamp(1.2, 6.2);
    let span = duration.clamp(0.3, estimate);
    count * (elapsed / span).clamp(0.0, 1.0)
}

pub fn illumination(index: usize, cursor: f32) -> f32 {
    if cursor <= 0.005 {
        0.0
    } else if index == 0 {
        cursor.min(1.0)
    } else {
        ((cursor - index as f32 + 0.35) / 1.35).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
