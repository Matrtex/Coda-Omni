// 汇合静默演示与本机曲库的视图状态，统一处理鼠标、键盘和时间轴。
use crate::{
    media::Media,
    motion::{Lyrics, Stage},
    paint::{inside, Rect},
};
use std::time::Instant;

pub const ROW: f32 = 69.;
pub const ALBUMS: [(&str, &str); 6] = [
    ("日落之前", "远岸"),
    ("深海来信", "潮间带"),
    ("暮色降临", "山间来客"),
    ("薄雾航线", "微光"),
    ("落日余温", "原野"),
    ("雨后的森林", "北纬三十度"),
];
#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
const DEMO: [&str; 14] = [
    "沿着海岸的方向",
    "晚风吹过旧车站",
    "回头看山海之间",
    "有一束光正落在对岸",
    "日落之前，我们慢一点",
    "让潮水写下今天",
    "让每一片云走远",
    "城市的灯次第亮起来",
    "海鸟归来，帆船靠岸",
    "把脚印留给沙滩",
    "留一扇窗，等星星出现",
    "晚风吹向了明天",
    "日落之前，我们慢一点",
    "让潮水写下今天",
];
#[derive(PartialEq, Eq, Clone, Copy, Default)]
pub enum Page {
    #[default]
    Home,
    Wall,
    Library,
}
#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Action {
    Home,
    Wall,
    Library,
    Theme,
    Stage,
    Toggle,
    Step(i32),
    Select(usize),
    Seek,
    Volume,
    Grab,
    Lyric(usize),
    Pan,
}
pub struct Input {
    action: Action,
    origin: (f32, f32),
    last: (f32, f32),
    at: Instant,
    dragging: bool,
    distance: f32,
    wall: bool,
    stop_only: bool,
}
#[derive(Default)]
pub struct Model {
    pub media: Media,
    pub stage: Stage,
    pub lyrics: Lyrics,
    pub light: bool,
    pub page: Page,
    pub wave: Option<(f32, f32, f32)>,
    pub cursor: (f32, f32),
    pub hotspots: Vec<(Rect, Action)>,
    pub scroll: f32,
    pub wall: (f32, f32),
    pub crossfade: f32,
    pub previous: usize,
    pub loading: f32,
    demo: usize,
    clock: f32,
    running: bool,
    lines: Vec<(f64, String)>,
    target: f32,
    velocity: (f32, f32),
    press: Option<Input>,
    seek: Option<Rect>,
    preview: Option<f64>,
}
impl Model {
    pub fn new() -> Self {
        let mut m = Self {
            light: true,
            clock: 18.2,
            crossfade: 1.,
            cursor: (-1., -1.),
            lines: DEMO
                .iter()
                .enumerate()
                .map(|(i, s)| (i as f64 * 4., s.to_string()))
                .collect(),
            ..Default::default()
        };
        m.lyrics.reset(m.active() as f32 * ROW);
        m
    }
    pub fn demo(&self) -> bool {
        self.media.tracks.is_empty()
    }
    pub fn count(&self) -> usize {
        if self.demo() {
            ALBUMS.len()
        } else {
            self.media.tracks.len()
        }
    }
    pub fn index(&self) -> usize {
        if self.demo() {
            self.demo
        } else {
            self.media.current
        }
    }
    pub fn info(&self, i: usize) -> (&str, &str) {
        if let Some(t) = self.media.tracks.get(i) {
            let artist = if t.artist.is_empty() {
                &t.album
            } else {
                &t.artist
            };
            (&t.title, artist)
        } else {
            ALBUMS[i % ALBUMS.len()]
        }
    }
    pub fn playing(&self) -> bool {
        if self.demo() {
            self.running
        } else {
            self.media.playing
        }
    }
    pub fn time(&self) -> f32 {
        if let Some(value) = self.preview {
            return value as f32;
        }
        if self.demo() {
            self.clock
        } else {
            self.media.position as f32
        }
    }
    pub fn duration(&self) -> f32 {
        if self.demo() {
            self.lines.len() as f32 * 4.
        } else {
            self.media.duration as f32
        }
    }
    pub fn lines(&self) -> &[(f64, String)] {
        if self.demo() {
            &self.lines
        } else {
            &self.media.lyrics
        }
    }
    pub fn active(&self) -> usize {
        let time = self.preview.unwrap_or_else(|| {
            if self.demo() {
                self.clock as f64
            } else {
                self.media.position
            }
        });
        self.lines()
            .partition_point(|(s, _)| *s <= time)
            .saturating_sub(1)
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.hotspots
            .iter()
            .rev()
            .find(|(r, _)| inside(*r, x, y))
            .map(|(_, a)| *a)
    }
    pub fn register(&mut self, r: Rect, a: Action) {
        self.hotspots.push((r, a));
    }
    pub fn click(&mut self, a: Action) {
        let old = self.index();
        if !matches!(a, Action::Toggle) && self.press.is_some() {
            self.up(0., 0., true);
        }
        match a {
            Action::Home | Action::Wall | Action::Library => {
                self.page = match a {
                    Action::Wall => Page::Wall,
                    Action::Library => Page::Library,
                    _ => Page::Home,
                };
                self.target = 0.;
                self.scroll = 0.;
            }
            Action::Theme => {
                self.velocity = (0., 0.);
                self.light = !self.light;
                self.wave = Some((self.cursor.0.max(0.), self.cursor.1.max(0.), 0.));
            }
            Action::Stage => self.stage.set_open(!self.stage.open),
            Action::Grab => self.stage.set_open(false),
            Action::Toggle => {
                if self.demo() {
                    self.running = !self.running
                } else {
                    self.media.toggle()
                }
            }
            Action::Step(delta) => {
                if self.demo() {
                    self.demo = (self.demo as i32 + delta).rem_euclid(ALBUMS.len() as i32) as usize;
                    self.clock = 0.;
                } else {
                    self.media.step(delta)
                }
            }
            Action::Select(i) => {
                if i >= self.count() {
                    return;
                }
                if i != old {
                    if self.demo() {
                        self.demo = i;
                        self.clock = 18.2;
                    } else {
                        self.media.select(i)
                    }
                }
                self.stage.set_open(true);
            }
            Action::Lyric(i) => {
                if let Some((t, _)) = self.lines().get(i) {
                    self.seek_to(*t)
                }
            }
            _ => {}
        }
        if old != self.index() {
            self.previous = old;
            self.crossfade = 0.;
            self.lyrics.reset(self.active() as f32 * ROW);
        }
    }
    fn seek_to(&mut self, t: f64) {
        if self.demo() {
            self.clock = (t as f32).clamp(0., self.duration())
        } else {
            self.media.seek(t)
        }
        self.lyrics.reset(self.active() as f32 * ROW);
    }
    fn volume(&mut self, x: f32) {
        if let Some((r, _)) = self.hotspots.iter().find(|(_, a)| *a == Action::Volume) {
            self.media.set_volume((x - r.left) / (r.right - r.left));
        }
    }
    fn scrub(&mut self, x: f32) {
        if let Some(r) = self.seek {
            // 进度拖动只更新预览时间，松手时一次性提交给播放线程。
            self.preview = Some(
                self.duration() as f64 * ((x - r.left) / (r.right - r.left)).clamp(0., 1.) as f64,
            );
        }
    }
    pub fn captured(&self) -> bool {
        self.press.is_some()
    }
    pub fn down(&mut self, x: f32, y: f32) {
        self.cursor = (x, y);
        if let Some(action) = self.hit(x, y) {
            let wall = self.page == Page::Wall
                && !self.stage.open
                && x >= 240.
                && matches!(action, Action::Pan | Action::Select(_));
            if wall && self.wave.is_some() {
                return;
            }
            let stop_only = wall && self.velocity.0.hypot(self.velocity.1) > 100.;
            if wall {
                self.velocity = (0., 0.);
            }
            self.press = Some(Input {
                action,
                origin: (x, y),
                last: (x, y),
                at: Instant::now(),
                dragging: false,
                distance: 0.,
                wall,
                stop_only,
            });
            match action {
                Action::Seek => {
                    self.seek = self
                        .hotspots
                        .iter()
                        .rev()
                        .find(|(_, a)| *a == Action::Seek)
                        .map(|(r, _)| *r);
                    self.scrub(x);
                }
                Action::Lyric(_) => self.lyrics.start_drag(y),
                Action::Volume => self.volume(x),
                _ => {}
            }
        }
    }
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let prev = self.hit(self.cursor.0, self.cursor.1);
        self.cursor = (x, y);
        let Some(p) = &mut self.press else {
            return prev != self.hit(x, y);
        };
        let dt = p.at.elapsed().as_secs_f32().max(0.001);
        let (dx, dy) = (x - p.last.0, y - p.last.1);
        p.at = Instant::now();
        p.last = (x, y);
        let travel = y - p.origin.1;
        p.distance += dx.hypot(dy);
        p.dragging |= if p.wall {
            p.distance >= 7.
        } else if matches!(p.action, Action::Lyric(_)) {
            travel.abs() >= 5.
        } else {
            travel.abs().max((x - p.origin.0).abs()) >= 6.
        };
        match p.action {
            Action::Grab if p.dragging => self.stage.drag(travel),
            Action::Lyric(_) => self.lyrics.drag(y, dt),
            Action::Seek => self.scrub(x),
            Action::Volume => self.volume(x),
            Action::Pan | Action::Select(_)
                if p.dragging
                    && !self.stage.open
                    && self.page == Page::Wall
                    && p.origin.0 >= 240. =>
            {
                self.wall.0 += dx;
                self.wall.1 += dy;
                self.velocity = (
                    (dx / dt).clamp(-2400., 2400.),
                    (dy / dt).clamp(-2400., 2400.),
                );
            }
            _ => {}
        }
        true
    }
    pub fn up(&mut self, x: f32, y: f32, cancel: bool) {
        let Some(p) = self.press.take() else { return };
        if p.action == Action::Grab {
            self.stage
                .release(!cancel && p.dragging && y - p.origin.1 >= 96.);
        }
        if matches!(p.action, Action::Lyric(_)) {
            self.lyrics.end_drag();
        }
        if cancel || p.at.elapsed().as_millis() > 90 {
            self.velocity = (0., 0.);
        }
        if p.action == Action::Seek {
            if !cancel {
                self.scrub(x);
            }
            if let Some(t) = self.preview.take() {
                if !cancel {
                    self.seek_to(t);
                }
            }
        }
        let moved = p.wall && (x - p.origin.0).hypot(y - p.origin.1) >= 7.;
        if !cancel && !p.stop_only && !moved && !p.dragging && self.hit(x, y) == Some(p.action) {
            self.click(p.action);
        }
        self.seek = None;
    }
    pub fn wheel(&mut self, rows: f32, h: f32) {
        if self.stage.open {
            self.lyrics.wheel(rows, 93.6);
        } else if self.page == Page::Wall {
            if self.wave.is_none() {
                self.velocity.1 -= rows * 475.;
            }
        } else {
            let top = if self.page == Page::Home { 485. } else { 147. };
            let max = (top + 64. * self.count() as f32 + 108. - h).max(0.);
            self.target = (self.target + rows * 94.).clamp(0., max);
        }
    }
    pub fn animated(&self) -> bool {
        self.stage.moving()
            || (self.media.importing && !self.stage.open)
            || self.wave.is_some()
            || self.crossfade < 1.
            || (self.stage.open && self.lyrics.moving())
            || (self.scroll - self.target).abs() > 0.1
            || (self.page == Page::Wall && !self.stage.open && self.press.is_none())
            || self.playing()
    }
    pub fn tick(&mut self, dt: f32) -> bool {
        let running = self.animated();
        if self.media.importing && !self.stage.open {
            self.loading = (self.loading + dt / 0.9).fract();
        } else {
            self.loading = 0.;
        }
        let demo = self.demo();
        let pending_lyrics = self.media.lyrics.is_empty();
        let mut dirty = self.media.poll();
        if pending_lyrics && !self.media.lyrics.is_empty() {
            self.lyrics.reset(self.active() as f32 * ROW);
        }
        if demo && !self.demo() {
            self.running = false;
            self.crossfade = 1.;
            self.lyrics.reset(0.);
            self.scroll = 0.;
            self.target = 0.;
            self.up(0., 0., true);
        }
        if self.running {
            self.clock = (self.clock + dt).rem_euclid(self.duration());
        }
        self.stage.tick(dt);
        if let Some((_, _, ref mut k)) = self.wave {
            *k += dt / 0.780;
            if *k >= 1. {
                self.wave = None;
            }
        }
        self.crossfade = (self.crossfade + dt / 0.32).min(1.);
        if self.stage.open {
            self.lyrics.set_playing(self.playing());
            self.lyrics.tick(
                dt,
                self.active() as f32 * ROW,
                self.lines().len().saturating_sub(1) as f32 * ROW,
            );
        }
        if self.page == Page::Wall
            && self.press.is_none()
            && !self.stage.open
            && self.wave.is_none()
        {
            let decay = (-4.8 * dt).exp();
            self.wall.0 += self.velocity.0 * (1. - decay) / 4.8 - dt * 9.;
            self.wall.1 += self.velocity.1 * (1. - decay) / 4.8;
            self.velocity.0 *= decay;
            self.velocity.1 *= decay;
            dirty = true;
        }
        // 高偏移时单精度的最小步长会大于剩余位移，显式吸附，避免静止后重复提交。
        let next = self.scroll + (self.target - self.scroll) * (1. - (-15. * dt).exp());
        self.scroll = if (self.target - next).abs() < 0.1 || (dt > 0. && next == self.scroll) {
            self.target
        } else {
            next
        };
        dirty || running || self.animated()
    }
}
