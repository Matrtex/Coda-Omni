// 使用上一帧的命中区域驱动微动效，指针中途移开时从已显示值反向过渡。
use crate::{
    model::{Action, Model},
    paint::{inside, rect, Rect},
    shell::{Panel, Tween},
};
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Button,
    Glass,
    Album,
    Card,
    Row,
    Grab,
    Quality,
    Cover,
}
struct Entry {
    kind: Kind,
    action: Action,
    r: Rect,
    hover: Tween,
    press: Tween,
    seen: bool,
}
#[derive(Default)]
pub struct Interactions {
    active: Vec<Entry>,
    pub strength: f32,
    pub volume_idle: f32,
    pub hud: f32,
    pub last: f32,
    pub blend: Vec<(usize, f32)>,
}
impl Interactions {
    pub fn moving(&self) -> bool {
        self.strength > 0.001
            || self.hud > 0.
            || self.volume_idle > 0.
            || self
                .active
                .iter()
                .any(|e| e.hover.active() || e.press.active())
    }
    pub fn begin(&mut self) {
        self.active.retain(|e| e.seen);
        for e in &mut self.active {
            e.seen = false;
        }
    }
    pub fn interrupt(&mut self, id: usize, t: f32) {
        if t >= 0.999 || self.blend.is_empty() {
            self.blend.clear();
            self.blend.push((id, 1.));
            return;
        }
        for (_, weight) in &mut self.blend {
            *weight *= 1. - t;
        }
        if let Some((_, weight)) = self.blend.iter_mut().find(|e| e.0 == id) {
            *weight += t;
        } else {
            self.blend.push((id, t));
        }
        self.blend.retain(|v| v.1 > 0.001);
        if self.blend.len() > 8 {
            self.blend.remove(0);
        }
    }
}
pub fn scaled(r: Rect, scale: f32, dy: f32) -> Rect {
    let w = r.right - r.left;
    let h = r.bottom - r.top;
    rect(
        r.left + w * (1. - scale) * 0.5,
        r.top + h * (1. - scale) * 0.5 + dy,
        w * scale,
        h * scale,
    )
}
impl Model {
    pub fn effect(&mut self, kind: Kind, a: Action, r: Rect) -> (Rect, f32, f32) {
        let state = &mut self.shell.micro;
        let current = state
            .active
            .iter_mut()
            .find(|v| v.action == a && v.kind == kind && !v.seen);
        let (h, d) = if let Some(e) = current {
            e.r = r;
            e.seen = true;
            (e.hover.v, e.press.v)
        } else {
            state.active.push(Entry {
                kind,
                action: a,
                r,
                hover: Tween::default(),
                press: Tween::default(),
                seen: true,
            });
            (0., 0.)
        };
        let (factor, dy) = match kind {
            Kind::Button => (1. + 0.035 * h - 0.075 * d, 0.),
            Kind::Glass => (1. + 0.032 * h - 0.067 * d, -1.2 * h),
            Kind::Album => (1. + 0.034 * h, -4.5 * h),
            Kind::Card => (1. + 0.028 * h, -5.5 * h),
            Kind::Row => (1. + 0.012 * h, -1.2 * h),
            Kind::Grab => (1. + 0.18 * h, 0.),
            Kind::Quality => (1. + 0.07 * h, 0.),
            Kind::Cover => (0.76 + 0.24 * h, 0.),
        };
        (scaled(r, factor, dy), h, d)
    }
    pub fn motion_tick(&mut self, dt: f32) {
        let press = self
            .hotspots
            .iter()
            .find_map(|(_, a)| self.pressed(*a).then_some(*a));
        let volume = self.media.volume();
        let mut close = false;
        let s = &mut self.shell;
        let micro = &mut s.micro;
        if s.panel == Some(Panel::Volume) && !s.leaving {
            let over = s.bar.is_some_and(|r| {
                inside(
                    rect(r.right - 230., r.top - 62., 245., 128.),
                    self.cursor.0,
                    self.cursor.1,
                )
            });
            if over || press == Some(Action::Volume) {
                micro.volume_idle = 0.;
            } else {
                micro.volume_idle += dt;
                close = micro.volume_idle > 1.65;
            }
        } else {
            micro.volume_idle = 0.;
        }
        if micro.last != volume && (press == Some(Action::Volume) || s.panel == Some(Panel::Volume))
        {
            micro.hud = 0.95;
        }
        micro.last = volume;
        micro.hud = (micro.hud - dt).max(0.);
        micro.strength = (micro.strength - dt * 4.6).max(0.);
        let f = self.stage.frame;
        for e in &mut micro.active {
            let (enter, exit) = match e.kind {
                Kind::Album => (0.30, 0.24),
                Kind::Card => (0.32, 0.26),
                Kind::Grab => (0.22, 0.20),
                Kind::Quality | Kind::Cover => (0.22, 0.18),
                _ => (0.26, 0.22),
            };
            let mut x = self.cursor.0;
            let mut y = self.cursor.1;
            if self.stage.open && s.panel.is_none() {
                if let Some(area) = s.area {
                    x = (x - area.right * 0.5 * (1. - f.scale)) / f.scale;
                    y = (y - (s.bar.map_or(0., |r| r.bottom + 16.)) * 0.5 * (1. - f.scale) - f.y)
                        / f.scale;
                }
            }
            let hot =
                inside(e.r, x, y) && e.seen && self.hotspots.iter().any(|(_, a)| *a == e.action);
            e.hover.step(hot, dt, enter, exit);
            e.press.step(hot && press == Some(e.action), dt, 0.1, 0.18);
        }
        if close {
            self.hide_panel();
        }
    }
}
