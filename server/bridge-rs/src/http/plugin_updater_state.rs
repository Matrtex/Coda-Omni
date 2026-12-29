// 插件强制更新状态模型与策略评估：定义跨端统一状态快照、目录项强制更新判定与待升级候选提取。

use crate::http::discovery::is_newer_semver;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginForceUpdateItem {
    pub id: String,
    pub name: String,
    pub current_version: String,
    pub target_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_version: Option<String>,
    pub required: bool,
    pub force_update: bool,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub attempts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginForceUpdateStatus {
    pub state: String,
    pub blocking: bool,
    pub revision: u64,
    pub message: String,
    pub total: usize,
    pub completed: usize,
    pub failed_count: usize,
    pub in_flight_ids: Vec<String>,
    pub updated_ids: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_checked_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_updated_at: Option<i64>,
    pub items: Vec<PluginForceUpdateItem>,
}

impl Default for PluginForceUpdateStatus {
    fn default() -> Self {
        Self {
            state: "idle".to_string(),
            blocking: false,
            revision: 0,
            message: String::new(),
            total: 0,
            completed: 0,
            failed_count: 0,
            in_flight_ids: Vec::new(),
            updated_ids: Vec::new(),
            last_checked_at: None,
            last_updated_at: None,
            items: Vec::new(),
        }
    }
}

#[derive(Default)]
pub(super) struct UpdaterInner {
    pub(super) revision: u64,
    pub(super) checking: bool,
    pub(super) last_checked_at: Option<i64>,
    pub(super) last_updated_at: Option<i64>,
    pub(super) items: HashMap<String, PluginForceUpdateItem>,
    pub(super) updated_ids: Vec<String>,
}

impl UpdaterInner {
    pub(super) fn build_status(&self) -> PluginForceUpdateStatus {
        let mut items: Vec<PluginForceUpdateItem> = self.items.values().cloned().collect();
        items.sort_by(|a, b| a.id.cmp(&b.id));
        let in_flight_ids: Vec<String> = items
            .iter()
            .filter(|i| i.status == "updating" || i.status == "pending")
            .map(|i| i.id.clone())
            .collect();
        let failed_items: Vec<&PluginForceUpdateItem> =
            items.iter().filter(|i| i.status == "failed").collect();
        let updated_count = items.iter().filter(|i| i.status == "updated").count();
        let total = items.len();
        let failed_count = failed_items.len();

        let (state, blocking, message) = if !in_flight_ids.is_empty() {
            let names: Vec<&str> = items
                .iter()
                .filter(|i| i.status == "updating" || i.status == "pending")
                .map(|i| i.name.as_str())
                .take(2)
                .collect();
            let msg = if names.is_empty() {
                "正在更新必要插件…".to_string()
            } else {
                format!(
                    "正在更新必要插件（{}/{}）：{}…",
                    updated_count + 1,
                    total.max(1),
                    names.join("、")
                )
            };
            let block = items.iter().any(|i| {
                (i.status == "updating" || i.status == "pending") && (i.force_update || i.required)
            });
            ("updating".to_string(), block, msg)
        } else if failed_count > 0 {
            let names: Vec<&str> = failed_items.iter().map(|i| i.name.as_str()).take(2).collect();
            let first_err = failed_items
                .first()
                .and_then(|i| i.error.as_deref())
                .unwrap_or("");
            let msg = if first_err.is_empty() {
                format!("插件更新失败（{}），请重试", names.join("、"))
            } else {
                format!("插件更新失败（{}）：{first_err}", names.join("、"))
            };
            let block = failed_items.iter().any(|i| i.force_update || i.required);
            ("failed".to_string(), block, msg)
        } else if self.checking {
            ("checking".to_string(), false, "正在检查必要插件更新…".to_string())
        } else if self.last_checked_at.is_some() {
            let msg = if !self.updated_ids.is_empty() {
                format!("已自动更新 {} 个插件至最新版本", self.updated_ids.len())
            } else {
                "所有已安装插件均为最新版本".to_string()
            };
            ("up_to_date".to_string(), false, msg)
        } else {
            ("idle".to_string(), false, String::new())
        };

        PluginForceUpdateStatus {
            state,
            blocking,
            revision: self.revision,
            message,
            total,
            completed: updated_count,
            failed_count,
            in_flight_ids,
            updated_ids: self.updated_ids.clone(),
            last_checked_at: self.last_checked_at,
            last_updated_at: self.last_updated_at,
            items,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct UpdateCandidate {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) current_version: String,
    pub(super) target_version: String,
    pub(super) min_version: Option<String>,
    pub(super) required: bool,
    pub(super) force_update: bool,
    pub(super) publisher: Option<String>,
    pub(super) url: String,
    pub(super) sha256: Option<String>,
}

/// 按统一强制更新契约为目录条目注入 `updateAvailable`、`belowMinVersion`、`required`、`forceUpdate`。
pub(crate) fn annotate_catalog_item(
    obj: &mut Map<String, Value>,
    installed_ver: Option<&str>,
    stale: bool,
) {
    let remote_ver = obj
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("1.0.0")
        .to_string();
    let min_ver = obj
        .get("minVersion")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let catalog_required = obj.get("required").and_then(Value::as_bool).unwrap_or(false);
    let catalog_force = obj.get("forceUpdate").and_then(Value::as_bool).unwrap_or(false);

    let update_available =
        !stale && installed_ver.is_some_and(|iv| is_newer_semver(&remote_ver, iv));
    let below_min = !stale
        && installed_ver.is_some_and(|iv| {
            min_ver
                .as_deref()
                .is_some_and(|mv| is_newer_semver(mv, iv))
        });
    // 凡已安装插件在目录中存在更高版本（或低于 minVersion），默认自动触发强制更新。
    let force_update = update_available || below_min;
    let required = force_update || catalog_required || catalog_force;

    obj.insert("updateAvailable".to_string(), Value::Bool(update_available));
    obj.insert("belowMinVersion".to_string(), Value::Bool(below_min));
    obj.insert("forceUpdate".to_string(), Value::Bool(force_update));
    obj.insert("required".to_string(), Value::Bool(required));
}

pub(super) fn extract_candidates(
    platforms: &[Value],
    ids_filter: Option<&HashSet<String>>,
) -> Vec<UpdateCandidate> {
    let mut out = Vec::new();
    for item in platforms {
        let Some(id) = item.get("id").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if id.is_empty() || ids_filter.is_some_and(|f| !f.contains(id)) {
            continue;
        }
        let installed = item.get("installed").and_then(Value::as_bool).unwrap_or(false);
        let needs_update = item.get("forceUpdate").and_then(Value::as_bool).unwrap_or(false)
            || item.get("updateAvailable").and_then(Value::as_bool).unwrap_or(false)
            || item.get("belowMinVersion").and_then(Value::as_bool).unwrap_or(false);
        if !installed || !needs_update {
            continue;
        }
        let url = item
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if url.is_empty() {
            continue;
        }
        out.push(UpdateCandidate {
            id: id.to_string(),
            name: item
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(id)
                .to_string(),
            current_version: item
                .get("installedVersion")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            target_version: item
                .get("version")
                .and_then(Value::as_str)
                .unwrap_or("1.0.0")
                .to_string(),
            min_version: item
                .get("minVersion")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            required: item.get("required").and_then(Value::as_bool).unwrap_or(true),
            force_update: true,
            publisher: item.get("nativePublisher").and_then(Value::as_str).map(str::to_owned),
            url,
            sha256: item
                .get("sha256")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        });
    }
    out
}
