// 页面导航、可逆弹层动画、曲目操作与独立测试配置。
mod commands;
use crate::{
    model::{Action, Model, Page},
    online::Song,
    paint::{inside, Rect},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Panel {
    Quit,
    Qr,
    Queue,
    Sources,
    Volume,
    Quality,
    Comments,
    Track(usize),
    Add(usize),
    Delete(usize),
    RemovePlugin(usize),
    Disclaimer,
    Flip,
    Sleep,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edit {
    Proxy,
    Search,
    Create,
    Rename(usize),
    Hub,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Proxy(crate::proxy::OptionKey),
    Go(Page),
    Back,
    Pop(Panel),
    Dismiss,
    Block,
    Files,
    Folder,
    Migrate,
    Offset(i32),
    PluginFile,
    Input(Edit),
    Mode,
    Shuffle,
    Mute,
    Favorite(usize),
    Next(usize),
    Enqueue(usize),
    QueuePlay(usize),
    Remove(usize),
    Move(usize, i32),
    Clear,
    ClearHistory,
    Play(usize),
    PlayAll,
    Add(usize, usize),
    RemoveFrom(usize, usize),
    Delete(usize),
    Theme,
    Tray,
    Pin,
    Desktop,
    Minimize,
    Maximize,
    Close,
    Exit,
    Policy(u8),
    Prefer(u8),
    Sync(bool),
    More,
    Shift(i32),
    Sleep(u32),
    Flow(i32),
    FlowPlay,
    Choose(Option<usize>),
    Refresh,
    Install(usize),
    Uninstall(usize),
    Enable(usize),
    Auth(usize),
    Accept,
    Remote(usize, bool),
    Shelf(usize, bool),
    Quality(usize),
    Comments(bool),
    Preferences(u8),
}
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Prefs {
    pub offset: i32,
    pub dark: bool,
    pub tray: bool,
    pub exit: bool,
    pub pinned: bool,
    pub desktop: bool,
    pub hotkeys: bool,
    pub seconds: f64,
    pub quality: String,
    pub compact: bool,
    pub show_lyrics: bool,
}
#[derive(Default)]
pub struct Tween {
    pub v: f32,
    start: f32,
    target: f32,
    t: f32,
}
impl Tween {
    pub fn step(&mut self, on: bool, dt: f32, enter: f32, exit: f32) {
        let goal = if on { 1. } else { 0. };
        if goal != self.target {
            self.target = goal;
            self.start = self.v;
            self.t = 0.;
        }
        if self.v == goal {
            return;
        }
        self.t = (self.t + dt / if on { enter } else { exit }).min(1.);
        self.v = goal + (self.start - goal) * (1. - self.t).powi(3);
    }
    pub fn active(&self) -> bool {
        self.target != self.v
    }
}
#[derive(Default)]
pub struct Shell {
    pub shelf_start: usize,
    pub shelf_max: usize,
    pub resolve: Option<(usize, Option<String>)>,
    pub fetch: Option<crate::network::Fetch>,
    pub saved_search: Option<crate::network::SearchState>,
    pub edit: Option<Edit>,
    pub force_tray: bool,
    pub folder: Option<PathBuf>,
    pub prefs: Prefs,
    pub back: Vec<Page>,
    pub panel: Option<Panel>,
    pub leaving: bool,
    pub fade: Tween,
    pub slide: Tween,
    pub lift: Tween,
    pub glow: Tween,
    pub scrub: Tween,
    pub thumb: Tween,
    pub stretch: Tween,
    pub volume: Tween,
    pub expansion: Tween,
    pub chrome: Tween,
    pub area: Option<Rect>,
    pub grace: f32,
    pub bar: Option<Rect>,
    pub content_h: f32,
    pub panel_limit: f32,
    pub offset: f32,
    pub scroll_to: f32,
    pub side_offset: f32,
    pub side_limit: f32,
    pub pending: Option<Cmd>,
    pub query: String,
    pub results: Vec<usize>,
    pub heading: String,
    pub toast: String,
    pub ttl: f32,
    pub flow: crate::flow::Flow,
    pub streams: HashMap<usize, Song>,
    pub current: Option<(usize, Song)>,
    pub covers: HashMap<usize, String>,
    pub cached: Option<(Page, u64, usize)>,
    pub micro: crate::interactions::Interactions,
    pub selection: Vec<usize>,
    pub pending_files: std::collections::VecDeque<PathBuf>,
    pub pending_install: Option<String>,
    pub previous_count: usize,
    pub focus: Option<Action>,
    pub busy: bool,
    pub last_status: String,
}
impl Shell {
    pub fn moving(&self) -> bool {
        [
            &self.chrome,
            &self.fade,
            &self.slide,
            &self.lift,
            &self.glow,
            &self.scrub,
            &self.thumb,
            &self.stretch,
            &self.volume,
            &self.expansion,
        ]
        .iter()
        .any(|v| v.active())
            || self.micro.moving()
            || self.ttl > 0.
            || self.grace > 0. && self.grace < 0.19
            || self.flow.moving()
            || self.scroll_to != self.offset
    }
    pub fn notice(&mut self, s: impl Into<String>) {
        self.toast = s.into();
        self.ttl = 2.35;
    }
}
impl Model {
    pub fn restore(&mut self) {
        let Some(dir) =
            std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("CodaNativeLab"))
        else {
            return;
        };
        if std::fs::create_dir_all(&dir).is_err() {
            self.shell.notice("无法保存测试配置");
            return;
        }
        if let Some(p) = std::fs::read(dir.join("preferences.json"))
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
        {
            self.shell.prefs = p;
            self.light = !self.shell.prefs.dark;
        }
        self.media.restore(dir.clone());
        self.online.start(dir.join("Bridge"));
        self.shell.folder = Some(dir);
    }
    pub fn save(&mut self) {
        self.shell.prefs.dark = !self.light;
        if let Some(dir) = &self.shell.folder {
            let path = dir.join("preferences.json");
            if let Ok(v) = serde_json::to_vec(&self.shell.prefs) {
                let temp = path.with_extension("tmp");
                if std::fs::write(&temp, v).is_ok() {
                    let _ = std::fs::rename(temp, path);
                }
            }
        }
    }
    pub fn import_paths(&mut self, paths: Vec<PathBuf>) {
        let mut music = vec![];
        for path in paths {
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|s| matches!(s.to_lowercase().as_str(), "codaplugin" | "qplug" | "js"))
            {
                self.shell.pending_files.push_back(path);
                if !self.online.accepted && self.shell.panel != Some(Panel::Disclaimer) {
                    self.show_panel(Panel::Disclaimer);
                }
            } else {
                music.push(path);
            }
        }
        if !music.is_empty() {
            self.media.import(music);
        }
    }
    pub fn navigate(&mut self, page: Page) {
        if page != self.page {
            if self.shell.back.len() > 31 {
                self.shell.back.remove(0);
            }
            self.shell.back.push(self.page);
        }
        self.shell.cached = None;
        self.page = page;
        self.shell.focus = None;
        self.scroll = 0.;
        self.target = 0.;
        self.hide_panel();
        if self.stage.open {
            self.stage.set_open(false);
        }
        if page == Page::Settings {
            self.online.load_proxy();
        }
        if page == Page::Sources {
            self.online.refresh();
        }
        if page == Page::Flow {
            self.reset_flow();
        } else {
            self.shell.flow.suspend();
        }
        if page == Page::Search {
            self.filter();
        }
    }
    pub fn filter(&mut self) {
        let q = self.shell.query.to_lowercase();
        self.shell.results = self
            .media
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                !t.path.as_os_str().is_empty()
                    && (q.is_empty()
                        || [&t.title, &t.artist, &t.album]
                            .iter()
                            .any(|v| v.to_lowercase().contains(&q)))
            })
            .map(|(i, _)| i)
            .collect();
    }
    pub fn submit(&mut self, kind: Edit, text: &str) {
        let text = text.trim();
        match kind {
            Edit::Search => {
                self.shell.fetch = None;
                self.shell.saved_search = None;
                self.shell.query = text.to_owned();
                self.navigate(Page::Search);
                self.shell.shelf_start = 0;
                if !self.mosaic.library_only {
                    self.online.search(text);
                }
            }
            Edit::Create if !text.is_empty() => {
                if let Some(p) = self.media.create_playlist(text) {
                    if let Some(Panel::Add(i)) = self.shell.panel {
                        self.media.add_to_playlist(p, i);
                    }
                    self.navigate(Page::Playlist(p));
                } else {
                    self.shell.notice("请使用其他歌单名称");
                }
            }
            Edit::Rename(p) if !text.is_empty() => {
                self.media.rename_playlist(p, text);
            }
            Edit::Proxy => self.online.set_proxy_url(text),
            Edit::Hub => {
                self.online.configure(text);
            }
            _ => {}
        }
    }
    pub fn show_panel(&mut self, p: Panel) {
        if self.shell.panel != Some(p) {
            self.shell.fade = Tween::default();
            self.shell.slide = Tween::default();
            self.shell.offset = 0.;
            self.shell.scroll_to = 0.;
            self.shell.panel_limit = 0.;
        }
        self.shell.panel = Some(p);
        self.shell.leaving = false;
        self.shell.focus = None;
        if p == Panel::Comments {
            self.request_comments(false);
        }
    }
    pub fn hide_panel(&mut self) {
        if self.shell.panel.is_some() {
            self.shell.leaving = true;
        }
    }
    pub fn escape(&mut self) {
        if self.shell.panel.is_some() {
            self.command(Cmd::Dismiss);
        } else if self.stage.open {
            self.stage.set_open(false);
        } else {
            self.command(Cmd::Back);
        }
    }
    pub fn scroll_overlay(&mut self, rows: f32) -> bool {
        let s = &mut self.shell;
        if s.panel.is_some() {
            s.scroll_to = (s.scroll_to + rows * 78.).clamp(0., s.panel_limit);
            return true;
        }
        if self.stage.open {
            return false;
        }
        if self.cursor.0 < 240. && self.cursor.0 >= 0. {
            s.side_offset = (s.side_offset + rows * 64.).clamp(0., s.side_limit);
            return true;
        }
        if self.page == Page::Flow {
            s.flow.change(rows.signum() as i32);
            return true;
        }
        false
    }
    pub fn update_shell(&mut self, dt: f32) -> bool {
        let mut dirty = self.update_online();
        if self.shell.previous_count != self.count() {
            self.shell.previous_count = self.count();
            if self.page == Page::Search {
                self.filter();
            }
            if self.page == Page::Flow {
                self.reset_flow();
            }
            dirty = true;
        }
        if self.page == Page::Flow {
            dirty |= self.sync_flow();
        }
        if self.playing() {
            self.shell.prefs.seconds += dt as f64;
        }
        dirty | self.update_surface_animation(dt)
    }

    pub fn update_surface_animation(&mut self, dt: f32) -> bool {
        let mut dirty = false;
        self.motion_tick(dt);
        let hovering = self.hit(self.cursor.0, self.cursor.1);
        let seek = self.pressed(Action::Seek);
        let volume = self.pressed(Action::Volume);
        let s = &mut self.shell;
        let hovered = s
            .bar
            .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1))
            && !self.stage.open
            && s.panel.is_none();
        if s.area
            .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1))
            && s.panel.is_none()
        {
            s.grace = 0.19;
        } else {
            s.grace = (s.grace - dt).max(0.);
        }
        s.chrome.step(s.grace > 0., dt, 0.27, 0.18);
        s.lift.step(hovered, dt, 0.26, 0.22);
        s.glow.step(hovered, dt, 0.24, 0.22);
        s.thumb
            .step(hovering == Some(Action::Seek) || seek, dt, 0.18, 0.22);
        s.scrub.step(
            !self.stage.open && (hovering == Some(Action::Seek) || seek),
            dt,
            0.2,
            0.21,
        );
        s.stretch.step(seek, dt, 0.18, 0.22);
        s.volume
            .step(volume || hovering == Some(Action::Volume), dt, 0.18, 0.22);
        s.expansion.step(volume, dt, 0.18, 0.22);
        let shown = s.panel.is_some() && !s.leaving;
        if s.panel == Some(Panel::Volume) {
            s.fade.step(shown, dt, 0.14, 0.105);
            s.slide.step(shown, dt, 0.25, 0.175);
        } else if s.panel == Some(Panel::Flip) {
            s.fade.step(shown, dt, 0.22, 0.18);
            s.slide.step(shown, dt, 0.26, 0.18);
        } else {
            s.fade.step(shown, dt, 0.19, 0.155);
            s.slide.step(shown, dt, 0.23, 0.155);
        }
        if s.leaving && s.fade.v == 0. && s.slide.v == 0. {
            s.panel = None;
            s.leaving = false;
            dirty = true;
        }
        let previous = s.offset;
        s.offset += (s.scroll_to - s.offset) * (1. - (-17. * dt).exp());
        if (s.scroll_to - s.offset).abs() < 0.1 || (dt > 0. && s.offset == previous) {
            s.offset = s.scroll_to;
        }
        s.ttl = (s.ttl - dt).max(0.);
        s.flow.tick(dt);
        dirty
    }
}
