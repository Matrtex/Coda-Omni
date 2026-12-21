// 云端热更平台目录引导路由：支持发布期注入或用户配置默认平台源，实现 C 端零配置勾选接入与静默热更新。

use super::{auth, err_resp, ok, BridgeState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use url::Url;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct BootstrapConfigFile {
    repo_url: Option<String>,
}

fn read_saved_repo_url(data_dir: &Path) -> Option<String> {
    let cfg_path = data_dir.join("bootstrap.json");
    if let Ok(text) = fs::read_to_string(&cfg_path) {
        if let Ok(cfg) = serde_json::from_str::<BootstrapConfigFile>(&text) {
            if let Some(url) = cfg.repo_url.filter(|s| !s.trim().is_empty()) {
                return Some(url.trim().to_string());
            }
        }
    }
    None
}

fn read_sidecar_repo_url() -> Option<String> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let sidecar = exe_dir.join("coda-bootstrap.json");
    let text = fs::read_to_string(sidecar).ok()?;
    let cfg: BootstrapConfigFile = serde_json::from_str(&text).ok()?;
    cfg.repo_url.filter(|s| !s.trim().is_empty()).map(|s| s.trim().to_string())
}

/// 按优先级解析默认平台目录源（本地配置 > 环境变量 > 发布构建期注入 > 同目录配置 > 已保存源）。
pub fn resolve_bootstrap_repo_url(st: &BridgeState) -> Option<String> {
    if let Some(saved) = read_saved_repo_url(&st.data_dir) {
        return Some(saved);
    }
    if let Ok(env_url) = std::env::var("CODA_BOOTSTRAP_REPO_URL") {
        let trimmed = env_url.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(compiled) = option_env!("CODA_BOOTSTRAP_REPO_URL") {
        let trimmed = compiled.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(sidecar) = read_sidecar_repo_url() {
        return Some(sidecar);
    }
    st.plugin_manager.list_repo_urls().into_iter().next()
}

fn save_bootstrap_repo_url(data_dir: &Path, repo_url: &str) -> Result<(), String> {
    let cfg = BootstrapConfigFile {
        repo_url: Some(repo_url.trim().to_string()),
    };
    let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
    fs::write(data_dir.join("bootstrap.json"), text).map_err(|e| format!("保存平台源配置失败: {e}"))
}

async fn fetch_or_cached_feed(st: &BridgeState, repo_url: &str) -> Result<Value, String> {
    let cache_path = st.data_dir.join("bootstrap-cache.json");
    match st.plugin_manager.fetch_repo_feed(repo_url).await {
        Ok(feed) => {
            if let Ok(text) = serde_json::to_string_pretty(&feed) {
                let _ = fs::write(&cache_path, text);
            }
            Ok(feed)
        }
        Err(err) => {
            if let Ok(cached_text) = fs::read_to_string(&cache_path) {
                if let Ok(cached) = serde_json::from_str::<Value>(&cached_text) {
                    return Ok(cached);
                }
            }
            Err(err)
        }
    }
}

fn enrich_available_platforms(st: &BridgeState, feed: &Value) -> Vec<Value> {
    let installed_ids: HashSet<String> = st
        .plugin_manager
        .list_plugins()
        .into_iter()
        .map(|p| p.id)
        .collect();
    let active_source_ids: HashSet<String> = st
        .plugin_manager
        .list_sources()
        .into_iter()
        .map(|s| s.id)
        .collect();

    let raw_list = feed
        .get("plugins")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    raw_list
        .into_iter()
        .filter_map(|mut item| {
            let obj = item.as_object_mut()?;
            let id = obj.get("id").and_then(|v| v.as_str())?.to_string();
            let dl_url = obj
                .get("url")
                .or_else(|| obj.get("downloadUrl"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if dl_url.is_empty() {
                return None;
            }
            let installed = installed_ids.contains(&id) || active_source_ids.contains(&id);
            obj.insert("url".to_string(), Value::String(dl_url));
            obj.insert("installed".to_string(), Value::Bool(installed));
            Some(item)
        })
        .collect()
}

pub(crate) async fn get_bootstrap(State(st): State<Arc<BridgeState>>) -> Response {
    let sources = st.plugin_manager.list_sources();
    let repo_url = resolve_bootstrap_repo_url(&st);
    let Some(url) = repo_url else {
        return ok(json!({
            "configured": false,
            "repoUrl": null,
            "catalogName": null,
            "connectedCount": sources.len(),
            "availablePlatforms": [],
        }));
    };

    match fetch_or_cached_feed(&st, &url).await {
        Ok(feed) => {
            let catalog_name = feed
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("默认音乐平台目录");
            let platforms = enrich_available_platforms(&st, &feed);
            ok(json!({
                "configured": true,
                "repoUrl": url,
                "catalogName": catalog_name,
                "connectedCount": sources.len(),
                "availablePlatforms": platforms,
            }))
        }
        Err(err) => ok(json!({
            "configured": true,
            "repoUrl": url,
            "catalogName": "平台目录",
            "connectedCount": sources.len(),
            "availablePlatforms": [],
            "error": err,
        })),
    }
}

#[derive(Deserialize)]
pub(crate) struct BootstrapConfigBody {
    #[serde(rename = "repoUrl")]
    repo_url: String,
}

pub(crate) async fn set_bootstrap_config(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<BootstrapConfigBody>,
) -> Response {
    let url = body.repo_url.trim().to_string();
    let Ok(parsed) = Url::parse(&url) else {
        return err_resp(StatusCode::BAD_REQUEST, "请输入有效的 http/https 平台源地址");
    };
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return err_resp(StatusCode::BAD_REQUEST, "仅支持 http/https 平台源地址");
    }

    let feed = match st.plugin_manager.fetch_repo_feed(&url).await {
        Ok(f) => f,
        Err(e) => return err_resp(StatusCode::BAD_GATEWAY, e),
    };
    if let Err(e) = save_bootstrap_repo_url(&st.data_dir, &url) {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let _ = st.plugin_manager.add_repo_url(&url);
    if let Ok(text) = serde_json::to_string_pretty(&feed) {
        let _ = fs::write(st.data_dir.join("bootstrap-cache.json"), text);
    }

    let catalog_name = feed.get("name").and_then(|v| v.as_str()).unwrap_or("音乐平台目录");
    let platforms = enrich_available_platforms(&st, &feed);
    ok(json!({
        "configured": true,
        "repoUrl": url,
        "catalogName": catalog_name,
        "connectedCount": st.plugin_manager.list_sources().len(),
        "availablePlatforms": platforms,
    }))
}

#[derive(Deserialize)]
pub(crate) struct BootstrapConnectBody {
    ids: Vec<String>,
    #[serde(rename = "repoUrl")]
    repo_url: Option<String>,
}

pub(crate) async fn connect_bootstrap_platforms(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<BootstrapConnectBody>,
) -> Response {
    let repo_url = body
        .repo_url
        .filter(|s| !s.trim().is_empty())
        .or_else(|| resolve_bootstrap_repo_url(&st));
    let Some(url) = repo_url else {
        return err_resp(StatusCode::BAD_REQUEST, "尚未配置默认平台源地址");
    };

    let feed = match fetch_or_cached_feed(&st, &url).await {
        Ok(f) => f,
        Err(e) => return err_resp(StatusCode::BAD_GATEWAY, e),
    };
    let catalog = enrich_available_platforms(&st, &feed);
    let wanted: HashSet<String> = body.ids.into_iter().collect();

    let mut installed: Vec<String> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();

    for item in catalog {
        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if !wanted.is_empty() && !wanted.contains(&id) {
            continue;
        }
        let already = item.get("installed").and_then(|v| v.as_bool()).unwrap_or(false);
        if already {
            installed.push(id);
            continue;
        }
        let dl_url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let sha = item.get("sha256").and_then(|v| v.as_str());
        match st.plugin_manager.install_from_url(dl_url, sha).await {
            Ok(rec) => installed.push(rec.id),
            Err(e) => failed.push(json!({ "id": id, "error": e })),
        }
    }

    auth::restore_saved_sessions(&st).await;
    ok(json!({
        "ok": true,
        "installed": installed,
        "failed": failed,
        "connectedCount": st.plugin_manager.list_sources().len(),
    }))
}
