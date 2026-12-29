// 使用上一帧的命中区域驱动微动效，指针中途移开时从已显示值反向过渡。
use crate::{
    model::{Action, Model},
    paint::{inside, rect, Rect},
    shell::{Panel, Tween},
};
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Button,
    Circle,
    ArtistPlay,
    ArtistSide,
    Caption,
    Nav,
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
    pulse: f32,
}
#[derive(Default)]
pub struct Interactions {
    active: Vec<Entry>,
    pub marquee: crate::shell::Marquee,
    pub strength: f32,
    pub volume_idle: f32,
    pub hud: f32,
    pub last: f32,
    pub blend: Vec<(usize, f32)>,
    resting_bake: bool,
}
impl Interactions {
    pub fn set_resting_bake(&mut self, resting: bool) {
        self.resting_bake = resting;
    }
    pub fn moving(&self) -> bool {
        self.high_refresh_moving() || self.marquee.moving()
    }
    /// 区分交互高刷微动效与纯背景跑马灯：悬停/按压弹簧保持原生高刷，跑马灯允许降档至 60 Hz。
    pub fn high_refresh_moving(&self) -> bool {
        self.strength > 0.001
            || self.hud > 0.
            || self.volume_idle > 0.
            || self
                .active
                .iter()
                .any(|e| e.hover.active() || e.press.active() || e.pulse > 0.)
    }
    pub fn begin(&mut self) {
        self.marquee.begin_frame();
        self.active.retain(|e| e.seen);
        for e in &mut self.active {
            e.seen = false;
        }
    }
    /// 检测指定区域内是否有正在播放悬停/按压过渡的交互元素（`begin()` 已在帧首裁剪过期条目）。
    pub fn moving_in(&self, zone: Rect) -> bool {
        self.active.iter().any(|e| {
            (e.hover.active() || e.press.active() || e.pulse > 0.)
                && e.r.right > zone.left
                && e.r.left < zone.right
                && e.r.bottom > zone.top
                && e.r.top < zone.bottom
        })
    }
    /// 保留指定区域内的交互条目，避免跳过侧栏或命中行缓存时被下一帧 `begin()` 误回收。
    pub fn keep_in(&mut self, zone: Rect) {
        for e in &mut self.active {
            if e.r.right > zone.left
                && e.r.left < zone.right
                && e.r.bottom > zone.top
                && e.r.top < zone.bottom
            {
                e.seen = true;
            }
        }
    }
    /// 检测指针移动是否跨越任意可见交互元素的命中边界（含共享 Action 的封面缩略图）。
    pub fn hover_target_changed(&self, old: (f32, f32), new: (f32, f32)) -> bool {
        self.active
            .iter()
            .any(|e| e.seen && inside(e.r, old.0, old.1) != inside(e.r, new.0, new.1))
    }
    /// 仅哈希当前悬停或处于活动态的语义交互状态，消除原始光标像素坐标对静态缓存键的抖动（`begin()` 已裁剪过期条目）。
    pub fn hash_hover(&self, x: f32, y: f32, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.marquee.hash_state(h);
        for (idx, e) in self.active.iter().enumerate() {
            let over = inside(e.r, x, y);
            if over || e.hover.v > 0.001 || e.press.v > 0.001 {
                (
                    idx,
                    e.kind as u8,
                    e.action,
                    over,
                    e.hover.v.to_bits(),
                    e.press.v.to_bits(),
                )
                    .hash(h);
            }
        }
    }
    /// 仅哈希与给定玻璃取景区（含模糊外扩边距）相交的活动交互元素（`begin()` 已裁剪过期条目，帧首/帧中均可调用）。
    pub fn hash_hover_overlapping(
        &self,
        zones: [Option<Rect>; 2],
        pad: f32,
        x: f32,
        y: f32,
        h: &mut impl std::hash::Hasher,
    ) {
        use std::hash::Hash;
        if let Some(mr) = self.marquee.active_rect() {
            let overlaps_marquee = zones.into_iter().flatten().any(|z| {
                mr.right > z.left - pad
                    && mr.left < z.right + pad
                    && mr.bottom > z.top - pad
                    && mr.top < z.bottom + pad
            });
            if overlaps_marquee {
                self.marquee.hash_state(h);
            }
        }
        for (idx, e) in self.active.iter().enumerate() {
            let overlaps = zones.into_iter().flatten().any(|z| {
                e.r.right > z.left - pad
                    && e.r.left < z.right + pad
                    && e.r.bottom > z.top - pad
                    && e.r.top < z.bottom + pad
            });
            if !overlaps {
                continue;
            }
            let over = inside(e.r, x, y);
            if over || e.hover.v > 0.001 || e.press.v > 0.001 {
                (
                    idx,
                    e.kind as u8,
                    e.action,
                    over,
                    e.hover.v.to_bits(),
                    e.press.v.to_bits(),
                )
                    .hash(h);
            }
        }
    }
    // 快速点击的按下和抬起可能落在同一次消息泵，至少保留一次按压的可见时间。
    pub fn pulse(&mut self, a: Action) {
        for e in self.active.iter_mut().filter(|e| e.action == a) {
            e.pulse = 0.085;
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
        if self.shell.micro.resting_bake {
            return (r, 0., 0.);
        }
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
                pulse: 0.,
            });
            (0., 0.)
        };
        let push = |expand: f32, down: f32| (1. + expand * h) * (1. - d) + down * d;
        let (factor, dy) = match kind {
            Kind::Button => (push(0.035, 0.96), -1.5 * h * (1. - d)),
            Kind::Circle => (push(0.11, 0.90), 0.),
            Kind::ArtistPlay => (push(0.08, 0.92), 0.),
            Kind::ArtistSide => (push(0.09, 0.92), 0.),
            Kind::Caption => (push(0.08, 0.91), 0.),
            Kind::Nav => (push(0., 0.975), 0.),
            Kind::Glass => (push(0.032, 0.965), -1.2 * h * (1. - d)),
            Kind::Album => (push(0.034, 0.97), -4.5 * h * (1. - d)),
            Kind::Card => (push(0.028, 0.97), -5.5 * h * (1. - d)),
            Kind::Row => (push(0.012, 0.985), -1.2 * h * (1. - d)),
            Kind::Grab => (1. + 0.18 * h, 0.),
            Kind::Quality => (push(0.07, 0.93), 0.),
            Kind::Cover => (0.76 + 0.24 * h, 0.),
        };
        (scaled(r, factor, dy), h, d)
    }
    pub fn motion_tick(&mut self, dt: f32) -> bool {
        let press = self
            .hotspots
            .iter()
            .rev()
            .find_map(|(_, a)| self.pressed(*a).then_some(*a));
        let top = self
            .hotspots
            .iter()
            .rev()
            .find(|(r, _)| inside(*r, self.cursor.0, self.cursor.1));
        let inline = crate::stage::inline_panel(self).is_some();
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
        let marquee_dirty = micro.marquee.tick(dt);
        let f = self.stage.frame;
        for e in &mut micro.active {
            let (enter, exit, amplitude) = match e.kind {
                Kind::Album => (0.30, 0.24, 0.34),
                Kind::Card => (0.32, 0.26, 0.32),
                Kind::Grab => (0.22, 0.20, 0.28),
                Kind::Quality | Kind::Cover => (0.22, 0.18, 0.30),
                Kind::Row => (0.26, 0.22, 0.28),
                Kind::Circle => (0.24, 0.20, 0.44),
                Kind::ArtistPlay | Kind::ArtistSide => (0.22, 0.18, 0.38),
                Kind::Caption => (0.24, 0.18, 0.38),
                Kind::Nav => (0.24, 0.20, 0.30),
                Kind::Glass => (0.25, 0.20, 0.34),
                Kind::Button => (0.26, 0.22, 0.36),
            };
            let mut x = self.cursor.0;
            let mut y = self.cursor.1;
            if self.stage.open && (s.panel.is_none() || inline) {
                if let Some(area) = s.area {
                    x = (x - area.right * 0.5 * (1. - f.scale)) / f.scale;
                    y = (y - (s.bar.map_or(0., |r| r.bottom + 16.)) * 0.5 * (1. - f.scale) - f.y)
                        / f.scale;
                }
            }
            // 子按钮接管点击时，父卡片仍保持抬升，避免悬停目标反复消失。
            let hot = inside(e.r, x, y)
                && e.seen
                && top.is_some_and(|(r, a)| {
                    *a == e.action
                        || (matches!(e.kind, Kind::Row | Kind::Card | Kind::Album)
                            && r.left >= e.r.left
                            && r.right <= e.r.right
                            && r.top >= e.r.top
                            && r.bottom <= e.r.bottom
                            && r.right - r.left < e.r.right - e.r.left)
                });
            let index=matches!(self.page,crate::model::Page::Settings|crate::model::Page::Sources)
                && e.r.left>=240. && !self.stage.open;
            if index { e.hover.step(hot,dt,0.10,0.14); }
            else { e.hover.spring(hot, dt, enter, exit, amplitude); }
            let pressed = hot && (press == Some(e.action) || e.pulse > 0.);
            e.press.step(
                pressed,
                dt,
                if index {0.08} else if matches!(
                    e.kind,
                    Kind::Circle | Kind::Caption | Kind::ArtistPlay | Kind::ArtistSide
                ) {
                    0.09
                } else {
                    0.1
                },
                if index {0.14}else{0.18},
            );
            e.pulse = if hot { (e.pulse - dt).max(0.) } else { 0. };
        }
        if close {
            self.hide_panel();
        }
        marquee_dirty
    }
}

#[test]
fn quick_click_rebounds_and_dragging_away_releases_the_button() {
    use crate::shell::Cmd;
    let mut m = Model::new();
    let r = rect(280., 10., 40., 40.);
    let a = Action::Do(Cmd::Block);
    let frame = |m: &mut Model, dt: f32| {
        m.motion_tick(dt);
        m.shell.micro.begin();
        m.hotspots.clear();
        m.register(r, a);
        let (face, _, press) = m.effect(Kind::Circle, a, r);
        (face.right - face.left, press)
    };
    frame(&mut m, 0.);
    m.pointer(300., 30.);
    let peak = frame(&mut m, 0.16).0;
    let rest = frame(&mut m, 0.10).0;
    assert!(peak > rest && (rest - 44.4).abs() < 0.02);
    m.down(300., 30.);
    m.up(300., 30., false);
    assert!(frame(&mut m, 0.075).0 < 36.2);
    frame(&mut m, 0.02);
    assert!((frame(&mut m, 0.2).0 - rest).abs() < 0.01);
    m.down(300., 30.);
    frame(&mut m, 0.10);
    m.pointer(440., 30.);
    m.up(440., 30., false);
    let (idle, down) = frame(&mut m, 0.3);
    assert_eq!((idle, down), (40., 0.));
    assert!(!m.shell.micro.moving());
}

#[test]
fn begin_preserves_previous_frame_entries_for_moving_in_and_overlapping_hash() {
    use crate::shell::Cmd;
    use std::hash::{DefaultHasher, Hasher};

    let mut m = Model::new();
    let card = rect(620., 680., 180., 120.);
    let bar = rect(440., 760., 560., 52.);
    let far_zone = rect(20., 20., 100., 80.);
    let action = Action::Do(Cmd::Play(0));

    let hash_overlap = |model: &Model, zones: [Option<Rect>; 2]| {
        let mut h = DefaultHasher::new();
        model
            .shell
            .micro
            .hash_hover_overlapping(zones, 40.0, model.cursor.0, model.cursor.1, &mut h);
        h.finish()
    };

    // 第 1 帧注册卡片并完成绘制。
    m.shell.micro.begin();
    m.hotspots.clear();
    m.register(card, action);
    let _ = m.effect(Kind::Card, action, card);
    let idle_hash = hash_overlap(&m, [Some(bar), None]);

    // 悬停进入卡片并在下一帧首调用 begin()（模拟 view.rs:192），此时 seen 已重置为 false。
    m.pointer(700., 720.);
    m.motion_tick(0.05);
    m.shell.micro.begin();

    assert!(m.shell.micro.moving_in(bar));
    assert!(!m.shell.micro.moving_in(far_zone));
    assert_ne!(hash_overlap(&m, [Some(bar), None]), idle_hash);
    assert_eq!(hash_overlap(&m, [Some(far_zone), None]), idle_hash);

    // 若本帧未再绘制该卡片，则下一帧 begin() 必须将其裁剪，不再污染后续查询。
    m.shell.micro.begin();
    assert!(!m.shell.micro.moving_in(bar));
    assert_eq!(hash_overlap(&m, [Some(bar), None]), idle_hash);
}

#[test]
fn pointer_leave_and_cancel_clear_stuck_hover_and_press() {
    use crate::shell::Cmd;
    let mut m = Model::new();
    let btn = rect(280., 10., 40., 40.);
    let act = Action::Do(Cmd::Block);
    let step = |m: &mut Model, dt: f32| {
        m.motion_tick(dt);
        m.shell.micro.begin();
        m.hotspots.clear();
        m.register(btn, act);
        m.effect(Kind::Circle, act, btn)
    };
    step(&mut m, 0.);
    m.shell.scrolling.tracking = true;
    m.pointer(300., 30.);
    let (_, h, _) = step(&mut m, 0.25);
    assert!(h > 0.9);

    // 1. 快速移出窗口触发 leave_pointer(false)：清除 tracking 与光标坐标并平滑归零悬停。
    m.leave_pointer(false);
    assert!(!m.shell.scrolling.tracking);
    assert!(m.cursor.0 < -100. && m.cursor.1 < -100.);
    let (_, h_after, p_after) = step(&mut m, 0.30);
    assert_eq!((h_after, p_after), (0., 0.));
    assert!(!m.shell.micro.moving());

    // 2. 按下并快速拖出窗口后在窗外松开：finish_pointer_up 更新光标并复位悬停与按压。
    m.pointer(300., 30.);
    m.down(300., 30.);
    assert!(m.captured());
    let (_, _, p_down) = step(&mut m, 0.12);
    assert!(p_down > 0.8);
    assert!(m.finish_pointer_up(-40., 30., 1280., 840.));
    assert!(!m.captured());
    assert!(m.cursor.0 < -100.);
    let (_, h_out, p_out) = step(&mut m, 0.30);
    assert_eq!((h_out, p_out), (0., 0.));

    // 3. 失焦/捕获丢失触发 leave_pointer(true)：立刻取消按压并彻底清零悬停。
    m.pointer(300., 30.);
    m.down(300., 30.);
    m.shell.scrolling.tracking = true;
    step(&mut m, 0.12);
    m.leave_pointer(true);
    assert!(!m.captured());
    assert!(!m.shell.scrolling.tracking);
    assert!(m.cursor.0 < -100.);
    let (_, h_cancel, p_cancel) = step(&mut m, 0.30);
    assert_eq!((h_cancel, p_cancel), (0., 0.));
}
