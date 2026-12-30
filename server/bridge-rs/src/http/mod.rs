// Axum HTTP 网关路由主入口：纯插件沙盒桥接架构（零内置商业平台），统一装配插件下载/管理、鉴权、媒体聚合、代理与跨端同步路由。

mod album_fallback;
pub mod auth;
pub mod bootstrap;
mod catalog_variants;
pub mod desktop_auth;
pub mod discovery;
mod favorites_sort;
mod image_cache;
pub mod image_resize;
mod library_like;
mod liked_time;
mod media;
pub mod media_blob;
mod media_comments;
mod post_comment;
mod media_detail_page;
mod media_lyrics;
mod media_match;
mod media_playback;
mod media_quality;
mod quality_labels;
mod media_recommend;
mod media_search;
pub mod network;
mod network_sys;
mod playback_session;
pub mod plugin_updater;
mod plugins;
pub mod proxy;
mod sources;
mod sync;
pub mod update;

use crate::domain::auth_store::AuthSessionStore;
use crate::domain::session_scope::Scope;
use crate::domain::models::BRIDGE_VERSION;
use crate::http::desktop_auth::{DesktopSession, StandaloneToken};
use crate::http::media_blob::MediaBlobStore;
use crate::http::network::NetworkProxyManager;
use crate::http::plugin_updater::PluginUpdateManager;
use crate::http::proxy::ProxyTicketStore;
use crate::http::update::UpdateManager;
use crate::runtime::lx_manager::LxSourceManager;
use crate::runtime::plugin_manager::PluginManager;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde::Deserializer;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 兼容多端查询参数布尔格式（true/false/1/0/yes/no/on/off，大小写不敏感）。
pub(crate) fn deserialize_flexible_bool<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    struct FlexBoolVisitor;
    impl<'de> serde::de::Visitor<'de> for FlexBoolVisitor {
        type Value = bool;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("boolean or 1/0/true/false/yes/no string")
        }
        fn visit_bool<E>(self, v: bool) -> Result<bool, E> {
            Ok(v)
        }
        fn visit_i64<E>(self, v: i64) -> Result<bool, E> {
            Ok(v != 0)
        }
        fn visit_u64<E>(self, v: u64) -> Result<bool, E> {
            Ok(v != 0)
        }
        fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<bool, E> {
            match v.trim().to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => Ok(true),
                "" | "0" | "false" | "no" | "off" => Ok(false),
                other => Err(E::custom(format!("无效布尔参数: {other}"))),
            }
        }
    }
    deserializer.deserialize_any(FlexBoolVisitor)
}

/// 轻量并发安全内存 TTL 缓存，加速热搜词、详情与重复聚合检索，避免高频重复穿透慢速上游。
pub struct MediaResponseCache {
    entries: Mutex<HashMap<String, (Instant, Value, Scope)>>,
    max_entries: usize,
}

impl MediaResponseCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            max_entries: max_entries.max(32),
        }
    }

    pub fn get(&self, key: &str) -> Option<Value> {
        self.get_scoped(key).map(|(value, _)| value)
    }

    fn get_scoped(&self, key: &str) -> Option<(Value, Scope)> {
        let now = Instant::now();
        let mut map = self.entries.lock().ok()?;
        if let Some((expires_at, val, scope)) = map.get(key) {
            if *expires_at > now && scope.current() {
                return Some((val.clone(), scope.clone()));
            }
            map.remove(key);
        }
        None
    }

    pub fn insert(&self, key: String, value: Value, ttl: Duration) {
        self.insert_scoped(key, value, ttl, Scope::default());
    }

    fn insert_scoped(&self, key: String, value: Value, ttl: Duration, scope: Scope) {
        let Ok(mut map) = self.entries.lock() else { return };
        if !scope.current() { return; }
        let now = Instant::now();
        if map.len() >= self.max_entries {
            map.retain(|_, (exp, _, scope)| *exp > now && scope.current());
            if map.len() >= self.max_entries {
                let drop_n = (self.max_entries / 3).max(1);
                let keys: Vec<String> = map.keys().take(drop_n).cloned().collect();
                for k in keys {
                    map.remove(&k);
                }
            }
        }
        map.insert(key, (now + ttl, value, scope));
    }

    pub fn clear(&self) {
        if let Ok(mut map) = self.entries.lock() {
            map.clear();
        }
    }

    pub fn remove_prefix(&self, prefix: &str) {
        if let Ok(mut map) = self.entries.lock() {
            map.retain(|k, _| !k.starts_with(prefix));
        }
    }
}

pub struct BridgeState {
    pub data_dir: PathBuf,
    pub sync_path: PathBuf,
    pub auth_store: Arc<AuthSessionStore>,
    pub plugin_manager: PluginManager,
    pub lx_manager: LxSourceManager,
    pub media_blobs: Arc<MediaBlobStore>,
    pub proxy_tickets: ProxyTicketStore,
    pub plugin_updater: PluginUpdateManager,
    pub update_manager: UpdateManager,
    pub network: Arc<NetworkProxyManager>,
    pub http_client: reqwest::Client,
    pub media_cache: MediaResponseCache,
    pub desktop_session: Option<DesktopSession>,
    pub standalone_token: Option<StandaloneToken>,
}

impl BridgeState {
    pub fn http_for_overseas(&self) -> reqwest::Client {
        self.network.overseas_client()
    }

    pub fn http_for_source(&self, source_id: &str) -> reqwest::Client {
        self.network.client_for_source(source_id)
    }

    pub fn http_for_url(&self, raw_url: &str) -> reqwest::Client {
        self.network.client_for_url(raw_url)
    }

    pub fn new(data_dir: PathBuf) -> Result<Arc<Self>, String> {
        Self::new_with_auth(data_dir, None, None)
    }

    pub fn new_with_desktop_session(
        data_dir: PathBuf,
        desktop_session: Option<DesktopSession>,
    ) -> Result<Arc<Self>, String> {
        Self::new_with_auth(data_dir, desktop_session, None)
    }

    pub fn new_with_auth(
        data_dir: PathBuf,
        desktop_session: Option<DesktopSession>,
        standalone_token: Option<StandaloneToken>,
    ) -> Result<Arc<Self>, String> {
        fs::create_dir_all(&data_dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
        let network = Arc::new(NetworkProxyManager::new(&data_dir)?);
        let http_client = network.direct_client();
        let media_blobs = Arc::new(MediaBlobStore::new(&data_dir)?);
        let plugin_manager = PluginManager::new(&data_dir, network.clone(), media_blobs.clone())?;
        let lx_manager = LxSourceManager::new(&data_dir, network.clone())?;
        Ok(Arc::new(Self {
            sync_path: data_dir.join("sync-snapshot.json"),
            data_dir,
            auth_store: plugin_manager.auth_store.clone(),
            plugin_manager,
            lx_manager,
            media_blobs,
            proxy_tickets: ProxyTicketStore::default(),
            plugin_updater: PluginUpdateManager::default(),
            update_manager: UpdateManager::default(),
            network,
            http_client,
            media_cache: MediaResponseCache::new(256),
            desktop_session,
            standalone_token,
        }))
    }

    /// 兼容历史测试入口（纯插件模式下与 new 完全等价）。
    pub fn new_without_builtins(data_dir: PathBuf) -> Result<Arc<Self>, String> {
        Self::new(data_dir)
    }
}

pub fn create_router(state: Arc<BridgeState>) -> Router {
    let desktop_session = state.desktop_session.clone();
    let router = Router::new()
        .route("/api/health", get(health))
        .route("/api/bootstrap", get(bootstrap::get_bootstrap))
        .route("/api/bootstrap/config", post(bootstrap::set_bootstrap_config))
        .route("/api/bootstrap/disclaimer", post(bootstrap::accept_disclaimer))
        .route("/api/bootstrap/connect", post(bootstrap::connect_bootstrap_platforms))
        .route("/api/platforms/{id}/toggle", patch(sources::toggle_platform))
        .route("/api/plugins", get(plugins::list_plugins))
        .route("/api/plugins/update-status", get(plugin_updater::get_update_status))
        .route("/api/plugins/update-events", get(plugin_updater::stream_update_events))
        .route("/api/plugins/force-update", post(plugin_updater::trigger_force_update))
        .route("/api/plugins/install-zip", post(plugins::install_plugin_zip))
        .route("/api/plugins/install-url", post(plugins::install_plugin_url))
        .route("/api/plugins/install-dir", post(plugins::install_plugin_dir))
        .route("/api/plugins/{id}/icon", get(plugins::get_plugin_icon))
        .route("/api/plugins/{id}/mode", patch(plugins::set_plugin_mode))
        .route("/api/plugins/{id}/native-addon", patch(plugins::set_plugin_native_addon))
        .route("/api/plugins/{id}", delete(plugins::uninstall_plugin))
        .route(
            "/api/plugin-repos",
            get(plugins::list_repos)
                .post(plugins::add_repo)
                .delete(plugins::remove_repo),
        )
        .route("/api/plugin-repos/fetch", get(plugins::fetch_repo))
        .route("/api/lx-sources", get(plugins::list_lx).post(plugins::install_lx))
        .route("/api/lx-sources/{id}", patch(plugins::toggle_lx).delete(plugins::remove_lx))
        .route("/api/logs", get(plugins::get_logs))
        .route("/api/sources", get(sources::list_sources))
        .route("/api/sources/{id}/invoke", post(sources::invoke_source))
        .route("/api/sources/{id}/library", get(sources::get_source_library))
        .route("/api/sources/{id}/liked-songs", get(sources::get_source_liked_songs_page))
        .route("/api/favorites/liked-songs", get(favorites_sort::get_favorites_liked_songs_page))
        .route("/api/library/like", post(library_like::set_track_liked))
        .route("/api/auth/summary", get(auth::get_auth_summary))
        .route("/api/sources/{id}/auth/state", get(auth::get_source_auth_state))
        .route("/api/sources/{id}/auth/qr/create", post(auth::create_qr_login))
        .route("/api/sources/{id}/auth/qr/poll", post(auth::poll_qr_login))
        .route("/api/sources/{id}/auth/qr/cancel", post(auth::cancel_qr_login))
        .route("/api/sources/{id}/auth/sms/send", post(auth::send_sms_code))
        .route("/api/sources/{id}/auth/sms/login", post(auth::sms_login))
        .route("/api/sources/{id}/auth/password", post(auth::password_login))
        .route("/api/sources/{id}/auth/two-factor/send", post(auth::two_factor_send))
        .route("/api/sources/{id}/auth/local-accounts", get(auth::get_local_accounts))
        .route("/api/sources/{id}/auth/local-quick", post(auth::local_quick_login))
        .route("/api/sources/{id}/auth/cookie", post(auth::cookie_login))
        .route("/api/sources/{id}/auth/logout", post(auth::logout_auth))
        .route(
            "/api/network/proxy",
            get(network::get_proxy_config).put(network::update_proxy_config),
        )
        .route("/api/network/proxy/test", post(network::test_proxy_connectivity))
        .route("/api/recommend", get(media_recommend::aggregate_recommend))
        .route("/api/recommend/stream", get(media_recommend::recommend_stream))
        .route("/api/comments", post(media_comments::resolve_comments))
        .route(
            "/api/tracks/{source}/{id}/comments",
            get(media_comments::get_track_comments).post(post_comment::post_comment),
        )
        .route("/api/detail", post(media::resolve_detail))
        .route("/api/detail/page", post(media_detail_page::resolve_detail_page))
        .route("/api/search/hot", get(media_lyrics::hot_search_keywords))
        .route("/api/aggregate/search", post(media_search::aggregate_search))
        .route("/api/aggregate/search/stream", post(media_search::aggregate_search_stream))
        .route("/api/playback/resolve", post(media_playback::resolve_playback))
        .route("/api/playback/qualities", post(media_quality::resolve_track_qualities))
        .route("/api/lyrics/resolve", post(media_lyrics::resolve_lyrics))
        .route("/api/playback/prefetch", post(crate::runtime::segments::prefetch))
        .route("/api/proxy/stream/{ticket}/{*part}", get(crate::runtime::segments::serve).delete(crate::runtime::segments::close))
        .route("/api/proxy/audio", get(proxy::proxy_audio))
        .route("/api/proxy/image", get(proxy::proxy_image))
        .route("/api/sync", get(sync::pull_sync).put(sync::push_sync))
        .route("/api/update/check", get(update::check_update))
        .route("/api/update/download", post(update::download_update))
        .route("/api/update/status", get(update::get_update_status))
        .route("/api/update/hot-refresh", post(update::hot_refresh_runtime))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024));

    if let Some(session) = desktop_session {
        router
            .layer(axum::middleware::from_fn_with_state(
                (session, state.clone()),
                desktop_auth::guard,
            ))
            .with_state(state)
    } else {
        router
            .layer(axum::middleware::from_fn_with_state(
                state.clone(),
                desktop_auth::standalone_guard,
            ))
            .with_state(state)
    }
}

fn scoped_response(scope:&Scope,payload:Value)->Response {
    if scope.current(){ok(payload)} else {err_resp(StatusCode::CONFLICT,"账号已变化，请重新载入")}
}

pub(crate) fn ok(val: Value) -> Response {
    (StatusCode::OK, Json(val)).into_response()
}

pub(crate) fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

async fn health(State(st): State<Arc<BridgeState>>) -> Response {
    let source_count = st.plugin_manager.list_sources().len();
    ok(json!({
        "ok": true,
        "name": "Coda-Omni Bridge (Rust)",
        "engine": "rust-quickjs",
        "version": BRIDGE_VERSION,
        "pluginOnlyMode": true,
        "pluginHubV1": true,
        "alwaysProxyAudio": true,
        "catalogDetail": true,
        "recommendShelves": true,
        "recommendStream": true,
        "commentTotals": true,
        "hotSearch": true,
        "networkProxy": true,
        "nativeAuthV2": true,
        "playlistGrouping": true,
        "strictSourcePlayback": true,
        "pagedLibrary": true,
        "sortedFavorites": true,
        "strictSourceDetail": true,
        "platformProfiles": true,
        "imageResize": true,
        "trackComments": true,
        "cloudFavoriteWrite": true,
        "mediaBlobV1": true,
        "nativeAddonV1": true,
        "pluginForceUpdateV1": true,
        "builtinPlatformCount": 0,
        "pluginCount": st.plugin_manager.list_plugins().len(),
        "residentPluginCount": st.plugin_manager.resident_plugin_count(),
        "sourceCount": source_count,
        "lxSourceCount": st.lx_manager.list().len(),
    }))
}
