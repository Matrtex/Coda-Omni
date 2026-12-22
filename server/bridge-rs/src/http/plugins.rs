// 插件管理、插件图标静态分发、订阅仓库、洛雪兼容音源脚本与沙盒日志 HTTP 路由。

use super::{auth, err_resp, ok, BridgeState};
use crate::domain::models::PluginEnableMode;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;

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
            st.media_cache.clear();
            auth::restore_saved_sessions(&st).await;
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
            st.media_cache.clear();
            auth::restore_saved_sessions(&st).await;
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
    match st
        .plugin_manager
        .install_from_directory(std::path::Path::new(&body.directory), true)
        .await
    {
        Ok(plugin) => {
            st.media_cache.clear();
            auth::restore_saved_sessions(&st).await;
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
            st.media_cache.clear();
            if body.mode != PluginEnableMode::Disabled {
                auth::restore_saved_sessions(&st).await;
            }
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
    st.plugin_manager.uninstall_plugin(&plugin_id);
    st.media_cache.clear();
    st.auth_store.remove(&id);
    if plugin_id != id {
        st.auth_store.remove(&plugin_id);
    }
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
    ok(json!({ "repos": st.plugin_manager.remove_repo_url(&body.url) }))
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
    ok(json!({ "sources": st.lx_manager.list() }))
}

#[derive(Deserialize)]
pub(crate) struct InstallLxBody {
    code: String,
    filename: Option<String>,
}

pub(crate) async fn install_lx(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<InstallLxBody>,
) -> Response {
    match st
        .lx_manager
        .install_script(&body.code, body.filename.as_deref())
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
    let source = st.lx_manager.set_enabled(&id, body.enabled).await;
    ok(json!({ "source": source }))
}

pub(crate) async fn remove_lx(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    st.lx_manager.remove(&id);
    ok(json!({ "ok": true }))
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
