// Axum HTTP 网关路由主入口：定义全局桥接状态（含内置多平台适配器）与全部 REST/代理路由装配。

pub mod auth;
pub mod bootstrap;
mod builtin_auth;
mod builtin_media;
mod media;
mod plugins;
pub mod proxy;
mod sources;
mod sync;
pub mod update;

use crate::domain::auth_store::AuthSessionStore;
use crate::domain::models::BRIDGE_VERSION;
use crate::http::proxy::ProxyTicketStore;
use crate::http::update::UpdateManager;
use crate::providers::BuiltInProviderRegistry;
use crate::runtime::lx_manager::LxSourceManager;
use crate::runtime::plugin_manager::PluginManager;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::cors::{Any, CorsLayer};

pub struct BridgeState {
    pub data_dir: PathBuf,
    pub sync_path: PathBuf,
    pub auth_store: AuthSessionStore,
    pub providers: BuiltInProviderRegistry,
    pub builtin_enabled: bool,
    pub plugin_manager: PluginManager,
    pub lx_manager: LxSourceManager,
    pub proxy_tickets: ProxyTicketStore,
    pub update_manager: UpdateManager,
    pub http_client: reqwest::Client,
}

impl BridgeState {
    pub fn new(data_dir: PathBuf) -> Result<Arc<Self>, String> {
        let disable_env = std::env::var("CODA_DISABLE_BUILTIN_PROVIDERS")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        Self::new_with_builtins(data_dir, !disable_env)
    }

    pub fn new_without_builtins(data_dir: PathBuf) -> Result<Arc<Self>, String> {
        Self::new_with_builtins(data_dir, false)
    }

    pub fn new_with_builtins(data_dir: PathBuf, builtin_enabled: bool) -> Result<Arc<Self>, String> {
        fs::create_dir_all(&data_dir).map_err(|e| format!("创建数据目录失败: {e}"))?;
        let http_client = reqwest::Client::builder()
            .user_agent("Coda-Omni/0.1 (Noncommercial)")
            .build()
            .map_err(|e| format!("初始化 HTTP 客户端失败: {e}"))?;
        let auth_store = AuthSessionStore::new(&data_dir);
        let providers = BuiltInProviderRegistry::new(&data_dir);
        let plugin_manager = PluginManager::new(&data_dir, http_client.clone())?;
        let lx_manager = LxSourceManager::new(&data_dir, http_client.clone())?;
        Ok(Arc::new(Self {
            sync_path: data_dir.join("sync-snapshot.json"),
            data_dir,
            auth_store,
            providers,
            builtin_enabled,
            plugin_manager,
            lx_manager,
            proxy_tickets: ProxyTicketStore::default(),
            update_manager: UpdateManager::default(),
            http_client,
        }))
    }
}

pub fn create_router(state: Arc<BridgeState>) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    Router::new()
        .route("/api/health", get(health))
        .route("/api/bootstrap", get(bootstrap::get_bootstrap))
        .route("/api/bootstrap/config", post(bootstrap::set_bootstrap_config))
        .route("/api/bootstrap/connect", post(bootstrap::connect_bootstrap_platforms))
        .route("/api/platforms/{id}/toggle", patch(sources::toggle_platform))
        .route("/api/plugins", get(plugins::list_plugins))
        .route("/api/plugins/install-zip", post(plugins::install_plugin_zip))
        .route("/api/plugins/install-url", post(plugins::install_plugin_url))
        .route("/api/plugins/install-dir", post(plugins::install_plugin_dir))
        .route("/api/plugins/{id}/mode", patch(plugins::set_plugin_mode))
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
        .route("/api/auth/summary", get(auth::get_auth_summary))
        .route("/api/sources/{id}/auth/state", get(auth::get_source_auth_state))
        .route("/api/sources/{id}/auth/qr/create", post(auth::create_qr_login))
        .route("/api/sources/{id}/auth/qr/poll", post(auth::poll_qr_login))
        .route("/api/sources/{id}/auth/qr/cancel", post(auth::cancel_qr_login))
        .route("/api/sources/{id}/auth/sms/send", post(auth::send_sms_code))
        .route("/api/sources/{id}/auth/sms/login", post(auth::sms_login))
        .route("/api/sources/{id}/auth/cookie", post(auth::cookie_login))
        .route("/api/sources/{id}/auth/logout", post(auth::logout_auth))
        .route("/api/recommend", get(media::aggregate_recommend))
        .route("/api/comments", post(media::resolve_comments))
        .route("/api/detail", post(media::resolve_detail))
        .route("/api/search/hot", get(media::hot_search_keywords))
        .route("/api/aggregate/search", post(media::aggregate_search))
        .route("/api/playback/resolve", post(media::resolve_playback))
        .route("/api/lyrics/resolve", post(media::resolve_lyrics))
        .route("/api/proxy/audio", get(proxy::proxy_audio))
        .route("/api/proxy/image", get(proxy::proxy_image))
        .route("/api/sync", get(sync::pull_sync).put(sync::push_sync))
        .route("/api/update/check", get(update::check_update))
        .route("/api/update/download", post(update::download_update))
        .route("/api/update/status", get(update::get_update_status))
        .route("/api/update/hot-refresh", post(update::hot_refresh_runtime))
        .layer(DefaultBodyLimit::max(25 * 1024 * 1024))
        .layer(cors)
        .with_state(state)
}

pub(crate) fn ok(val: Value) -> Response {
    (StatusCode::OK, Json(val)).into_response()
}

pub(crate) fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

async fn health(State(st): State<Arc<BridgeState>>) -> Response {
    let builtin_count = if st.builtin_enabled {
        st.providers.list_active_sources().len()
    } else {
        0
    };
    ok(json!({
        "ok": true,
        "name": "Coda-Omni Bridge (Rust)",
        "engine": "rust-quickjs",
        "version": BRIDGE_VERSION,
        "alwaysProxyAudio": true,
        "catalogDetail": true,
        "amllTtmlLyrics": true,
        "neteaseEapiQr": true,
        "recommendShelves": true,
        "commentTotals": true,
        "hotSearch": true,
        "qqAuthV2": true,
        "builtinPlatformCount": builtin_count,
        "pluginCount": st.plugin_manager.list_plugins().len(),
        "sourceCount": st.plugin_manager.list_sources().len() + builtin_count,
        "lxSourceCount": st.lx_manager.list().len(),
    }))
}
