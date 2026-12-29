// 隔离的在线音乐状态，只保存界面所需的数据，不持有账号凭据。
mod access;
pub(crate) use access::SignIn;
mod artwork;
mod cache;
mod card_queue;
mod catalog;
mod install;
mod challenge;
mod comments;
mod post_comment;
mod content;
mod discovery;
pub(crate) mod engine;
mod likes;
mod lx;
mod local_auth;
mod ops;
mod pages;
mod plugin_web_auth_window;
mod priority;
mod process;
mod proxy;
mod qr;
mod quality;
mod release;
mod results;
mod session;
mod snapshot;
mod transport;
mod updates;
mod web_player;

pub use artwork::CoverSize;
pub(crate) use ops::LikeResult;
pub use pages::DetailSnapshot;
pub(crate) use priority::merge_active_order;
pub use priority::sort_plugins_by_priority;
pub use quality::QualityOption;

use serde_json::Value;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub installed_version: String,
    pub latest_version: String,
    pub version: String,
    pub installed: bool,
    pub enabled: bool,
    pub update: bool,
    pub logged_in: bool,
    pub can_login: bool,
    pub nickname: String,
    pub membership: String,
    pub vip: bool,
    pub levels: Vec<QualityOption>,
    pub(crate) player_origin: Option<String>,
    fixed_quality: bool,
    pub avatar: String,
    pub description: String,
    pub icon: String,
    pub order: i32,
    methods: Vec<crate::signin::Method>,
    pub(crate) package: String,
    entry: String,
    pub(crate) web_url: String,
    pub(crate) web_title: String,
    pub(crate) web_hint: String,
    pub(crate) web_token_label: String,
    pub(crate) login_label: String,
    pub(crate) lx: bool,
    pub has_native_addon: bool,
    pub native_addon_approved: bool,
    pub native_addon_error: String,
    pub(crate) password_mode: crate::signin::PasswordAccountMode,
    pub(crate) password_requires_native_addon: bool,
    has_library: bool,
    owner: String,
    epoch: String,
}

impl Default for Plugin {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            installed_version: String::new(),
            latest_version: String::new(),
            version: String::new(),
            installed: false,
            enabled: false,
            update: false,
            logged_in: false,
            can_login: false,
            nickname: String::new(),
            membership: String::new(),
            vip: false,
            levels: Vec::new(),
            player_origin: None,
            fixed_quality: false,
            avatar: String::new(),
            description: String::new(),
            icon: String::new(),
            order: 100,
            methods: Vec::new(),
            package: String::new(),
            entry: String::new(),
            web_url: String::new(),
            web_title: String::new(),
            web_hint: String::new(),
            web_token_label: String::new(),
            login_label: String::new(),
            lx: false,
            has_native_addon: false,
            native_addon_approved: false,
            native_addon_error: String::new(),
            password_mode: crate::signin::PasswordAccountMode::Phone,
            password_requires_native_addon: false,
            has_library: false,
            owner: String::new(),
            epoch: String::new(),
        }
    }
}

impl Plugin {
    pub(crate) fn belongs_to(&self, entry: &Plugin) -> bool {
        !self.package.is_empty() && self.package == entry.id
    }
    pub fn methods(&self) -> &[crate::signin::Method] {
        &self.methods
    }

    pub(crate) fn password_account_mode(&self) -> crate::signin::PasswordAccountMode {
        self.password_mode
    }

    pub(crate) fn password_needs_native_addon_approval(&self) -> bool {
        self.has_native_addon && !self.native_addon_approved && self.password_requires_native_addon
    }

    pub fn auth_hint(&self) -> String {
        self.methods
            .iter()
            .map(|m| m.label())
            .collect::<Vec<_>>()
            .join(" / ")
    }

    pub fn version_badge(&self) -> String {
        if self.update && !self.latest_version.is_empty() && !self.version.is_empty() {
            format!("{} → {}", self.version, self.latest_version)
        } else if self.update && !self.installed_version.is_empty() && !self.version.is_empty() {
            format!("{} → {}", self.installed_version, self.version)
        } else {
            self.version.clone()
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommentItem {
    pub author: String,
    pub avatar: String,
    pub body: String,
    pub likes: u64,
    pub time: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DetailMeta {
    pub source: String,
    pub id: String,
    pub cover: String,
    pub bio: String,
    pub evidence: crate::poster::ArtistEvidence,
}

#[derive(Clone, Default)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: String,
    pub source: String,
    pub id: String,
    pub duration: f64,
    pub liked_at: Option<u64>,
    pub liked_rank: Option<usize>,
    pub popularity: Option<u8>,
    artist_id: String,
    album_id: String,
    pub(crate) data: Value,
}

impl Song {
    pub(crate) fn stream_data(&self) -> Option<&serde_json::Map<String, Value>> {
        self.data.as_object().filter(|data| !data.is_empty())
    }

    pub(crate) fn sync_data(&mut self, data: Option<&serde_json::Map<String, Value>>) {
        if let Some(data) = data {
            if self.stream_data() != Some(data) {
                self.data = Value::Object(data.clone());
            }
        }
    }
}

#[derive(Clone, Default)]
pub struct Shelf {
    pub artist: String,
    pub name: String,
    pub id: String,
    pub source: String,
    pub cover: String,
    pub kind: String,
    pub track_count: Option<u64>,
    artist_id: String,
    pub account: bool,
    pub group: String,
    pub play_count: Option<u64>,
    pub personalized: bool,
    pub bio: String,
    pub evidence: crate::poster::ArtistEvidence,
}
impl Shelf {
    pub fn artist_shelf(&self) -> Option<Self> {
        if self.kind != "album" || !valid_id(&self.artist_id) || self.artist.trim().is_empty() {
            return None;
        }
        Some(Self {
            id: self.artist_id.clone(),
            name: self.artist.clone(),
            source: self.source.clone(),
            kind: "artist".into(),
            ..Default::default()
        })
    }
}
impl Song {
    pub(super) fn has_extra(&self) -> bool {
        self.data.as_object().is_some_and(|m| !m.is_empty())
    }

    pub fn artist_shelf(&self) -> Option<Shelf> {
        let primary = self
            .artist
            .split('/')
            .next()
            .map(str::trim)
            .unwrap_or_default();
        if !valid_id(&self.artist_id) || primary.is_empty() {
            return None;
        }
        Some(Shelf {
            id: self.artist_id.clone(),
            source: self.source.clone(),
            name: primary.to_string(),
            artist: primary.to_string(),
            cover: String::new(),
            kind: "artist".into(),
            track_count: None,
            artist_id: self.artist_id.clone(),
            ..Default::default()
        })
    }

    pub fn album_shelf(&self) -> Option<Shelf> {
        if self.album_id.trim().is_empty() || self.album.trim().is_empty() {
            return None;
        }
        Some(Shelf {
            id: self.album_id.clone(),
            source: self.source.clone(),
            name: self.album.clone(),
            artist: self.artist.clone(),
            cover: self.cover.clone(),
            kind: "album".into(),
            track_count: None,
            artist_id: self.artist_id.clone(),
            ..Default::default()
        })
    }
}

impl Online {
    pub fn preview_message(&self) -> &'static str {
        if self.plugins.iter().any(|p| p.id == self.playing_source && !p.vip
            && p.levels.iter().any(|q| q.requires_vip)) {
            "试听 · 会员权益未确认"
        } else {
            "试听 · 平台仅返回片段"
        }
    }

    pub fn loading_search(&self) -> bool {
        self.group_active(engine::Group::Search)
    }

    pub fn loading_comments(&self) -> bool {
        self.group_active(engine::Group::Comments)
    }

    pub fn loading_lyrics(&self) -> bool {
        self.group_active(engine::Group::Lyrics)
    }

    pub fn loading_playback(&self) -> bool {
        self.group_active(engine::Group::Playback)
    }

    #[cfg(test)]
    pub fn set_lyrics_loading_for_test(&mut self, loading: bool) {
        self.inject_group_pending(engine::Group::Lyrics, usize::from(loading));
    }

    pub fn loading_library(&self) -> bool {
        self.is_starting()
            || self.group_active(engine::Group::Library)
            || self.group_active(engine::Group::Sources)
    }

    pub fn loading_wall(&self) -> bool {
        self.is_starting()
            || self.group_active(engine::Group::Discovery)
            || self.group_active(engine::Group::Home)
    }

    /// 仅统计当前页面用户主动触发的前台请求，排除背景专辑墙发现、封面下载、热词与定时更新检查。
    pub fn loading_foreground(
        &self,
        page: crate::model::Page,
        library_only: bool,
        query_empty: bool,
    ) -> bool {
        use crate::model::Page;
        use engine::Group;
        match page {
            Page::Search => !library_only && !query_empty && self.group_active(Group::Search),
            Page::Wall => false,
            Page::Home => self.is_starting() || self.group_active(Group::Home),
            Page::Discover | Page::Remote => self.group_active(Group::Search),
            Page::Favorites => self.group_active(Group::Likes),
            Page::Sources => {
                self.is_starting()
                    || self.group_active(Group::Sources)
                    || self.group_active(Group::Hub)
                    || self.group_active(Group::Mutation)
            }
            Page::Settings => self.group_active(Group::Mutation),
            Page::Flow => self.group_active(Group::Home) || self.group_active(Group::Search),
            Page::Collection | Page::Browse(_) => {
                self.group_active(Group::Home) || self.group_active(Group::Library)
            }
            Page::Library
            | Page::History
            | Page::Report
            | Page::Playlist(_)
            | Page::Album(_)
            | Page::Artist(_) => false,
        }
    }

    pub fn hash_ui(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.ready.hash(h);
        self.accepted.hash(h);
        self.has_more.hash(h);
        self.discovery_pending.hash(h);
        self.plugin_ver.hash(h);
        self.account_ver.hash(h);
        self.content_rev.hash(h);
        self.images.revision().hash(h);
        self.selected.hash(h);
        self.status.hash(h);
        self.sign_in.as_ref().map(|v| (v.method, v.site_opened, &v.error, v.busy)).hash(h);
        self.current_preview.hash(h);
        self.current_actual_quality_id.hash(h);
        self.current_quality_label.hash(h);
        for option in &self.quality_options {
            option.id.hash(h);
            option.label.hash(h);
        }
        self.loading_playback().hash(h);
        self.lx_status.hash(h);
        self.hub.hash(h);
        self.explore_topic.hash(h);
        self.explore_seed.hash(h);
        self.update_count().hash(h);
        self.force_update_hash().hash(h);
        self.release.busy.hash(h);
        self.release.refresh_busy.hash(h);
        self.release.has_offer().hash(h);
        self.release.message.hash(h);
        self.release.notes.hash(h);
        self.plugins.len().hash(h);
        for p in &self.plugins {
            p.id.hash(h);
            p.enabled.hash(h);
            p.logged_in.hash(h);
            p.update.hash(h);
            p.nickname.hash(h);
            p.has_native_addon.hash(h);
            p.native_addon_approved.hash(h);
            p.native_addon_error.hash(h);
        }
        self.catalog.len().hash(h);
        self.songs.len().hash(h);
        self.recommend.len().hash(h);
        self.shelves.len().hash(h);
        self.discovery.len().hash(h);
        self.results.len().hash(h);
        self.hot_words.len().hash(h);
        self.comment_total.hash(h);
        self.likes.pending.hash(h);
        self.likes.message.hash(h);
        self.likes_count(0).hash(h);
        self.proxy.address().hash(h);
        self.proxy.busy.hash(h);
        self.proxy.dirty.hash(h);
        self.proxy.message.hash(h);
        self.proxy.effective.hash(h);
        self.proxy.probes.len().hash(h);
        self.direct.is_some().hash(h);
        self.loading_lyrics().hash(h);
        self.playing_card
            .as_ref()
            .map(|s| (&s.source, &s.id))
            .hash(h);
    }
}

pub struct Playback {
    pub url: String,
    pub song: Song,
    pub lrc: String,
    pub quality: String,
    pub actual_quality: String,
    pub quality_label: String,
    pub is_preview: bool,
    pub lx: bool,
    pub(crate) switching: bool,
    pub(crate) options: Vec<QualityOption>,
}

#[derive(Default)]
pub struct Online {
    direct: Option<card_queue::Request>,
    playing_card: Option<Shelf>,
    pub ready: bool,
    pub snapshot: Option<Vec<Song>>,
    pub proxy: proxy::ConfigState,
    pub has_more: bool,
    paging_paused: bool,
    pub sign_in: Option<SignIn>,
    pub qr: Option<(usize, PathBuf)>,
    qr_file: Option<std::fs::File>,
    qr_refresh: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    paged: bool,
    cursor: Option<pages::Cursor>,
    pub likes: likes::Likes,
    pub release: release::Release,
    pub status: String,
    pub lx_status: String,
    pub plugins: Vec<Plugin>,
    pub catalog: Vec<Plugin>,
    pub installing: std::collections::HashSet<String>,
    pub failed_installs: std::collections::HashSet<String>,
    pub accepted: bool,
    pub hub: String,
    pub selected: String,
    primary_source: String,
    source_order: Vec<String>,
    pub songs: Vec<Song>,
    pub recommend: Vec<Song>,
    pub shelves: Vec<Shelf>,
    pub discovery: Vec<Shelf>,
    discovery_pending: bool,
    pub hot_words: Vec<String>,
    pub explore_topic: String,
    pub explore_seed: u64,
    hot_requested: Option<std::time::Instant>,
    pub results: Vec<Shelf>,
    pub detail_meta: Option<DetailMeta>,
    pub comments: Vec<CommentItem>,
    pub composer: post_comment::Composer,
    pub comment_total: usize,
    pub comments_latest: bool,
    pub comments_has_more: bool,
    pub comments_loading_more: bool,
    comment_cursor: Option<comments::CommentCursor>,
    comment_count_cache: std::collections::HashMap<String, usize>,
    comment_count_requested: Option<String>,
    pub qualities: Vec<String>,
    pub quality_options: Vec<QualityOption>,
    pub supports_quality_switch: bool,
    pub current_quality_id: String,
    pub current_actual_quality_id: String,
    pub current_quality_label: String,
    pub pending_quality_label: Option<(String, String)>,
    pub current_preview: bool,
    pub page_total: Option<usize>,
    quality_state: quality::QualityState,
    search_cache: cache::SearchCache,
    search_buckets: results::SearchBuckets,
    updates: updates::UpdateReminder,
    plugin_ver: u64,
    account_ver: u64,
    pub(super) content_rev: u64,
    root: PathBuf,
    retry_catalog: bool,
    invalidated: Vec<String>,
    suspended: Vec<String>,
    last_restart: Option<std::time::Instant>,
    playing_source: String,
    runtime: engine::Runtime,
    images: artwork::Images,
    flow_cover_probed: std::collections::HashSet<String>,
    flow_cover_resolved: Vec<(String, Vec<String>)>,
    playback: Option<Playback>,
    lyrics: Option<String>,
    resolved: bool,
    keyword: String,
    like_feedback: std::collections::VecDeque<ops::LikeFeedback>,
    diag_notice: Option<String>,
}

fn string(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

pub(super) fn normalize_image_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut upgraded = if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_string()
    };
    if upgraded.contains("{size}") {
        upgraded = upgraded.replace("{size}", "400");
    }
    if upgraded.contains("{w}") || upgraded.contains("{h}") {
        upgraded = upgraded.replace("{w}", "600").replace("{h}", "600");
    }
    upgraded
}

/// 保留原始档位键，大小写不一致时只接受唯一匹配。
pub(crate) fn declared_quality<'a>(rows: &'a [QualityOption], id: &str) -> Option<&'a QualityOption> {
    rows.iter().find(|row| row.id == id).or_else(|| {
        let mut matches = rows.iter().filter(|row| row.id.eq_ignore_ascii_case(id));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    })
}

fn valid_id(id: &str) -> bool {
    !matches!(id, "" | "." | "..")
        && id.len() <= 256
        && !id.contains(['\\', '/'])
        && !id.chars().any(char::is_control)
}

fn array(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

#[cfg(test)]
pub(crate) mod tests;
