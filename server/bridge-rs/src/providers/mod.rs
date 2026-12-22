// 内置多平台合规音乐适配器注册中心：统一管理网易云、QQ、酷狗、酷我、汽水、Apple Music 与 B 站的启停、检索、播控与鉴权。

pub mod apple_music;
pub mod bilibili;
pub mod discover;
pub mod hot_search;
pub mod itunes;
pub mod kugou;
pub mod kugou_auth;
pub mod kuwo;
pub mod netease;
pub mod netease_catalog;
pub mod netease_eapi;
pub mod qishui;
pub mod qqmusic;
pub mod qqmusic_auth;

use crate::domain::models::{ActiveSourceSummary, PluginEnableMode, PluginFormat};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct BuiltInPlatformMeta {
    pub id: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    pub brand_color: &'static str,
    pub palette: [&'static str; 4],
    pub glyph: &'static str,
    pub description: &'static str,
    pub supports_qr: bool,
    pub supports_cookie: bool,
    pub web_login_url: Option<&'static str>,
    pub has_library: bool,
    pub capabilities: &'static [&'static str],
}

pub const BUILTIN_PLATFORMS: &[BuiltInPlatformMeta] = &[
    BuiltInPlatformMeta {
        id: "netease",
        name: "网易云音乐",
        short_name: "网易云",
        brand_color: "#E60026",
        palette: ["#E60026", "#FF3B5C", "#3A0B14", "#1A0A0D"],
        glyph: "N",
        description: "热歌推荐、聚合搜歌、双语歌词、听友热评与网易云扫码登录同步歌单",
        supports_qr: true,
        supports_cookie: true,
        web_login_url: None,
        has_library: true,
        capabilities: &[
            "recommendations@1", "search@1", "playback.audio@1",
            "lyrics@1", "coda.comments@1", "auth@1", "library@1",
        ],
    },
    BuiltInPlatformMeta {
        id: "qqmusic",
        name: "QQ 音乐",
        short_name: "QQ音乐",
        brand_color: "#22C55E",
        palette: ["#22C55E", "#10B981", "#0C2D1B", "#081A10"],
        glyph: "Q",
        description: "流行热榜、海量曲库搜索、同步歌词与 QQ / 微信扫码登录",
        supports_qr: true,
        supports_cookie: true,
        web_login_url: None,
        has_library: false,
        capabilities: &["recommendations@1", "search@1", "playback.audio@1", "lyrics@1", "auth@1"],
    },
    BuiltInPlatformMeta {
        id: "kugou",
        name: "酷狗音乐",
        short_name: "酷狗",
        brand_color: "#0088FF",
        palette: ["#0088FF", "#38BDF8", "#0A2340", "#071426"],
        glyph: "K",
        description: "酷狗 TOP500 榜单、全网曲库检索、标准同步歌词与官方扫码登录",
        supports_qr: true,
        supports_cookie: true,
        web_login_url: None,
        has_library: false,
        capabilities: &["recommendations@1", "search@1", "playback.audio@1", "lyrics@1", "auth@1"],
    },
    BuiltInPlatformMeta {
        id: "kuwo",
        name: "酷我音乐",
        short_name: "酷我",
        brand_color: "#F59E0B",
        palette: ["#F59E0B", "#FBBF24", "#3B2406", "#1C1204"],
        glyph: "W",
        description: "酷我飙升热榜、精选歌单、全曲库检索、高码公开音频流与同步歌词",
        supports_qr: false,
        supports_cookie: true,
        web_login_url: None,
        has_library: false,
        capabilities: &["recommendations@1", "search@1", "playback.audio@1", "lyrics@1", "auth@1"],
    },
    BuiltInPlatformMeta {
        id: "qishui",
        name: "汽水音乐",
        short_name: "汽水",
        brand_color: "#10B981",
        palette: ["#10B981", "#2DD4BF", "#072E24", "#041A14"],
        glyph: "S",
        description: "汽水潮流热歌榜、精选歌单、逐字歌词、听友热评与字节 VOD 公开流",
        supports_qr: false,
        supports_cookie: true,
        web_login_url: None,
        has_library: false,
        capabilities: &[
            "recommendations@1", "search@1", "playback.audio@1",
            "lyrics@1", "coda.comments@1", "auth@1",
        ],
    },
    BuiltInPlatformMeta {
        id: "itunes",
        name: "Apple Music",
        short_name: "Apple",
        brand_color: "#FA2D48",
        palette: ["#FA2D48", "#FF5C77", "#360E18", "#1A080D"],
        glyph: "A",
        description: "Apple 官方榜单、精选歌单与高清封面；支持通过 Apple 官方页面登录同步 iCloud 资料库",
        supports_qr: false,
        supports_cookie: true,
        web_login_url: Some(apple_music::APPLE_OFFICIAL_LOGIN_URL),
        has_library: true,
        capabilities: &[
            "recommendations@1", "search@1", "playback.audio@1",
            "lyrics@1", "auth@1", "library@1",
        ],
    },
    BuiltInPlatformMeta {
        id: "bilibili",
        name: "哔哩哔哩音乐",
        short_name: "B站音乐",
        brand_color: "#FB7299",
        palette: ["#FB7299", "#FF8FB1", "#381222", "#1C0A12"],
        glyph: "B",
        description: "B 站音乐区排行榜、高清音频流直播与 B 站官方扫码登录",
        supports_qr: true,
        supports_cookie: true,
        web_login_url: None,
        has_library: false,
        capabilities: &["recommendations@1", "search@1", "playback.audio@1", "auth@1"],
    },
];

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PlatformToggleFile {
    #[serde(default)]
    disabled_ids: Vec<String>,
}

pub struct BuiltInProviderRegistry {
    config_path: PathBuf,
    disabled_ids: Mutex<HashSet<String>>,
    netease_device_id: String,
    netease_qr_sessions: Mutex<HashMap<String, netease_eapi::NeteaseQrSession>>,
    qq_qr_sessions: Mutex<HashMap<String, qqmusic_auth::QqQrSession>>,
    kugou_qr_sessions: Mutex<HashMap<String, kugou_auth::KugouQrSession>>,
}

impl BuiltInProviderRegistry {
    pub fn new(data_dir: &Path) -> Self {
        let config_path = data_dir.join("builtin-platforms.json");
        let disabled: HashSet<String> = fs::read_to_string(&config_path)
            .ok()
            .and_then(|t| serde_json::from_str::<PlatformToggleFile>(&t).ok())
            .map(|f| f.disabled_ids.into_iter().collect())
            .unwrap_or_default();
        let netease_device_id = netease_eapi::load_or_create_device_id(data_dir);
        Self {
            config_path,
            disabled_ids: Mutex::new(disabled),
            netease_device_id,
            netease_qr_sessions: Mutex::new(HashMap::new()),
            qq_qr_sessions: Mutex::new(HashMap::new()),
            kugou_qr_sessions: Mutex::new(HashMap::new()),
        }
    }

    pub fn find_meta(&self, id: &str) -> Option<&'static BuiltInPlatformMeta> {
        BUILTIN_PLATFORMS.iter().find(|p| p.id == id)
    }

    pub fn is_builtin(&self, id: &str) -> bool {
        self.find_meta(id).is_some()
    }

    pub fn is_enabled(&self, id: &str) -> bool {
        self.is_builtin(id)
            && !self
                .disabled_ids
                .lock()
                .map(|g| g.contains(id))
                .unwrap_or(false)
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> Result<bool, String> {
        if !self.is_builtin(id) {
            return Err(format!("未知内置平台: {id}"));
        }
        let mut guard = self
            .disabled_ids
            .lock()
            .map_err(|_| "平台状态锁异常".to_string())?;
        if enabled {
            guard.remove(id);
        } else {
            guard.insert(id.to_string());
        }
        let payload = PlatformToggleFile {
            disabled_ids: guard.iter().cloned().collect(),
        };
        if let Ok(text) = serde_json::to_string_pretty(&payload) {
            let _ = fs::write(&self.config_path, text);
        }
        Ok(enabled)
    }

    pub fn list_active_sources(&self) -> Vec<ActiveSourceSummary> {
        BUILTIN_PLATFORMS
            .iter()
            .filter(|m| self.is_enabled(m.id))
            .map(|m| to_source_summary(m, true))
            .collect()
    }

    pub fn list_all_sources(&self) -> Vec<ActiveSourceSummary> {
        BUILTIN_PLATFORMS
            .iter()
            .map(|m| to_source_summary(m, self.is_enabled(m.id)))
            .collect()
    }

    pub fn inspect_auth(&self, id: &str) -> Value {
        let Some(m) = self.find_meta(id) else {
            return json!({ "supported": false });
        };
        let qr_channels = if id == "qqmusic" {
            json!([
                { "id": "qq", "label": "QQ 扫码登录" },
                { "id": "wx", "label": "微信扫码登录" }
            ])
        } else {
            json!([])
        };
        json!({
            "supported": m.supports_qr || m.supports_cookie || m.web_login_url.is_some(),
            "qr": m.supports_qr,
            "sms": false,
            "cookie": m.supports_cookie,
            "webLogin": m.web_login_url.is_some(),
            "webLoginUrl": m.web_login_url,
            "qrChannels": qr_channels,
            "hasLibrary": m.has_library,
            "hasLogout": m.supports_qr || m.supports_cookie || m.web_login_url.is_some(),
            "hasProfile": m.supports_qr || m.supports_cookie || m.web_login_url.is_some(),
        })
    }

    pub async fn recommend(&self, client: &reqwest::Client, id: &str, cookie: Option<&str>) -> Vec<Value> {
        match id {
            "netease" => netease::recommend(client, cookie).await,
            "qqmusic" => qqmusic::recommend(client, cookie).await,
            "kugou" => kugou::recommend(client).await,
            "kuwo" => kuwo::recommend(client).await,
            "qishui" => qishui::recommend(client).await,
            "itunes" => itunes::recommend(client, cookie).await,
            "bilibili" => bilibili::recommend(client, cookie).await,
            _ => Vec::new(),
        }
    }

    pub async fn recommend_playlists(&self, client: &reqwest::Client, id: &str, cookie: Option<&str>) -> Vec<Value> {
        match id {
            "netease" => discover::netease_recommend_playlists(client, cookie).await,
            "qqmusic" => discover::qq_recommend_playlists(client).await,
            "kuwo" => kuwo::recommend_playlists(client).await,
            "qishui" => qishui::recommend_playlists(client).await,
            "itunes" => apple_music::recommend_playlists(client, cookie).await,
            _ => Vec::new(),
        }
    }

    pub async fn recommend_albums(&self, client: &reqwest::Client, id: &str, cookie: Option<&str>) -> Vec<Value> {
        match id {
            "netease" => discover::netease_recommend_albums(client, cookie).await,
            "qqmusic" => discover::qq_recommend_albums(client).await,
            "itunes" => apple_music::recommend_albums(client, cookie).await,
            _ => Vec::new(),
        }
    }

    pub async fn hot_search_keywords(&self, client: &reqwest::Client, source_id: &str) -> Vec<String> {
        let enabled: Vec<String> = self.list_active_sources().into_iter().map(|s| s.id).collect();
        hot_search::fetch_hot_keywords(client, source_id, &enabled).await
    }

    pub async fn search(
        &self,
        client: &reqwest::Client,
        id: &str,
        keyword: &str,
        limit: u64,
        offset: u64,
        cookie: Option<&str>,
    ) -> Result<Vec<Value>, String> {
        match id {
            "netease" => netease::search(client, keyword, limit, offset, cookie).await,
            "qqmusic" => qqmusic::search(client, keyword, limit, offset, cookie).await,
            "kugou" => kugou::search(client, keyword, limit).await,
            "kuwo" => kuwo::search(client, keyword, limit, offset).await,
            "qishui" => qishui::search(client, keyword, limit).await,
            "itunes" => itunes::search(client, keyword, limit).await,
            "bilibili" => bilibili::search(client, keyword, limit, cookie).await,
            _ => Err(format!("未知内置平台: {id}")),
        }
    }

    pub async fn resolve_audio(
        &self,
        client: &reqwest::Client,
        id: &str,
        song: &Value,
        quality: &str,
        cookie: Option<&str>,
    ) -> Option<Value> {
        match id {
            "netease" => netease::resolve_audio(client, song, quality, cookie).await,
            "qqmusic" => qqmusic::resolve_audio(client, song, cookie).await,
            "kugou" => kugou::resolve_audio(client, song).await,
            "kuwo" => kuwo::resolve_audio(client, song, cookie).await,
            "qishui" => qishui::resolve_audio(client, song).await,
            "itunes" => itunes::resolve_audio(client, song).await,
            "bilibili" => bilibili::resolve_audio(client, song, cookie).await,
            _ => None,
        }
    }

    pub async fn resolve_lyrics(
        &self,
        client: &reqwest::Client,
        id: &str,
        song: &Value,
        cookie: Option<&str>,
    ) -> Option<Value> {
        match id {
            "netease" => netease::resolve_lyrics(client, song, cookie).await,
            "qqmusic" => qqmusic::resolve_lyrics(client, song).await,
            "kugou" => kugou::resolve_lyrics(client, song).await,
            "kuwo" => kuwo::resolve_lyrics(client, song).await,
            "qishui" => qishui::resolve_lyrics(client, song).await,
            "itunes" => apple_music::resolve_lyrics(client, song, cookie).await,
            _ => None,
        }
    }

    pub async fn fetch_comments(
        &self,
        client: &reqwest::Client,
        id: &str,
        song: &Value,
        sort: &str,
        limit: u64,
        offset: u64,
    ) -> (Vec<Value>, u64) {
        match id {
            "netease" => netease::fetch_comments(client, song, sort, limit, offset).await,
            "qishui" => qishui::fetch_comments(client, song, limit).await,
            _ => (Vec::new(), 0),
        }
    }

    pub async fn create_qr(
        &self,
        client: &reqwest::Client,
        id: &str,
        channel: Option<&str>,
    ) -> Result<Value, String> {
        match id {
            "netease" => netease_eapi::create_qr(client, &self.netease_device_id, &self.netease_qr_sessions).await,
            "qqmusic" => qqmusic_auth::create_qr(client, &self.qq_qr_sessions, channel).await,
            "kugou" => kugou_auth::create_qr(client, &self.kugou_qr_sessions).await,
            "bilibili" => bilibili::create_qr(client).await,
            _ => Err("该平台暂不支持扫码登录".to_string()),
        }
    }

    pub async fn poll_qr(&self, client: &reqwest::Client, id: &str, key: &str) -> Result<Value, String> {
        match id {
            "netease" => netease_eapi::poll_qr(client, &self.netease_device_id, &self.netease_qr_sessions, key).await,
            "qqmusic" => qqmusic_auth::poll_qr(client, &self.qq_qr_sessions, key).await,
            "kugou" => kugou_auth::poll_qr(client, &self.kugou_qr_sessions, key).await,
            "bilibili" => bilibili::poll_qr(client, key).await,
            _ => Err("该平台暂不支持扫码登录".to_string()),
        }
    }

    pub fn cancel_qr(&self, id: &str, key: &str) {
        match id {
            "qqmusic" => { if let Ok(mut m) = self.qq_qr_sessions.lock() { m.remove(key); } }
            "netease" => { if let Ok(mut m) = self.netease_qr_sessions.lock() { m.remove(key); } }
            "kugou" => { if let Ok(mut m) = self.kugou_qr_sessions.lock() { m.remove(key); } }
            _ => {}
        }
    }

    pub async fn get_profile(&self, client: &reqwest::Client, id: &str, cookie: &str) -> (Option<Value>, Option<Value>) {
        match id {
            "netease" => netease::get_profile(client, cookie).await,
            "qqmusic" => qqmusic_auth::get_profile(client, cookie).await,
            "kugou" => kugou_auth::get_profile(cookie).await,
            "kuwo" => (Some(json!({ "nickname": "酷我听友" })), None),
            "qishui" => (Some(json!({ "nickname": "汽水听友" })), None),
            "itunes" => apple_music::get_profile(client, cookie).await,
            "bilibili" => bilibili::get_profile(client, cookie).await,
            _ => (None, None),
        }
    }

    pub async fn get_library(&self, client: &reqwest::Client, id: &str, cookie: &str) -> Value {
        match id {
            "netease" => netease::get_library(client, cookie).await,
            "itunes" => apple_music::get_library(client, cookie).await,
            _ => json!({
                "sourceId": id, "playlists": [], "likedSongs": [],
                "albums": [], "artists": [], "recentSongs": [],
            }),
        }
    }

    pub async fn get_playlist_detail(
        &self,
        client: &reqwest::Client,
        source_id: &str,
        playlist_id: &str,
        cookie: Option<&str>,
    ) -> Option<Value> {
        match source_id {
            "netease" if playlist_id == "netease-daily-recommend" => {
                discover::netease_daily_playlist_detail(client, cookie).await
            }
            "netease" => netease::get_playlist_detail(client, playlist_id, cookie).await,
            "qqmusic" => discover::qq_get_playlist_detail(client, playlist_id).await,
            "kuwo" => kuwo::get_playlist_detail(client, playlist_id).await,
            "qishui" => qishui::get_playlist_detail(client, playlist_id).await,
            "itunes" => apple_music::get_playlist_detail(client, playlist_id, cookie).await,
            _ => None,
        }
    }

    pub async fn search_catalog(
        &self,
        client: &reqwest::Client,
        id: &str,
        keyword: &str,
        search_type: &str,
        limit: u64,
        offset: u64,
        cookie: Option<&str>,
    ) -> Result<Vec<Value>, String> {
        match (id, search_type) {
            ("netease", "artists" | "albums" | "playlists") => {
                netease_catalog::search_catalog(client, keyword, search_type, limit, offset, cookie).await
            }
            ("kuwo", "artists") => kuwo::search_artists(client, keyword, limit).await,
            ("kuwo", "albums") => kuwo::search_albums(client, keyword, limit).await,
            ("qishui", "artists" | "albums" | "playlists") => {
                qishui::search_catalog(client, keyword, search_type, limit).await
            }
            ("itunes", "albums") => itunes::search_albums(client, keyword, limit).await,
            (_, "songs") => self.search(client, id, keyword, limit, offset, cookie).await,
            _ => Ok(Vec::new()),
        }
    }

    pub async fn get_artist_detail(
        &self,
        client: &reqwest::Client,
        source_id: &str,
        artist_id: &str,
        fallback_name: Option<&str>,
        cookie: Option<&str>,
    ) -> Option<Value> {
        if source_id == "netease" {
            return netease_catalog::get_artist_detail(client, artist_id, fallback_name, cookie).await;
        }
        // 非网易云来源点击查看歌手时，合规以歌手名在网易云公开曲库检索完整歌手页与专辑
        let lookup = fallback_name.filter(|s| !s.trim().is_empty()).unwrap_or(artist_id);
        netease_catalog::get_artist_detail(client, "", Some(lookup), cookie).await
    }

    pub async fn get_album_detail(
        &self,
        client: &reqwest::Client,
        source_id: &str,
        album_id: &str,
        fallback_name: Option<&str>,
        fallback_artist: Option<&str>,
        cookie: Option<&str>,
    ) -> Option<Value> {
        if source_id == "itunes" {
            if let Some(al) = itunes::get_album_detail(client, album_id).await {
                return Some(al);
            }
        }
        if source_id == "netease" {
            return netease_catalog::get_album_detail(client, album_id, fallback_name, fallback_artist, cookie).await;
        }
        netease_catalog::get_album_detail(client, "", fallback_name, fallback_artist, cookie).await
    }
}

fn to_source_summary(m: &BuiltInPlatformMeta, enabled: bool) -> ActiveSourceSummary {
    ActiveSourceSummary {
        id: m.id.to_string(),
        plugin_id: format!("builtin.{id}", id = m.id),
        name: m.name.to_string(),
        short_name: m.short_name.to_string(),
        mode: if enabled {
            PluginEnableMode::Enabled
        } else {
            PluginEnableMode::Disabled
        },
        capabilities: m.capabilities.iter().map(|s| (*s).to_string()).collect(),
        palette: Some([
            m.palette[0].to_string(),
            m.palette[1].to_string(),
            m.palette[2].to_string(),
            m.palette[3].to_string(),
        ]),
        glyph: Some(m.glyph.to_string()),
        format: PluginFormat::Coda,
    }
}

/// 从上游 HTTP 响应收集所有 Set-Cookie 键值对并拼合为标准 Cookie 请求头。
pub(crate) fn collect_set_cookies(headers: &reqwest::header::HeaderMap) -> String {
    let mut parts: Vec<String> = Vec::new();
    for val in headers.get_all(reqwest::header::SET_COOKIE) {
        if let Ok(s) = val.to_str() {
            if let Some(pair) = s.split(';').next() {
                let trimmed = pair.trim();
                if !trimmed.is_empty() && trimmed.contains('=') {
                    parts.push(trimmed.to_string());
                }
            }
        }
    }
    parts.join("; ")
}

/// 统一将 http 封面地址升级为 https，保证全端图文加载稳定。
pub(crate) fn normalize_cover_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(rest) = trimmed.strip_prefix("//") {
        format!("https://{rest}")
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    }
}
