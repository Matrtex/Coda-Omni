// 去中心化社区插件自动发现与自定义源引导路由：默认零配置按 topic:coda-omni-plugin 自动发现并短时缓存，支持按需下载与免责确认。

use super::discovery::{
    derive_fallback_download_urls, discover_community_catalog, is_newer_semver,
    normalize_hub_or_deeplink_url, COMMUNITY_PLUGIN_TOPIC, DISCOVERY_CACHE_TTL_MS,
};
use super::{auth, err_resp, ok, BridgeState};
use crate::domain::models::{now_ms, PluginEnableMode};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct BootstrapConfigFile {
    repo_url: Option<String>,
    #[serde(default)]
    disclaimer_accepted: bool,
}

fn read_bootstrap_config(data_dir: &Path) -> BootstrapConfigFile {
    let cfg_path = data_dir.join("bootstrap.json");
    fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|text| serde_json::from_str::<BootstrapConfigFile>(&text).ok())
        .unwrap_or_default()
}

fn write_bootstrap_config(data_dir: &Path, cfg: &BootstrapConfigFile) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    fs::write(data_dir.join("bootstrap.json"), text)
        .map_err(|e| format!("保存插件中心配置失败: {e}"))
}

fn read_sidecar_repo_url() -> Option<String> {
    let exe_dir = std::env::current_exe().ok()?.parent()?.to_path_buf();
    let sidecar = exe_dir.join("coda-bootstrap.json");
    let text = fs::read_to_string(sidecar).ok()?;
    let cfg: BootstrapConfigFile = serde_json::from_str(&text).ok()?;
    cfg.repo_url
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
}

/// 按优先级解析自定义插件源地址（本地配置 > 环境变量 > 构建期注入 > 同目录配置）；返回 None 时自动启用社区标签发现。
pub fn resolve_bootstrap_repo_url(st: &BridgeState) -> Option<String> {
    let cfg = read_bootstrap_config(&st.data_dir);
    if let Some(saved) = cfg.repo_url.filter(|s| !s.trim().is_empty()) {
        return Some(saved.trim().to_string());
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

fn read_cached_feed(data_dir: &Path, expected_mode: &str, expected_url: Option<&str>) -> Option<Value> {
    let cache_path = data_dir.join("bootstrap-cache.json");
    let cached_text = fs::read_to_string(&cache_path).ok()?;
    let cached: Value = serde_json::from_str(&cached_text).ok()?;
    cached.get("plugins")?.as_array()?;
    let mode = cached.get("discoveryMode").and_then(|v| v.as_str()).unwrap_or("custom");
    if mode != expected_mode {
        return None;
    }
    if let Some(url) = expected_url {
        let cached_url = cached.get("url").and_then(|v| v.as_str()).unwrap_or("");
        if cached_url != url {
            return None;
        }
    }
    Some(cached)
}

fn is_cache_fresh(feed: &Value) -> bool {
    let fetched_at = feed.get("fetchedAt").and_then(|v| v.as_i64()).unwrap_or(0);
    let has_items = feed
        .get("plugins")
        .and_then(|v| v.as_array())
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    has_items && now_ms().saturating_sub(fetched_at) < DISCOVERY_CACHE_TTL_MS
}

fn save_cached_feed(data_dir: &Path, feed: &Value) {
    if let Ok(text) = serde_json::to_string_pretty(feed) {
        let _ = fs::write(data_dir.join("bootstrap-cache.json"), text);
    }
}

const LOCAL_REPO_BLOCKED_MSG: &str =
    "当前插件源指向本地或内网地址并被安全规则拦截，请在高级选项留空重置为默认社区源";

async fn fetch_custom_feed_with_fallback(st: &BridgeState, raw_url: &str) -> Result<Value, String> {
    if !st.plugin_manager.is_allowed_catalog_url(raw_url) {
        return Err(LOCAL_REPO_BLOCKED_MSG.to_string());
    }
    match st.plugin_manager.fetch_repo_feed(raw_url).await {
        Ok(feed) => Ok(feed),
        Err(primary_err) => {
            for mirror in derive_fallback_download_urls(raw_url) {
                if let Ok(mut feed) = st
                    .plugin_manager
                    .fetch_repo_feed_with_timeout(&mirror, std::time::Duration::from_secs(10))
                    .await
                {
                    if let Some(obj) = feed.as_object_mut() {
                        obj.insert("url".to_string(), Value::String(raw_url.to_string()));
                        obj.insert("mirrorUrl".to_string(), Value::String(mirror));
                    }
                    return Ok(feed);
                }
            }
            Err(primary_err)
        }
    }
}

async fn resolve_effective_feed(
    st: &BridgeState,
    custom_url: Option<&str>,
    force_refresh: bool,
) -> Result<(Value, bool), String> {
    // 仅网络刷新失败后的回退标记为过期。正常命中缓存与成功刷新均可用于判断更新。
    if let Some(url) = custom_url {
        if !force_refresh {
            if let Some(cached) = read_cached_feed(&st.data_dir, "custom", Some(url)) {
                if is_cache_fresh(&cached) {
                    return Ok((cached, false));
                }
            }
        }
        match fetch_custom_feed_with_fallback(st, url).await {
            Ok(mut feed) => {
                if let Some(obj) = feed.as_object_mut() {
                    obj.insert("discoveryMode".to_string(), Value::String("custom".to_string()));
                }
                save_cached_feed(&st.data_dir, &feed);
                Ok((feed, false))
            }
            Err(err) => {
                if let Some(stale) = read_cached_feed(&st.data_dir, "custom", Some(url)) {
                    return Ok((stale, true));
                }
                Err(err)
            }
        }
    } else {
        if !force_refresh {
            if let Some(cached) = read_cached_feed(&st.data_dir, "community", None) {
                if is_cache_fresh(&cached) {
                    return Ok((cached, false));
                }
            }
        }
        match discover_community_catalog(st).await {
            Ok(feed) => {
                let has_items = feed
                    .get("plugins")
                    .and_then(|v| v.as_array())
                    .map(|a| !a.is_empty())
                    .unwrap_or(false);
                if has_items {
                    save_cached_feed(&st.data_dir, &feed);
                    return Ok((feed, false));
                }
                if let Some(stale) = read_cached_feed(&st.data_dir, "community", None) {
                    return Ok((stale, true));
                }
                Ok((feed, false))
            }
            Err(err) => {
                if let Some(stale) = read_cached_feed(&st.data_dir, "community", None) {
                    return Ok((stale, true));
                }
                Err(err)
            }
        }
    }
}

fn sync_installed_orders_from_feed(st: &BridgeState, feed: &Value) {
    let Some(arr) = feed.get("plugins").and_then(|v| v.as_array()) else { return };
    let mut order_map: HashMap<String, i32> = HashMap::new();
    for item in arr {
        let Some(id) = item.get("id").and_then(|v| v.as_str()) else { continue };
        if let Some(ord) = item.get("order").and_then(|v| v.as_i64()) {
            order_map.insert(id.to_string(), ord as i32);
        }
    }
    if order_map.is_empty() { return; }
    for (dir, next_order) in st.plugin_manager.sync_orders_from_catalog(&order_map) {
        let mpath = dir.join("plugin.json");
        if let Ok(raw) = fs::read_to_string(&mpath) {
            if let Ok(mut manifest_val) = serde_json::from_str::<Value>(&raw) {
                if let Some(obj) = manifest_val.as_object_mut() {
                    obj.insert("order".to_string(), Value::from(next_order));
                    if let Ok(text) = serde_json::to_string_pretty(&manifest_val) {
                        let _ = fs::write(&mpath, text);
                    }
                }
            }
        }
    }
}

pub(crate) async fn load_enriched_catalog(
    st: &BridgeState,
    force_refresh: bool,
) -> Result<(Vec<Value>, bool), String> {
    let custom_url = resolve_bootstrap_repo_url(st);
    let (feed, stale) = resolve_effective_feed(st, custom_url.as_deref(), force_refresh).await?;
    Ok((enrich_available_platforms(st, &feed, stale), stale))
}

pub(crate) use super::catalog_variants::select_catalog_package;

fn public_platforms(mut platforms: Vec<Value>) -> Vec<Value> {
    for item in &mut platforms {
        if let Some(obj) = item.as_object_mut() {
            obj.remove("nativePublisher");
        }
    }
    platforms
}

fn enrich_available_platforms(st: &BridgeState, feed: &Value, stale: bool) -> Vec<Value> {
    if !stale {
        sync_installed_orders_from_feed(st, feed);
    }
    let installed_map: HashMap<String, (String, bool)> = st
        .plugin_manager
        .list_plugins()
        .into_iter()
        .map(|p| {
            let ver = p
                .manifest
                .get("version")
                .and_then(|v| v.as_str())
                .unwrap_or("1.0.0")
                .to_string();
            let enabled = p.mode != PluginEnableMode::Disabled;
            (p.id, (ver, enabled))
        })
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

    let feed_url = feed.get("url").and_then(Value::as_str);
    let configured = resolve_bootstrap_repo_url(st);
    let trusted_feed = feed_url.filter(|url| !stale && feed["discoveryMode"] == "custom"
        && feed["directCatalog"] == true && feed.get("mirrorUrl").is_none()
        && configured.as_deref() == Some(*url));
    let targets = crate::runtime::native_addon::current_target_candidates();
    let mut sorted: Vec<Value> = raw_list
        .into_iter()
        .filter_map(|mut item| {
            let base_url = item
                .get("catalogUrl")
                .and_then(Value::as_str)
                .or(feed_url);
            let (dl_url, variant_sha, variant_size, matched_variant) =
                select_catalog_package(&item, targets, base_url)?;
            let obj = item.as_object_mut()?;
            let id = obj.get("id").and_then(|v| v.as_str())?.to_string();
            let installed_info = installed_map.get(&id);
            let installed = installed_info.is_some() || active_source_ids.contains(&id);
            let installed_ver = installed_info.map(|(v, _)| v.clone());
            let enabled = installed_info.map(|(_, en)| *en).unwrap_or(installed);
            obj.remove("nativePublisher");
            if let Some(key) = trusted_feed.and_then(|u| st.plugin_manager.native_publisher(u, &dl_url)) {
                obj.insert("nativePublisher".into(), Value::String(key));
            }
            obj.insert("url".to_string(), Value::String(dl_url));
            if matched_variant {
                if let Some(sha) = variant_sha {
                    obj.insert("sha256".to_string(), Value::String(sha));
                }
                if let Some(sz) = variant_size {
                    obj.insert("sizeBytes".to_string(), Value::from(sz));
                }
            }
            obj.insert("installed".to_string(), Value::Bool(installed));
            obj.insert("enabled".to_string(), Value::Bool(enabled));
            super::plugin_updater::annotate_catalog_item(obj, installed_ver.as_deref(), stale);
            if let Some(iv) = installed_ver {
                obj.insert("installedVersion".to_string(), Value::String(iv));
            }
            Some(item)
        })
        .collect();
    sorted.sort_by(|a, b| {
        let oa = a.get("order").and_then(|v| v.as_i64()).unwrap_or(100);
        let ob = b.get("order").and_then(|v| v.as_i64()).unwrap_or(100);
        oa.cmp(&ob).then_with(|| {
            let ia = a.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let ib = b.get("id").and_then(|v| v.as_str()).unwrap_or("");
            ia.cmp(ib)
        })
    });
    sorted
}

#[derive(Deserialize, Default)]
pub(crate) struct BootstrapQuery {
    #[serde(default)]
    refresh: Option<String>,
}

pub(crate) async fn get_bootstrap(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<BootstrapQuery>,
) -> Response {
    let force_refresh = matches!(
        q.refresh.as_deref().map(|s| s.trim().to_ascii_lowercase()).as_deref(),
        Some("1") | Some("true") | Some("yes") | Some("on")
    );
    let cfg = read_bootstrap_config(&st.data_dir);
    let sources = st.plugin_manager.list_sources();
    let custom_url = resolve_bootstrap_repo_url(&st);

    match resolve_effective_feed(&st, custom_url.as_deref(), force_refresh).await {
        Ok((feed, stale)) => {
            let catalog_name = feed
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("社区扩展目录");
            let platforms = enrich_available_platforms(&st, &feed, stale);
            st.plugin_updater
                .trigger_from_catalog(st.clone(), &platforms, stale);
            ok(json!({
                "configured": true,
                "stale": stale,
                "discoveryMode": if custom_url.is_some() { "custom" } else { "community" },
                "discoveryTopic": COMMUNITY_PLUGIN_TOPIC,
                "repoUrl": custom_url,
                "catalogName": catalog_name,
                "disclaimerAccepted": cfg.disclaimer_accepted,
                "connectedCount": sources.len(),
                "availablePlatforms": public_platforms(platforms),
                "pluginUpdateStatus": st.plugin_updater.snapshot(),
            }))
        }
        Err(err) => {
            let error_code = if custom_url
                .as_deref()
                .is_some_and(|u| !st.plugin_manager.is_allowed_catalog_url(u))
                || err.contains("SSRF")
                || err.contains("内网")
            {
                "local_repo_blocked"
            } else if custom_url.is_some() {
                "custom_repo_failed"
            } else {
                "discovery_failed"
            };
            ok(json!({
                "configured": custom_url.is_some(),
                "stale": false,
                "discoveryMode": if custom_url.is_some() { "custom" } else { "community" },
                "discoveryTopic": COMMUNITY_PLUGIN_TOPIC,
                "repoUrl": custom_url,
                "catalogName": "社区扩展目录",
                "disclaimerAccepted": cfg.disclaimer_accepted,
                "connectedCount": sources.len(),
                "availablePlatforms": [],
                "error": err,
                "errorCode": error_code,
            }))
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct BootstrapConfigBody {
    #[serde(rename = "repoUrl", default)]
    repo_url: String,
    #[serde(default)]
    reset: bool,
}

pub(crate) async fn set_bootstrap_config(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<BootstrapConfigBody>,
) -> Response {
    let mut cfg = read_bootstrap_config(&st.data_dir);
    if body.reset || body.repo_url.trim().is_empty() {
        cfg.repo_url = None;
        if let Err(e) = write_bootstrap_config(&st.data_dir, &cfg) {
            return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e);
        }
        for existing in st.plugin_manager.list_repo_urls() {
            let _ = st.plugin_manager.remove_repo_url(&existing);
        }
        return match resolve_effective_feed(&st, None, true).await {
            Ok((feed, stale)) => ok(json!({
                "configured": true,
                "stale": stale,
                "discoveryMode": "community",
                "discoveryTopic": COMMUNITY_PLUGIN_TOPIC,
                "repoUrl": null,
                "catalogName": feed.get("name").and_then(|v| v.as_str()).unwrap_or("社区扩展目录"),
                "disclaimerAccepted": cfg.disclaimer_accepted,
                "connectedCount": st.plugin_manager.list_sources().len(),
                "availablePlatforms": public_platforms(enrich_available_platforms(&st, &feed, stale)),
            })),
            Err(err) => ok(json!({
                "configured": false,
                "stale": false,
                "discoveryMode": "community",
                "discoveryTopic": COMMUNITY_PLUGIN_TOPIC,
                "repoUrl": null,
                "catalogName": "社区扩展目录",
                "disclaimerAccepted": cfg.disclaimer_accepted,
                "connectedCount": st.plugin_manager.list_sources().len(),
                "availablePlatforms": [],
                "error": err,
            })),
        };
    }

    let url = match normalize_hub_or_deeplink_url(&body.repo_url) {
        Ok(u) => u,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e),
    };

    let mut feed = match fetch_custom_feed_with_fallback(&st, &url).await {
        Ok(f) => f,
        Err(e) => return err_resp(StatusCode::BAD_GATEWAY, e),
    };
    if let Some(obj) = feed.as_object_mut() {
        obj.insert("discoveryMode".to_string(), Value::String("custom".to_string()));
    }
    cfg.repo_url = Some(url.clone());
    if let Err(e) = write_bootstrap_config(&st.data_dir, &cfg) {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    let _ = st.plugin_manager.add_repo_url(&url);
    save_cached_feed(&st.data_dir, &feed);

    let catalog_name = feed
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("自定义扩展目录");
    let platforms = enrich_available_platforms(&st, &feed, false);
    ok(json!({
        "configured": true,
        "stale": false,
        "discoveryMode": "custom",
        "discoveryTopic": COMMUNITY_PLUGIN_TOPIC,
        "repoUrl": url,
        "catalogName": catalog_name,
        "disclaimerAccepted": cfg.disclaimer_accepted,
        "connectedCount": st.plugin_manager.list_sources().len(),
        "availablePlatforms": public_platforms(platforms),
    }))
}

#[derive(Deserialize)]
pub(crate) struct DisclaimerBody {
    #[serde(default = "default_true")]
    accepted: bool,
}

fn default_true() -> bool {
    true
}

pub(crate) async fn accept_disclaimer(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<DisclaimerBody>,
) -> Response {
    let mut cfg = read_bootstrap_config(&st.data_dir);
    cfg.disclaimer_accepted = body.accepted;
    if let Err(e) = write_bootstrap_config(&st.data_dir, &cfg) {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e);
    }
    ok(json!({ "ok": true, "disclaimerAccepted": cfg.disclaimer_accepted }))
}

#[derive(Deserialize)]
pub(crate) struct BootstrapConnectBody {
    ids: Vec<String>,
    #[serde(rename = "repoUrl")]
    repo_url: Option<String>,
    #[serde(default)]
    force: bool,
    #[serde(rename = "acceptDisclaimer", default)]
    accept_disclaimer: bool,
}

pub(crate) async fn connect_bootstrap_platforms(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<BootstrapConnectBody>,
) -> Response {
    if body.accept_disclaimer {
        let mut cfg = read_bootstrap_config(&st.data_dir);
        if !cfg.disclaimer_accepted {
            cfg.disclaimer_accepted = true;
            let _ = write_bootstrap_config(&st.data_dir, &cfg);
        }
    }

    let configured_url = resolve_bootstrap_repo_url(&st);
    let requested_url = body
        .repo_url
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| normalize_hub_or_deeplink_url(&s).ok());
    let custom_url = requested_url.or(configured_url);

    let (feed, stale) = match resolve_effective_feed(&st, custom_url.as_deref(), true).await {
        Ok(res) => res,
        Err(e) => return err_resp(StatusCode::BAD_GATEWAY, e),
    };
    let catalog = enrich_available_platforms(&st, &feed, stale);
    let mut wanted: HashSet<String> = body.ids.into_iter().collect();
    let all = wanted.is_empty();

    let mut installed: Vec<String> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();

    for item in catalog {
        let id = item.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
        if !all && !wanted.remove(&id) {
            continue;
        }
        let already = item.get("installed").and_then(|v| v.as_bool()).unwrap_or(false);
        let update_avail = item.get("updateAvailable").and_then(|v| v.as_bool()).unwrap_or(false);
        if already && !update_avail && !body.force {
            installed.push(id);
            continue;
        }
        let version = item.get("version").and_then(Value::as_str);
        if let (Some(local), Some(remote)) = (item.get("installedVersion").and_then(Value::as_str), version) {
            if is_newer_semver(local, remote) {
                failed.push(json!({ "id": id, "error": "目录版本低于已安装版本，已保留本机插件" }));
                continue;
            }
        }
        let dl_url = item.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let sha = item.get("sha256").and_then(|v| v.as_str());
        let publisher = item.get("nativePublisher").and_then(Value::as_str);
        match st.plugin_manager.install_from_catalog(dl_url, sha, Some((&id, version)), publisher).await {
            Ok(rec) => {
                super::plugins::invalidate_plugin(&st, &rec);
                if rec.active {
                    auth::restore_package(&st, &rec.id).await;
                    installed.push(rec.id);
                }
                else { failed.push(json!({ "id": id, "error": rec.last_error.unwrap_or_else(|| "插件激活失败".into()) })); }
            }
            Err(e) => failed.push(json!({ "id": id, "error": e })),
        }
    }
    for id in wanted {
        failed.push(json!({ "id": id, "error": "当前目录中找不到此插件" }));
    }

    ok(json!({
        "ok": failed.is_empty(),
        "stale": stale,
        "installed": installed,
        "failed": failed,
        "connectedCount": st.plugin_manager.list_sources().len(),
    }))
}
