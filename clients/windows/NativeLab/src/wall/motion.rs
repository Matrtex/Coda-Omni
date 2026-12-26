// 沿用正式版八点速度采样、惯性衰减、悬停暂停和静置后的二维缓慢漂移。
use std::{collections::VecDeque, time::Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};

type Point = (f32, f32);

pub struct Glide {
    samples: VecDeque<(Instant, Point)>,
    direction: Point,
    factor: f32,
    idle: f32,
    cooldown: f32,
    pub(super) hovering: bool,
}

impl Default for Glide {
    fn default() -> Self {
        Self {
            samples: VecDeque::with_capacity(8),
            direction: (-0.848, -0.530),
            factor: 0.,
            idle: 2.4,
            cooldown: 0.,
            hovering: false,
        }
    }
}

impl Glide {
    pub fn start(&mut self, x: f32, y: f32) {
        self.samples.clear();
        self.sample(x, y);
        self.factor = 0.;
        self.hovering = false;
    }
    pub fn sample(&mut self, x: f32, y: f32) {
        if self.samples.len() == 8 {
            self.samples.pop_front();
        }
        self.samples.push_back((Instant::now(), (x, y)));
    }
    pub fn hover(&mut self, inside: bool) {
        self.idle = 0.;
        self.hovering = inside;
    }
    fn speed(&self) -> Point {
        let Some(&(latest, p)) = self.samples.back() else {
            return (0., 0.);
        };
        let mut anchor = None;
        for &(time, point) in self.samples.iter().rev().skip(1) {
            let elapsed = latest.saturating_duration_since(time).as_secs_f32();
            if elapsed > 0.095 {
                break;
            }
            anchor = Some((point, elapsed));
            if elapsed >= 0.032 {
                break;
            }
        }
        let Some((prior, dt)) = anchor.filter(|(_, dt)| *dt >= 0.004) else {
            return (0., 0.);
        };
        (
            ((p.0 - prior.0) / dt).clamp(-3400., 3400.),
            ((p.1 - prior.1) / dt).clamp(-3400., 3400.),
        )
    }
    fn direction(&mut self, v: Point) {
        let magnitude = v.0.hypot(v.1);
        if magnitude > 20. {
            self.direction = (v.0 / magnitude, v.1 / magnitude);
        }
    }
    pub fn release(&mut self, origin: Point, point: Point, thrown: bool) -> Point {
        self.cooldown = 0.8;
        self.sample(point.0, point.1);
        let velocity = self.speed();
        self.samples.clear();
        if thrown && velocity.0.hypot(velocity.1) > 55. {
            self.direction(velocity);
            velocity
        } else {
            if thrown {
                self.direction(((point.0 - origin.0) * 4., (point.1 - origin.1) * 4.));
            }
            (0., 0.)
        }
    }
    pub fn wheel(&mut self, rows: f32, velocity: &mut Point) {
        let horizontal = unsafe { GetKeyState(VK_SHIFT.0 as i32) < 0 };
        self.wheel_axis(rows, velocity, horizontal);
    }
    pub fn wheel_axis(&mut self, rows: f32, velocity: &mut Point, horizontal: bool) {
        let axis = if horizontal {
            &mut velocity.0
        } else {
            &mut velocity.1
        };
        *axis = (*axis - rows * 120. * 2.6).clamp(-2800., 2800.);
        self.direction(*velocity);
        self.factor = 0.;
        self.hovering = false;
    }
    pub fn advance(&mut self, dt: f32, offset: &mut Point, v: &mut Point, inside: bool) {
        let dt = dt.clamp(0., 0.05);
        self.cooldown = (self.cooldown - dt).max(0.);
        self.idle += dt;
        if v.0.hypot(v.1) > 0. {
            let damp = (-3.8 * dt).exp();
            // 对指数衰减积分，避免相同的甩动在不同刷新率下行程不同。
            let travel = (1. - damp) / 3.8;
            offset.0 += v.0 * travel;
            offset.1 += v.1 * travel;
            v.0 *= damp;
            v.1 *= damp;
            self.hovering = false;
            if v.0.hypot(v.1) < 18.4 {
                self.direction(*v);
                *v = (0., 0.);
                self.factor = if inside { 0.25 } else { 1. };
            }
            return;
        }
        let resume = self.cooldown == 0. && (!inside || self.idle >= 2.4);
        self.factor += (if resume { 1. } else { 0. } - self.factor) * (1. - (-3.2 * dt).exp());
        if self.factor > 0.35 && resume {
            self.hovering = false;
        }
        if self.factor > 0.002 {
            offset.0 += self.direction.0 * 16. * self.factor * dt;
            offset.1 += self.direction.1 * 16. * self.factor * dt;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn quick_drag_and_stale_release() {
        let now = Instant::now();
        let mut g = Glide::default();
        g.samples.push_back((now, (10., 10.)));
        g.samples
            .push_back((now + Duration::from_millis(36), (60., -190.)));
        let (x, y) = g.speed();
        assert!((x - 1388.889).abs() < 0.01);
        assert_eq!(y, -3400.);
        g.samples
            .push_back((now + Duration::from_millis(180), (60., -190.)));
        assert_eq!(g.speed(), (0., 0.));
    }

    #[test]
    fn drift_is_smooth_and_waits_for_idle() {
        let mut g = Glide::default();
        let (mut p, mut v) = ((0., 0.), (0., 0.));
        g.hover(true);
        for _ in 0..200 {
            g.advance(0.01, &mut p, &mut v, true);
        }
        assert_eq!(p, (0., 0.));
        for _ in 0..200 {
            g.advance(0.01, &mut p, &mut v, true);
        }
        assert!(p.0 < -16. && p.1 < -10.);
        assert!(!g.hovering);
    }
}
