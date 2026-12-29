// 插件管理、插件图标静态分发、订阅仓库、洛雪兼容音源脚本与沙盒日志 HTTP 路由。

use super::{auth, err_resp, ok, BridgeState};
use crate::domain::models::InstalledPluginRecord;
use crate::domain::models::PluginEnableMode;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

// 优先使用实际注册来源，兼容停用态仅保留清单的插件，切勿把包名当成唯一来源。
fn plugin_sources(plugin: &InstalledPluginRecord) -> std::collections::HashSet<String> {
    let mut ids: std::collections::HashSet<_> = plugin.registered_sources.iter().map(|s| s.id.clone()).collect();
    if let Some(items) = plugin.manifest["sources"].as_array() {
        ids.extend(items.iter().filter_map(|s|s.get("id")?.as_str().map(str::to_owned)));
    }
    if ids.is_empty() { ids.insert(plugin.id.clone()); }
    ids
}

pub(super) fn invalidate_plugin(st:&BridgeState, plugin:&InstalledPluginRecord) {
    for source in plugin_sources(plugin) {
        st.auth_store.invalidate(&source);
    }
    st.media_cache.remove_prefix("hot:aggregate");
}

pub(crate) async fn list_plugins(State(st): State<Arc<BridgeState>>) -> Response {
    ok(json!({ "plugins": st.plugin_manager.list_plugins() }))
}

pub(crate) async fn get_plugin_icon(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    match st.plugin_manager.read_plugin_icon(&id) {
        Some((bytes, mime)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, mime),
                (header::CACHE_CONTROL, "public, max-age=3600"),
            ],
            bytes,
        )
            .into_response(),
        None => err_resp(StatusCode::NOT_FOUND, "插件未提供本地图标资源"),
    }
}

#[derive(Deserialize)]
pub(crate) struct InstallZipQuery {
    sha256: Option<String>,
}

pub(crate) async fn install_plugin_zip(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<InstallZipQuery>,
    body: Bytes,
) -> Response {
    match st.plugin_manager.install_from_zip(&body, q.sha256.as_deref()).await {
        Ok(plugin) => {
            invalidate_plugin(&st, &plugin);
            auth::restore_package(&st, &plugin.id).await;
            ok(json!({ "plugin": plugin }))
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct InstallUrlBody {
    url: String,
    sha256: Option<String>,
}

pub(crate) async fn install_plugin_url(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<InstallUrlBody>,
) -> Response {
    match st
        .plugin_manager
        .install_from_url(&body.url, body.sha256.as_deref())
        .await
    {
        Ok(plugin) => {
            invalidate_plugin(&st, &plugin);
            auth::restore_package(&st, &plugin.id).await;
            ok(json!({ "plugin": plugin }))
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct InstallDirBody {
    directory: String,
}

pub(crate) async fn install_plugin_dir(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<InstallDirBody>,
) -> Response {
    let allow_dev_dir = std::env::var("CODA_ALLOW_DEV_INSTALL_DIR")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"));
    if !allow_dev_dir {
        return err_resp(
            StatusCode::FORBIDDEN,
            "未开启本地目录安装（需显式设置 CODA_ALLOW_DEV_INSTALL_DIR=1）",
        );
    }
    match st
        .plugin_manager
        .install_from_directory(std::path::Path::new(&body.directory), true)
        .await
    {
        Ok(plugin) => {
            invalidate_plugin(&st, &plugin);
            auth::restore_package(&st, &plugin.id).await;
            ok(json!({ "plugin": plugin }))
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct ModeBody {
    mode: PluginEnableMode,
}

pub(crate) async fn set_plugin_mode(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<ModeBody>,
) -> Response {
    match st.plugin_manager.set_plugin_mode(&id, body.mode).await {
        Ok(plugin) => {
            invalidate_plugin(&st, &plugin);
            if body.mode != PluginEnableMode::Disabled {
                auth::restore_package(&st, &plugin.id).await;
            }
            ok(json!({ "plugin": plugin }))
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct NativeAddonApprovalBody {
    approved: bool,
}

pub(crate) async fn set_plugin_native_addon(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<NativeAddonApprovalBody>,
) -> Response {
    match st
        .plugin_manager
        .set_native_addon_approved_async(&id, body.approved)
        .await
    {
        Ok(plugin) => {
            invalidate_plugin(&st, &plugin);
            ok(json!({ "plugin": plugin }))
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

pub(crate) async fn uninstall_plugin(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    let plugin_id = st
        .plugin_manager
        .find_plugin_id_by_source(&id)
        .unwrap_or_else(|| id.clone());
    let plugins = st.plugin_manager.list_plugins();
    let Some(plugin) = plugins.iter().find(|p| p.id == plugin_id) else {
        return err_resp(StatusCode::NOT_FOUND, "插件未安装");
    };
    let mut ids = plugin_sources(plugin);
    ids.insert(plugin_id.clone());
    // 其他包实际持有的来源不可一并撤销，例如来源名恰好与所删包同名。
    for other in plugins.iter().filter(|p|p.id!=plugin_id) {
        for s in &other.registered_sources { ids.remove(&s.id); }
    }
    if let Err(e) = st.plugin_manager.uninstall_plugin(&plugin_id).await {
        return err_resp(StatusCode::CONFLICT, e);
    }
    st.media_cache.remove_prefix("hot:aggregate");
    st.auth_store.remove_many(ids);
    ok(json!({ "ok": true }))
}

pub(crate) async fn list_repos(State(st): State<Arc<BridgeState>>) -> Response {
    ok(json!({ "repos": st.plugin_manager.list_repo_urls() }))
}

#[derive(Deserialize)]
pub(crate) struct UrlBody {
    url: String,
}

pub(crate) async fn add_repo(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<UrlBody>,
) -> Response {
    match st.plugin_manager.add_repo_url(&body.url) {
        Ok(repos) => ok(json!({ "repos": repos })),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

pub(crate) async fn remove_repo(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<UrlBody>,
) -> Response {
    match st.plugin_manager.remove_repo_url(&body.url) {
        Ok(repos) => ok(json!({ "repos": repos })),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct FetchRepoQuery {
    url: Option<String>,
}

pub(crate) async fn fetch_repo(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<FetchRepoQuery>,
) -> Response {
    let Some(target) = q.url.filter(|s| !s.is_empty()) else {
        return err_resp(StatusCode::BAD_REQUEST, "缺少 url 参数");
    };
    match st.plugin_manager.fetch_repo_feed(&target).await {
        Ok(feed) => ok(json!({ "feed": feed })),
        Err(e) => err_resp(StatusCode::BAD_GATEWAY, e),
    }
}

pub(crate) async fn list_lx(State(st): State<Arc<BridgeState>>) -> Response {
    ok(json!({ "sources": st.lx_manager.list(), "registryError": st.lx_manager.registry_error }))
}

#[derive(Deserialize)]
pub(crate) struct InstallLxBody {
    code: Option<String>,
    url: Option<String>,
    filename: Option<String>,
}

pub(crate) async fn install_lx(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<InstallLxBody>,
) -> Response {
    let (code, filename) = match (body.code, body.url) {
        (Some(code), None) => (code, body.filename),
        (None, Some(url)) => match crate::runtime::lx_manager::download(&url).await {
            Ok(code) => (code, None),
            Err(e) => return err_resp(StatusCode::BAD_REQUEST, e),
        },
        _ => return err_resp(StatusCode::BAD_REQUEST, "请提供 LX 脚本或 HTTPS 地址"),
    };
    match st.lx_manager.install_script(&code, filename.as_deref())
        .await
    {
        Ok(source) => ok(json!({ "source": source })),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct ToggleLxBody {
    enabled: bool,
}

pub(crate) async fn toggle_lx(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<ToggleLxBody>,
) -> Response {
    match st.lx_manager.set_enabled(&id, body.enabled).await {
        Ok(source) => ok(json!({ "source": source })),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

pub(crate) async fn remove_lx(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    match st.lx_manager.remove(&id).await {
        Ok(()) => ok(json!({ "ok": true })),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct LogsQuery {
    #[serde(rename = "pluginId")]
    plugin_id: Option<String>,
}

pub(crate) async fn get_logs(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<LogsQuery>,
) -> Response {
    ok(json!({ "logs": st.plugin_manager.get_logs(q.plugin_id.as_deref()) }))
}
