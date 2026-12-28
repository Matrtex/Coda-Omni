// 页面导航、可逆弹层动画、曲目操作与配置持久化。
pub(crate) mod auto_skip;
mod commands;
mod edit;
mod favorite;
mod navigation;
mod prefs;
mod tween;
use crate::{
    model::{Action, Model, Page},
    online::Song,
    paint::{inside, Rect},
};
use std::{collections::HashMap, path::PathBuf};
pub use prefs::{
    normalize_desktop_font_scale, normalize_fisheye_size, DesktopLyricsStyle, Prefs,
    DESKTOP_FONT_SCALE_PRESETS,
};
pub use tween::{Marquee, Tween};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Panel {
    Quit,
    Qr,
    PlatformQuality,
    PlatformActions,
    Queue,
    Sources,
    Volume,
    Quality,
    Comments,
    Track(usize),
    DesktopLyricsMenu,
    Add(usize),
    Delete(usize),
    RemovePlugin(usize),
    Disclaimer,
    AppUpdate,
    Flip,
    Sleep,
}

impl Panel {
    pub fn is_context_menu(self) -> bool {
        matches!(self, Self::Track(_) | Self::DesktopLyricsMenu)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Edit {
    Note(usize),
    Proxy,
    Search,
    Create,
    Rename(usize),
    Hub,
    LxUrl,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cmd {
    Proxy(crate::proxy::OptionKey),
    Go(Page),
    Back,
    Pop(Panel),
    StageDroplet(crate::stage::droplet::StageDroplet),
    CloseDroplet,
    StageView(u8),
    Dismiss,
    Block,
    LyricArea,
    PanelThumb,
    FilterChip(u64),
    ArtistRanking,
    MoreLikes,
    FavoritesSort(crate::media::FavoriteSort),
    Scrollbar(bool),
    RememberClose,
    Files,
    Folder,
    Migrate,
    Offset(i32),
    PluginFile,
    LxFile,
    Input(Edit),
    Mode,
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
    PlayLocalList(usize),
    PlayShelf(usize, bool),
    PlayDiscovery(usize),
    Add(usize, usize),
    RemoveFrom(usize, usize),
    Delete(usize),
    ImportPlaylists,
    ExportAllPlaylists,
    ExportPlaylist(usize),
    PickDraftCover,
    ClearDraftCover,
    PickPlaylistCover(usize),
    ClearPlaylistCover(usize),
    MovePlaylistTrack(usize, usize, i32),
    Theme,
    Tray,
    Pin,
    Desktop,
    DesktopStyle(prefs::DesktopLyricsStyle),
    DesktopFontScale(u16),
    Minimize,
    Maximize,
    Close,
    Exit,
    Policy(u8),
    Prefer(usize, Option<usize>),
    PlatformQuality(usize),
    ToggleGroup(usize),
    HotWord(usize),
    SyncLikes,
    ReviewOldLikes(bool),
    RestoreOldLikes,
    Sync(bool),
    DesktopUpdate(bool),
    ReleaseNotes,
    OpenPlayer(usize),
    OpenLoginSite,
    CopyQr(usize),
    RefreshQr(usize),
    More,
    ReloadDetail,
    ArtistInfo,
    FollowArtist,
    DiscoveryAlbum(usize),
    SearchSection(u8),
    DetailPlay(bool),
    RemoteFavorite(usize, bool),
    Sleep(u32),
    Flow(i32),
    FlowPlay,
    Choose(Option<usize>),
    Refresh,
    ToggleAdvanced,
    Install(usize),
    Uninstall(usize),
    Enable(usize),
    Auth(usize),
    LoginMethod(Option<usize>),
    PlatformActions(usize),
    SetPrimarySource(usize),
    MoveSource(usize, i32),
    Accept,
    Remote(usize, bool),
    SongDetail(usize, bool, bool),
    ShelfArtist(usize, bool),
    Shelf(usize, bool),
    Quality(usize),
    Comments(bool),
    Preferences(u8),
    AnimationFps(crate::gpu::AnimationFps),
    CloudPlaylistReadOnly,
    ExportLogs,
    OpenLogsDir,
    AudioCacheToggle,
    AudioCacheCap(u32),
    AudioCacheClear,
}
#[derive(Default)]
pub struct Shell {
    pub maximized: bool,
    pub detail_tools: Tween,
    pub detail_zone: Option<Rect>,
    pub advanced_sources: bool,
    pub editing_source: Option<String>,
    pub platform_anchor: Option<Rect>,
    pub track_menu_anchor: Option<(f32, f32)>,
    pub track_menu_rect: Option<Rect>,
    pub track_menu_hotspot_base: Option<usize>,
    pub collapsed_groups: std::collections::HashSet<String>,
    flow_wheel: f64,
    pub carousels: crate::pages::carousel::Carousels,
    pub resolve: Option<(usize, Option<String>)>,
    pub auto_skip: auto_skip::AutoSkipState,
    pub fetch: Option<crate::network::Fetch>,
    pub saved_search: Option<crate::network::SearchState>,
    pub edit: Option<Edit>,
    pub edit_focused: bool,
    pub draft_playlist_cover: Option<crate::media::playlist_cover::PlaylistCoverImage>,
    pub force_tray: bool,
    pub folder: Option<PathBuf>,
    pub prefs: Prefs,
    pub back: Vec<navigation::Previous>,
    pub search_section: u8,
    pub detail: Option<crate::online::Shelf>,
    pub show_bio: bool,
    pub ranking: bool,
    pub panel_thumb: Option<crate::view::ScrollThumb>,
    pub old_likes_scope: Option<String>,
    pub followed: std::collections::HashSet<(String, String)>,
    pub panel: Option<Panel>,
    pub leaving: bool,
    pub droplet: crate::stage::droplet::DropletState,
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
    pub(crate) scrolling: crate::model::scrolling::Scrolling,
    pub side_offset: f32,
    pub side_limit: f32,
    pub scrollbars: [Option<crate::view::ScrollThumb>; 2],
    pub remember_close: bool,
    pub pending: Option<Cmd>,
    pub query: String,
    pub local_search: Option<(String, crate::pages::HitRevision)>,
    pub heading: String,
    pub toast: String,
    likes: favorite::Writes,
    pub ttl: f32,
    pub flow: crate::flow::Flow,
    pub streams: HashMap<usize, Song>,
    pub current: Option<(usize, Song)>,
    pub covers: HashMap<usize, String>,
    pub cached: Option<(Page, u64, usize)>,
    pub(crate) favorites_cache: Option<crate::media::FavoritesCacheKey>,
    pub micro: crate::interactions::Interactions,
    pub selection: Vec<usize>,
    pub pending_lx_url: bool,
    pub remove_target: Option<(String, bool)>,
    pub pending_files: std::collections::VecDeque<PathBuf>,
    pub pending_install: Option<String>,
    pub previous_count: usize,
    pub focus: Option<Action>,
    pub busy: bool,
    pub last_status: String,
    pub ui_rev: u64,
    pub prefs_rev: u64,
    pub audio_cache: Option<crate::media::AudioCache>,
    pub pending_cache: Option<(usize, String, String, String, bool, String)>,
}
impl Shell {
    pub fn bump_ui_rev(&mut self) { self.ui_rev = self.ui_rev.wrapping_add(1); }
    pub fn bump_prefs_rev(&mut self) { self.prefs_rev = self.prefs_rev.wrapping_add(1); }
    pub fn set_cover(&mut self, id: usize, url: String) {
        if self.covers.get(&id).is_none_or(|cur| cur != &url) {
            self.covers.insert(id, url);
            self.bump_ui_rev();
        }
    }
    pub fn remove_cover(&mut self, id: &usize) {
        if self.covers.remove(id).is_some() { self.bump_ui_rev(); }
    }
    pub fn moving(&self) -> bool {
        [
            &self.chrome, &self.detail_tools, &self.fade, &self.slide, &self.lift,
            &self.glow, &self.scrub, &self.thumb, &self.stretch, &self.volume, &self.expansion,
        ]
        .iter()
        .any(|v| v.active())
            || self.droplet.moving()
            || self.micro.moving()
            || self.scrolling.moving()
            || self.ttl > 0.
            || self.grace > 0. && self.grace < 0.19
            || self.flow.moving()
            || self.scroll_to != self.offset
    }
    pub fn notice(&mut self, s: impl Into<String>) {
        self.likes.notice = None;
        self.toast = s.into();
        self.ttl = 2.35;
    }
}
impl Model {
    pub fn restore(&mut self) {
        let Some(paths) = crate::product::Paths::current() else {
            self.shell.notice("无法确定用户资料目录");
            return;
        };
        if std::fs::create_dir_all(&paths.local).is_err() {
            self.shell.notice("无法保存用户配置");
            return;
        }
        self.shell.prefs = paths.preferences();
        self.shell.bump_prefs_rev();
        self.light = !self.shell.prefs.dark;
        self.online.selected.clone_from(&self.shell.prefs.source);
        self.online.set_source_priority(
            self.shell.prefs.primary_source.clone(),
            self.shell.prefs.source_order.clone(),
        );
        self.media
            .restore_upgrading(paths.local.clone(), paths.legacy);
        if let Some(mode) = self.shell.prefs.play_mode {
            self.media.set_initial_mode(mode);
        }
        if let Some(bridge) = paths.bridge {
            self.online.start(bridge);
        }
        if self.media.owns_profile() {
            self.shell.audio_cache = Some(crate::media::AudioCache::start(
                paths.local.join("audio-cache"),
                self.shell.prefs.audio_cache_enabled,
                self.shell.prefs.audio_cache_max_mb,
            ));
            self.shell.folder = Some(paths.local);
        }
    }
    pub fn save(&mut self) {
        self.shell.bump_prefs_rev();
        if !self.media.owns_profile() {
            return;
        }
        self.shell.prefs.source.clone_from(&self.online.selected);
        self.shell.prefs.dark = !self.light;
        self.shell.prefs.play_mode = Some(self.media.mode);
        if let Some(dir) = &self.shell.folder {
            let path = dir.join("preferences.json");
            if let Ok(v) = serde_json::to_vec(&self.shell.prefs) {
                crate::async_save::save_atomic(path, v);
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
        if page != self.page || page == Page::Remote {
            self.remember_page();
        }
        self.enter_page(page);
    }
    fn enter_page(&mut self, page: Page) {
        if page != self.page {
            self.online.cancel_images();
        }
        self.shell.cached = None;
        self.shell.favorites_cache = None;
        self.shell.local_search = None;
        self.shell.carousels = Default::default();
        self.page = page;
        self.shell.show_bio = false;
        self.shell.ranking = false;
        self.shell.detail_tools = Tween::default();
        self.shell.detail_zone = None;
        self.shell.old_likes_scope = None;
        self.shell.flow_wheel = 0.;
        self.shell.focus = None;
        self.scroll = 0.;
        self.target = 0.;
        self.hide_panel();
        self.shell.droplet.reset();
        if self.stage.open {
            self.stage.set_open(false);
        }
        if page == Page::Favorites && self.online.likes.message.is_empty() {
            self.online
                .load_first_likes_sorted(self.shell.prefs.favorites_sort);
        }
        if page == Page::Discover {
            self.shell.fetch = None;
            self.online.explore(false);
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
    }
    pub fn show_panel(&mut self, p: Panel) {
        if !matches!(p, Panel::Queue | Panel::Comments) {
            self.shell.droplet.close();
        }
        if self.shell.panel != Some(p) {
            if self.shell.panel == Some(Panel::Qr) && self.online.sign_in.is_some() {
                self.online.cancel_login();
            }
            self.shell.fade = Tween::default();
            self.shell.slide = Tween::default();
            self.shell.offset = 0.;
            self.shell.scroll_to = 0.;
            self.shell.panel_limit = 0.;
        }
        if let Panel::RemovePlugin(i) = p {
            self.shell.remove_target = self.online.plugins.get(i).map(|v| (v.id.clone(), v.lx));
        }
        self.shell.panel = Some(p);
        self.shell.leaving = false;
        self.shell.focus = None;
        match p {
            Panel::Quit => self.shell.remember_close = false,
            Panel::Quality => self.request_qualities(),
            Panel::Comments => self.request_comments(false),
            Panel::Queue => self.shell.scrolling.queue_focus = true,
            _ => {}
        }
    }
    pub fn hide_panel(&mut self) {
        if self.shell.panel == Some(Panel::Qr) && self.online.sign_in.is_some() {
            self.online.cancel_login();
        }
        if self.shell.panel.is_some() {
            self.shell.leaving = true;
        }
    }
    pub(super) fn handle_desktop_update(&mut self, refresh: bool) {
        if !refresh && self.shell.panel == Some(Panel::AppUpdate) {
            self.hide_panel();
        }
        self.online.update_desktop(refresh);
    }

    pub fn escape(&mut self) {
        if self.stage.open && self.shell.droplet.is_open() {
            self.shell.droplet.close();
        } else if self.shell.panel.is_some() {
            self.command(Cmd::Dismiss);
        } else if self.stage.open {
            self.stage.set_open(false);
        } else {
            self.command(Cmd::Back);
        }
    }
    pub fn scroll_overlay(&mut self, rows: f32) -> bool {
        let s = &mut self.shell;
        if self.stage.open
            && s.droplet.active == Some(crate::stage::droplet::StageDroplet::Quality)
            && !s.droplet.leaving
        {
            s.droplet.scroll_to = (s.droplet.scroll_to + rows * 62.).clamp(0., s.droplet.scroll_limit);
            return true;
        }
        if s.panel.is_some_and(Panel::is_context_menu) {
            self.dismiss_track_menu_now();
        }
        let s = &mut self.shell;
        if s.panel.is_some() {
            s.scroll_to = (s.scroll_to + rows * 78.).clamp(0., s.panel_limit);
            return true;
        }
        if self.stage.open {
            return false;
        }
        if self.cursor.0 < 240. && self.cursor.0 >= 0. {
            let target = s.scrolling.side_target.unwrap_or(s.side_offset);
            s.scrolling.side_target = Some((target + rows * 64.).clamp(0., s.side_limit));
            return true;
        }
        if self.page == Page::Flow {
            // 触控板常将一格拆成多条消息，按系统滚轮单位累加，反向滚动先抵消余量。
            s.flow_wheel += (rows as f64 * 120.).round();
            let steps = (s.flow_wheel / 120.).trunc() as i32;
            if steps != 0 {
                s.flow_wheel -= steps as f64 * 120.;
                s.flow.change(steps);
            }
            return true;
        }
        false
    }
    pub fn update_shell(&mut self, dt: f32) -> bool {
        let mut dirty = self.update_online();
        if self.online.release.exit {
            self.shell.pending = Some(Cmd::Exit);
        }
        if self.shell.previous_count != self.count() {
            self.shell.previous_count = self.count();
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
        let mut dirty = self.scroll_frame(dt) | self.motion_tick(dt);
        let hovering = self.hit(self.cursor.0, self.cursor.1);
        let seek = self.pressed(Action::Seek);
        let volume = self.pressed(Action::Volume);
        let chrome_free = self.shell.panel.is_none() || crate::stage::inline_panel(self).is_some();
        let s = &mut self.shell;
        s.detail_tools.step(
            self.page == Page::Remote
                && !self.stage.open
                && s.panel.is_none()
                && s.detail_zone
                    .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1)),
            dt,
            0.18,
            0.16,
        );
        let hovered = s
            .bar
            .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1))
            && !self.stage.open
            && s.panel.is_none();
        if s.area
            .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1))
            && chrome_free
        {
            s.grace = 0.19;
        } else {
            s.grace = (s.grace - dt).max(0.);
        }
        s.chrome.spring(s.grace > 0., dt, 0.27, 0.18, 0.24);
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
            s.slide.spring(shown, dt, 0.25, 0.175, 0.18);
        } else if s.panel == Some(Panel::Flip) {
            s.fade.step(shown, dt, 0.22, 0.18);
            s.slide.step(shown, dt, 0.26, 0.18);
        } else {
            s.fade.step(shown, dt, 0.19, 0.155);
            let amp = match s.panel {
                Some(Panel::Sources) => 0.24,
                Some(Panel::Quality) => 0.34,
                _ => 0.,
            };
            s.slide.spring(shown, dt, 0.23, 0.155, amp);
        }
        if s.leaving && s.fade.v == 0. && s.slide.v == 0. {
            s.panel = None;
            s.platform_anchor = None;
            s.track_menu_anchor = None;
            s.track_menu_rect = None;
            s.track_menu_hotspot_base = None;
            s.editing_source = None;
            s.leaving = false;
            dirty = true;
        }
        s.droplet.tick(dt);
        s.ttl = (s.ttl - dt).max(0.);
        s.flow.tick(dt);
        dirty
    }
}

impl Model {
    pub fn preferred_quality(&self) -> &str {
        self.shell
            .streams
            .get(&self.index())
            .and_then(|song| self.shell.prefs.platform_qualities.get(&song.source))
            .map_or("", String::as_str)
    }
}
