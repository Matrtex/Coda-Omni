// 汇合曲库、声源与播放视图状态，统一处理鼠标、键盘和时间轴。
mod input;
pub(crate) mod scrolling;
mod seek;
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
#[derive(PartialEq, Eq, Hash, Clone, Copy, Default, Debug)]
pub enum Page {
    #[default]
    Home,
    Wall,
    Library,
    Search,
    Discover,
    Flow,
    Favorites,
    History,
    Report,
    Settings,
    Sources,
    Playlist(usize),
    Album(usize),
    Artist(usize),
    Collection,
    Browse(crate::pages::carousel::Row),
    Remote,
}
#[derive(PartialEq, Eq, Hash, Clone, Copy, Debug)]
pub enum Action {
    Do(crate::shell::Cmd),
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
    WallAlbum(usize),
    LibraryScope(bool),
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
pub use crate::stage::LyricsState;

#[derive(Default)]
pub struct Model {
    pub shell: crate::shell::Shell,
    pub(crate) lyric_album: crate::desktop::theme::AlbumColor,
    pub online: crate::online::Online,
    fixture: bool,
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
    pub mosaic: crate::wall::Mosaic,
    pub crossfade: f32,
    pub previous: usize,
    pub loading: f32,
    demo: usize,
    clock: f32,
    running: bool,
    lines: Vec<(f64, String)>,
    pub(crate) target: f32,
    velocity: (f32, f32),
    press: Option<Input>,
    seek: Option<Rect>,
    preview: Option<f64>,
}
impl Model {
    pub fn new() -> Self {
        Self {
            light: true,
            crossfade: 1.,
            cursor: (-1., -1.),
            ..Default::default()
        }
    }
    pub fn fixture() -> Self {
        let mut m = Self {
            fixture: true,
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
        self.fixture && self.media.tracks.is_empty()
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
    pub fn display_index(&self) -> usize {
        if !self.demo() && self.media.queue.is_empty() {
            usize::MAX
        } else {
            self.index()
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
            if self.demo() {
                ALBUMS[i % ALBUMS.len()]
            } else {
                ("未在播放", "选择歌曲开始播放")
            }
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
    /// 供主舞台与桌面歌词共用的平滑时间轴（含音频快照插值与固定输出延迟补偿）。
    pub fn smooth_time(&self) -> f64 {
        if let Some(value) = self.preview {
            return value;
        }
        if self.demo() {
            self.clock as f64
        } else {
            self.media.smooth_position()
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
        let now = self.smooth_time() + self.shell.prefs.offset as f64 * 0.5;
        let current = self
            .lines()
            .partition_point(|(s, _)| *s <= now)
            .saturating_sub(1);
        if self.demo() {
            current
        } else {
            self.media.lyric_focus(current, now)
        }
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Action> {
        self.hit_slot(x, y).map(|(_, a)| a)
    }
    pub fn hit_slot(&self, x: f32, y: f32) -> Option<(usize, Action)> {
        self.hotspots
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (r, _))| inside(*r, x, y))
            .map(|(i, (_, a))| (i, *a))
    }
    pub fn hit_rect_slot(&self, x: f32, y: f32) -> Option<(usize, Rect, Action)> {
        self.hotspots
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (r, _))| inside(*r, x, y))
            .map(|(i, (r, a))| (i, *r, *a))
    }
    pub fn register(&mut self, r: Rect, a: Action) {
        self.hotspots.push((r, a));
    }
    pub fn click(&mut self, a: Action) {
        let old = self.index();
        let failed_track = self.shell.auto_skip.pending.is_some()
            || self.shell.auto_skip.failed_track == Some(old);
        if matches!(a, Action::Step(_) | Action::Toggle | Action::Select(_)) {
            self.shell.auto_skip.cancel();
            self.online.cancel_pending_card();
            self.shell.flow.cancel_play();
        }
        if matches!(a, Action::Step(_)) && failed_track && self.shell.toast.contains("自动切换") {
            self.shell.ttl = 0.;
        }
        if !matches!(a, Action::Toggle) && self.press.is_some() {
            self.up(0., 0., true);
        }
        match a {
            Action::Do(c) => self.command(c),
            Action::WallAlbum(i) => self.open_wall_album(i),
            Action::LibraryScope(local) => {
                self.velocity = (0., 0.);
                self.switch_search_scope(local);
            }
            Action::Wall if self.page == Page::Wall => {
                self.mosaic.shuffle();
                self.wall = (0., 0.);
                self.velocity = (0., 0.);
            }
            Action::Home | Action::Wall | Action::Library => {
                self.navigate(match a {
                    Action::Wall => Page::Wall,
                    Action::Library => Page::Library,
                    _ => Page::Home,
                });
            }
            Action::Theme => {
                self.velocity = (0., 0.);
                self.light = !self.light;
                crate::signin::active::theme_changed(self.light);
                self.save();
                self.wave = Some((self.cursor.0.max(0.), self.cursor.1.max(0.), 0.));
            }
            Action::Stage => {
                self.hide_panel();
                self.shell.droplet.close();
                if !self.stage.open {
                    self.lyrics.reset(self.active() as f32 * ROW);
                }
                self.stage.set_open(!self.stage.open);
                if self.stage.open {
                    self.request_qualities();
                    self.prefetch_stage_comment_count();
                    self.ensure_stage_lyrics();
                }
            }
            Action::Grab => {
                self.hide_panel();
                self.shell.droplet.close();
                self.stage.set_open(false);
            }
            Action::Toggle => {
                if self.demo() {
                    self.running = !self.running
                } else {
                    if self.media.waiting_for_stream() {
                        self.cancel_resolution();
                    }
                    self.media.toggle()
                }
            }
            Action::Step(delta) => {
                if self.demo() {
                    self.demo = (self.demo as i32 + delta).rem_euclid(ALBUMS.len() as i32) as usize;
                    self.clock = 0.;
                    self.running = true;
                } else if self.media.step(delta) {
                    self.cancel_resolution();
                }
            }
            Action::Select(i) => {
                if i >= self.count() {
                    return;
                }
                if self.demo() {
                    if i != old {
                        self.demo = i;
                        self.clock = 18.2;
                    }
                } else if i != old || !self.playing() {
                    self.cancel_resolution();
                    self.media.play(i);
                }
                self.stage.set_open(true);
                if i == old {
                    self.prefetch_stage_comment_count();
                }
            }
            Action::Lyric(i) => {
                if let Some((t, _)) = self.lines().get(i) {
                    self.seek_to(*t - self.shell.prefs.offset as f64 * 0.5)
                }
            }
            _ => {}
        }
        if old != self.index() {
            self.online.reset_composer();
            self.shell.micro.interrupt(old, self.crossfade);
            self.previous = old;
            self.crossfade = 0.;
            self.lyrics.reset(self.active() as f32 * ROW);
            if self.stage.open {
                // 先提交播放请求，再预取评论，避免解析初始化清掉新曲目的预取。
                self.dispatch_pending_stream();
                self.prefetch_stage_comment_count();
            }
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
    /// 主唱或伴唱有正在扫光的音节才保持连续绘制。
    fn stage_verbatim_active(&self) -> bool {
        self.playing()
            && !self.demo()
            && !self.lyrics.manual
            && !self.lines().is_empty()
            && self.media.sweeping(
                self.active(),
                self.smooth_time() + self.shell.prefs.offset as f64 * 0.5,
            )
    }

    /// 静置时到下一句或下一音节再唤醒，包括主句中途进入的伴唱。
    pub fn next_lyric_wake(&self) -> Option<std::time::Duration> {
        if !self.stage.open || !self.playing() || self.lyrics.manual || self.lines().is_empty() {
            return None;
        }
        let now = self.smooth_time() + self.shell.prefs.offset as f64 * 0.5;
        let next = self.lines().partition_point(|(s, _)| *s <= now);
        let row = self.lines().get(next).map(|r| r.0);
        let word = self.media.next_word_wake(self.active(), now);
        let rem = row.into_iter().chain(word).min_by(f64::total_cmp)? - now;
        (rem.is_finite() && rem > 0.0 && rem <= 0.15)
            .then(|| std::time::Duration::from_secs_f64(rem))
    }

    pub fn animated(&self) -> bool {
        self.stage.moving()
            || self.revealing_search()
            || self.shell.carousels.moving()
            || self.shell.moving()
            || ((self.media.importing || self.shell.busy || self.online.preparing_qr())
                && !self.stage.open)
            || self.wave.is_some()
            || self.crossfade < 1.
            || (self.stage.open && (self.lyrics.moving() || self.stage_verbatim_active()))
            || self.scroll != self.target
            || (self.page == Page::Wall
                && self.mosaic.populated()
                && !self.stage.open
                && self.press.is_none()
                && self.shell.panel.is_none())
    }
    /// 分层刷新节拍：滚动、拖拽、交互转场与舞台歌词保持原生高刷；跑马灯、滚动条淡出、唱片墙静置漂移与加载条降至 60 Hz。
    pub fn high_refresh_animated(&self) -> bool {
        let s = &self.shell;
        let shell_high = [
            &s.chrome,
            &s.detail_tools,
            &s.fade,
            &s.slide,
            &s.lift,
            &s.glow,
            &s.scrub,
            &s.thumb,
            &s.stretch,
            &s.volume,
            &s.expansion,
        ]
        .iter()
        .any(|v| v.active())
            || s.droplet.moving()
            || s.index.moving()
            || s.micro.high_refresh_moving()
            || s.scrolling.high_refresh_moving()
            || (s.grace > 0. && s.grace < 0.19)
            || s.flow.moving()
            || s.scroll_to != s.offset;
        self.stage.moving()
            || self.revealing_search()
            || s.carousels.moving()
            || shell_high
            || self.wave.is_some()
            || self.crossfade < 1.
            || (self.stage.open && (self.lyrics.moving() || self.stage_verbatim_active()))
            || self.scroll != self.target
            || self.press.is_some()
            || (self.page == Page::Wall
                && self.mosaic.populated()
                && !self.stage.open
                && s.panel.is_none()
                && (self.velocity.0 != 0.
                    || self.velocity.1 != 0.
                    || self.mosaic.hover_animating()))
    }
    pub fn tick(&mut self, dt: f32) -> bool {
        let running = self.animated();
        self.tick_search(dt);
        self.shell.carousels.tick(dt, self.scroll != self.target);
        if (self.media.importing || self.shell.busy || self.online.preparing_qr())
            && !self.stage.open
        {
            self.loading = (self.loading + dt / 0.9).fract();
        } else {
            self.loading = 0.;
        }
        let demo = self.demo();
        let pending_lyrics = self.media.lyrics.is_empty();
        let old = self.index();
        let sleeping = self.media.sleep_left() > 0;
        let mut dirty = self.media.poll();
        if old != self.index() {
            self.cancel_resolution();
        }
        if self.media.take_playback_ready() {
            self.shell.auto_skip.reset_streak();
        }
        if let Some((idx, reason)) = self.media.take_terminal_failure() {
            if idx == self.index() {
                self.schedule_auto_skip(reason);
                dirty = true;
            }
        }
        if sleeping && self.media.sleep_left() == 0 {
            self.prepare_selection(self.index());
            self.online.stop_card_queue();
            self.shell.flow.cancel_play();
        }
        dirty |= self.update_shell(dt);
        dirty |= self.poll_auto_skip();
        dirty |= self.online.expire_force_update_banner(Instant::now());
        if old != self.index() {
            self.online.reset_composer();
            self.up(0., 0., true);
            self.shell.micro.interrupt(old, self.crossfade);
            self.previous = old;
            self.crossfade = 0.;
            self.lyrics.reset(self.active() as f32 * ROW);
            if self.stage.open && !self.media.has_pending_stream() {
                self.prefetch_stage_comment_count();
            }
        }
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
            let duration = self.duration();
            if duration > 0. {
                let next = (self.clock + dt).rem_euclid(duration);
                dirty |= next != self.clock;
                self.clock = next;
            }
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
            && self.mosaic.populated()
            && self.shell.panel.is_none()
            && self.press.is_none()
            && !self.stage.open
            && self.wave.is_none()
        {
            self.mosaic.tick(
                dt,
                &mut self.wall,
                &mut self.velocity,
                self.cursor.0 >= 240.,
            );
            dirty = true;
        }
        // 高偏移时单精度的最小步长会大于剩余位移，显式吸附，避免静止后重复提交。
        self.shell
            .scrolling
            .main
            .step(&mut self.scroll, self.target, dt);
        dirty || running || self.animated()
    }
}
