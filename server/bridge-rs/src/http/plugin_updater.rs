// 通用插件强制更新编排器：支持启动与定时目录巡检、按插件并发去重、fail-closed 校验与 SSE/HTTP 统一状态广播。

#[path = "plugin_updater_state.rs"]
mod state;

pub(crate) use state::annotate_catalog_item;
pub use state::{PluginForceUpdateItem, PluginForceUpdateStatus};

use super::discovery::is_valid_sha256_hex;
use super::{auth, bootstrap, ok, plugins, BridgeState};
use crate::domain::models::{now_ms, PluginEnableMode};
use axum::body::Body;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use futures_util::stream;
use serde::Deserialize;
use serde_json::Value;
use state::{extract_candidates, UpdateCandidate, UpdaterInner};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{watch, Notify};

const DEFAULT_STARTUP_DELAY_MS: u64 = 2_500;
const DEFAULT_POLL_INTERVAL_SECS: u64 = 30 * 60;
const FAILED_RETRY_INTERVAL_SECS: u64 = 5 * 60;

pub struct PluginUpdateManager {
    inner: Mutex<UpdaterInner>,
    in_flight: Mutex<HashSet<String>>,
    in_flight_notify: Notify,
    status_tx: watch::Sender<PluginForceUpdateStatus>,
    _status_rx: watch::Receiver<PluginForceUpdateStatus>,
}

impl Default for PluginUpdateManager {
    fn default() -> Self {
        let initial = PluginForceUpdateStatus::default();
        let (status_tx, status_rx) = watch::channel(initial);
        Self {
            inner: Mutex::new(UpdaterInner::default()),
            in_flight: Mutex::new(HashSet::new()),
            in_flight_notify: Notify::new(),
            status_tx,
            _status_rx: status_rx,
        }
    }
}

impl PluginUpdateManager {
    pub fn snapshot(&self) -> PluginForceUpdateStatus {
        self.status_tx.borrow().clone()
    }

    pub fn subscribe(&self) -> watch::Receiver<PluginForceUpdateStatus> {
        self.status_tx.subscribe()
    }

    fn mutate_and_publish(&self, f: impl FnOnce(&mut UpdaterInner)) -> PluginForceUpdateStatus {
        let snap = if let Ok(mut guard) = self.inner.lock() {
            f(&mut guard);
            guard.revision = guard.revision.wrapping_add(1);
            guard.build_status()
        } else {
            self.snapshot()
        };
        let _ = self.status_tx.send_replace(snap.clone());
        snap
    }

    /// 供 `/api/bootstrap` 刷新发现存在更高版本已安装插件时，异步派发去重强制更新任务。
    pub fn trigger_from_catalog(&self, st: Arc<BridgeState>, platforms: &[Value], stale: bool) {
        if stale || auto_update_disabled_by_env() {
            return;
        }
        let candidates = extract_candidates(platforms, None);
        if candidates.is_empty() {
            let installed_ids: HashSet<String> = st
                .plugin_manager
                .list_plugins()
                .into_iter()
                .map(|p| p.id)
                .collect();
            self.mutate_and_publish(|inner| {
                inner.last_checked_at = Some(now_ms());
                inner.items.retain(|id, item| {
                    installed_ids.contains(id)
                        && (item.status == "updating" || item.status == "pending")
                });
            });
            return;
        }
        self.mutate_and_publish(|inner| {
            inner.last_checked_at = Some(now_ms());
            for cand in &candidates {
                let is_running = inner
                    .items
                    .get(&cand.id)
                    .is_some_and(|i| i.status == "updating");
                if !is_running {
                    let prev_attempts = inner.items.get(&cand.id).map(|i| i.attempts).unwrap_or(0);
                    inner.items.insert(
                        cand.id.clone(),
                        PluginForceUpdateItem {
                            id: cand.id.clone(),
                            name: cand.name.clone(),
                            current_version: cand.current_version.clone(),
                            target_version: cand.target_version.clone(),
                            min_version: cand.min_version.clone(),
                            required: cand.required,
                            force_update: cand.force_update,
                            status: "pending".to_string(),
                            error: None,
                            attempts: prev_attempts,
                        },
                    );
                }
            }
        });
        let cloned = platforms.to_vec();
        tokio::spawn(async move {
            let _ = run_force_update(st, None, false, Some((cloned, false))).await;
        });
    }
}

fn auto_update_disabled_by_env() -> bool {
    std::env::var("CODA_DISABLE_AUTO_PLUGIN_UPDATE")
        .ok()
        .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
}

/// 执行一轮强制更新检查与安装（按插件 ID 严格并发去重，校验失败 fail-closed 并保留旧版）。
pub async fn run_force_update(
    st: Arc<BridgeState>,
    ids_filter: Option<HashSet<String>>,
    force_refresh: bool,
    preloaded: Option<(Vec<Value>, bool)>,
) -> PluginForceUpdateStatus {
    let updater = &st.plugin_updater;
    if st.plugin_manager.list_plugins().is_empty() {
        return updater.mutate_and_publish(|inner| {
            inner.checking = false;
            inner.last_checked_at = Some(now_ms());
            inner.items.clear();
        });
    }

    updater.mutate_and_publish(|inner| {
        inner.checking = true;
    });

    let (platforms, stale) = match preloaded {
        Some(v) => v,
        None => match bootstrap::load_enriched_catalog(&st, force_refresh).await {
            Ok(v) => v,
            Err(err) => {
                return updater.mutate_and_publish(|inner| {
                    inner.checking = false;
                    inner.last_checked_at = Some(now_ms());
                    for item in inner.items.values_mut() {
                        if item.status == "failed" {
                            item.error = Some(err.clone());
                        }
                    }
                });
            }
        },
    };

    if stale {
        return updater.mutate_and_publish(|inner| {
            inner.checking = false;
            inner.last_checked_at = Some(now_ms());
        });
    }

    let candidates = extract_candidates(&platforms, ids_filter.as_ref());
    if candidates.is_empty() {
        let installed_ids: HashSet<String> = st
            .plugin_manager
            .list_plugins()
            .into_iter()
            .map(|p| p.id)
            .collect();
        return updater.mutate_and_publish(|inner| {
            inner.checking = false;
            inner.last_checked_at = Some(now_ms());
            if ids_filter.is_none() {
                inner.items.retain(|id, item| {
                    installed_ids.contains(id)
                        && (item.status == "updating" || item.status == "pending")
                });
            }
        });
    }

    let mut claimed = Vec::new();
    let mut waited_ids = Vec::new();
    {
        let mut inflight = updater.in_flight.lock().unwrap_or_else(|e| e.into_inner());
        for cand in candidates {
            if inflight.insert(cand.id.clone()) {
                claimed.push(cand);
            } else {
                waited_ids.push(cand.id);
            }
        }
    }

    if !claimed.is_empty() {
        updater.mutate_and_publish(|inner| {
            inner.checking = false;
            inner.last_checked_at = Some(now_ms());
            inner.updated_ids.clear();
            for cand in &claimed {
                let prev_attempts = inner.items.get(&cand.id).map(|i| i.attempts).unwrap_or(0);
                inner.items.insert(
                    cand.id.clone(),
                    PluginForceUpdateItem {
                        id: cand.id.clone(),
                        name: cand.name.clone(),
                        current_version: cand.current_version.clone(),
                        target_version: cand.target_version.clone(),
                        min_version: cand.min_version.clone(),
                        required: cand.required,
                        force_update: cand.force_update,
                        status: "updating".to_string(),
                        error: None,
                        attempts: prev_attempts.saturating_add(1),
                    },
                );
            }
        });

        for cand in claimed {
            let outcome = execute_single_upgrade(&st, &cand).await;
            {
                let mut inflight = updater.in_flight.lock().unwrap_or_else(|e| e.into_inner());
                inflight.remove(&cand.id);
            }
            updater.in_flight_notify.notify_waiters();

            updater.mutate_and_publish(|inner| match &outcome {
                Ok(()) => {
                    if let Some(entry) = inner.items.get_mut(&cand.id) {
                        entry.current_version = cand.target_version.clone();
                        entry.status = "updated".to_string();
                        entry.error = None;
                    }
                    if !inner.updated_ids.contains(&cand.id) {
                        inner.updated_ids.push(cand.id.clone());
                    }
                    inner.last_updated_at = Some(now_ms());
                }
                Err(err) if err.contains("被卸载") => {
                    // 并发卸载中止提交属于正常收敛，清除该插件残留任务项且不阻塞其他功能。
                    inner.items.remove(&cand.id);
                }
                Err(err) => {
                    if let Some(entry) = inner.items.get_mut(&cand.id) {
                        entry.status = "failed".to_string();
                        entry.error = Some(err.clone());
                    }
                }
            });
        }
    } else {
        updater.mutate_and_publish(|inner| {
            inner.checking = false;
        });
    }

    // 并发去重：若同一插件正由另一任务升级，等待该插件完成并共享结果，绝不并发双下。
    if !waited_ids.is_empty() {
        loop {
            let notified = updater.in_flight_notify.notified();
            let still_running = {
                let inflight = updater.in_flight.lock().unwrap_or_else(|e| e.into_inner());
                waited_ids.iter().any(|id| inflight.contains(id))
            };
            if !still_running {
                break;
            }
            notified.await;
        }
    }

    updater.snapshot()
}

async fn execute_single_upgrade(st: &BridgeState, cand: &UpdateCandidate) -> Result<(), String> {
    let Some(sha) = cand.sha256.as_deref().filter(|s| is_valid_sha256_hex(s)) else {
        return Err("插件目录条目缺少有效的 64 位 SHA-256 摘要，已拒绝自动覆盖旧版".to_string());
    };
    let publisher = bootstrap::resolve_bootstrap_repo_url(st)
        .and_then(|url| st.plugin_manager.native_publisher(&url, &cand.url))
        .filter(|id| cand.publisher.as_ref() == Some(id));
    let rec = st
        .plugin_manager
        .install_from_catalog_with_options(
            &cand.url,
            Some(sha),
            Some((&cand.id, Some(&cand.target_version))),
            publisher.as_deref(),
            true,
            true,
            true,
        )
        .await?;
    plugins::invalidate_plugin(st, &rec);
    if rec.mode != PluginEnableMode::Disabled {
        if !rec.active {
            return Err(rec
                .last_error
                .unwrap_or_else(|| "新版本插件未能激活".to_string()));
        }
        auth::restore_package(st, &rec.id).await;
    }
    Ok(())
}

/// 启动后台插件强制更新巡检协程（启动短暂延迟后执行一次，之后按周期自动巡检）。
pub fn spawn_auto_update_loop(st: Arc<BridgeState>) {
    if auto_update_disabled_by_env() {
        return;
    }
    let startup_ms = std::env::var("CODA_PLUGIN_AUTO_UPDATE_DELAY_MS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(DEFAULT_STARTUP_DELAY_MS);
    let interval_secs = std::env::var("CODA_PLUGIN_AUTO_UPDATE_INTERVAL_SECS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .filter(|&s| s >= 10)
        .unwrap_or(DEFAULT_POLL_INTERVAL_SECS);

    tokio::spawn(async move {
        if startup_ms > 0 {
            tokio::time::sleep(Duration::from_millis(startup_ms)).await;
        }
        loop {
            let status = run_force_update(st.clone(), None, true, None).await;
            let sleep_secs = if status.state == "failed" {
                FAILED_RETRY_INTERVAL_SECS.min(interval_secs)
            } else {
                interval_secs
            };
            tokio::time::sleep(Duration::from_secs(sleep_secs)).await;
        }
    });
}

pub(crate) async fn get_update_status(State(st): State<Arc<BridgeState>>) -> Response {
    ok(serde_json::to_value(st.plugin_updater.snapshot()).unwrap_or_default())
}

#[derive(Deserialize, Default)]
pub(crate) struct ForceUpdateBody {
    #[serde(default)]
    ids: Vec<String>,
    #[serde(default = "default_true")]
    refresh: bool,
}

fn default_true() -> bool {
    true
}

pub(crate) async fn trigger_force_update(
    State(st): State<Arc<BridgeState>>,
    body: Option<Json<ForceUpdateBody>>,
) -> Response {
    let req = body.map(|Json(b)| b).unwrap_or_default();
    let filter: Option<HashSet<String>> = (!req.ids.is_empty()).then(|| {
        req.ids
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    });
    let status = run_force_update(st, filter, req.refresh, None).await;
    ok(serde_json::to_value(status).unwrap_or_default())
}

pub(crate) async fn stream_update_events(State(st): State<Arc<BridgeState>>) -> Response {
    let rx = st.plugin_updater.subscribe();
    let initial = st.plugin_updater.snapshot();
    let event_stream = stream::unfold((rx, Some(initial)), |(mut rx, pending)| async move {
        if let Some(first) = pending {
            let payload = serde_json::to_string(&first).unwrap_or_else(|_| "{}".to_string());
            let chunk = format!("event: plugin-update\ndata: {payload}\n\n");
            return Some((Ok::<_, std::convert::Infallible>(chunk), (rx, None)));
        }
        match tokio::time::timeout(Duration::from_secs(25), rx.changed()).await {
            Ok(Ok(())) => {
                let snap = rx.borrow_and_update().clone();
                let payload = serde_json::to_string(&snap).unwrap_or_else(|_| "{}".to_string());
                let chunk = format!("event: plugin-update\ndata: {payload}\n\n");
                Some((Ok::<_, std::convert::Infallible>(chunk), (rx, None)))
            }
            Ok(Err(_)) => None,
            Err(_) => Some((
                Ok::<_, std::convert::Infallible>(": keepalive\n\n".to_string()),
                (rx, None),
            )),
        }
    });
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/event-stream; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
            (header::CONNECTION, "keep-alive"),
        ],
        Body::from_stream(event_stream),
    )
        .into_response()
}
