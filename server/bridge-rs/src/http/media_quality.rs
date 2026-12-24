// 平台级音质目录与单曲可用音质解析、结构化不可播原因归一化路由。

use super::{ok, BridgeState};
use axum::extract::State;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

const QUALITIES_TIMEOUT_MS: u64 = 3_000;

#[derive(Deserialize)]
pub(crate) struct TrackQualitiesBody {
    song: Value,
}

/// 仅采用插件返回的档位，保留插件顺序、原始标识和不可用原因。
fn normalize_qualities(raw: &Value) -> Vec<Value> {
    let Some(arr) = raw.as_array()
        .or_else(|| raw.get("qualities").and_then(Value::as_array))
        .or_else(|| raw.get("items").and_then(Value::as_array))
    else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    arr.iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let id = obj.get("id").or_else(|| obj.get("quality")).and_then(Value::as_str)?.trim();
            if id.is_empty() || !seen.insert(id) {
                return None;
            }
            let label = obj
                .get("label")
                .or_else(|| obj.get("title"))
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(id);
            let mut next = obj.clone();
            next.insert("id".to_string(), Value::String(id.to_string()));
            next.insert("label".to_string(), Value::String(label.to_string()));
            next.entry("available".to_string()).or_insert(Value::Bool(true));
            next.entry("selectable".to_string()).or_insert(Value::Bool(true));
            Some(Value::Object(next))
        })
        .collect()
}

pub(crate) fn qualities_from_profile(profile: Option<&Value>) -> Vec<Value> {
    profile.and_then(|p| p.get("qualities")).map(normalize_qualities).unwrap_or_default()
}

/// 根据平台 profile 与请求音质生成合法的降级尝试队列，避免向不支持该档位的平台发起无效请求。
pub(crate) fn build_platform_quality_tiers(
    profile: Option<&Value>,
    requested: &str,
    allow_downgrade: bool,
) -> Vec<String> {
    let req = requested.trim().to_string();
    let declared: Vec<String> = qualities_from_profile(profile)
        .into_iter()
        .filter_map(|q| {
            if q.get("available").and_then(Value::as_bool) == Some(false) {
                return None;
            }
            q.get("id").and_then(Value::as_str).map(str::to_string)
        })
        .collect();

    if declared.is_empty() {
        let mut tiers = vec![if req.is_empty() { "lossless".to_string() } else { req.clone() }];
        if allow_downgrade {
            if matches!(req.as_str(), "jymaster" | "hires" | "jyeffect" | "sky") {
                tiers.push("lossless".to_string());
            }
            if req != "standard" {
                tiers.push("standard".to_string());
            }
        }
        return tiers;
    }

    let mut tiers = Vec::new();
    if declared.iter().any(|d| d == &req) {
        tiers.push(req.clone());
    } else if !allow_downgrade {
        return Vec::new();
    }

    if allow_downgrade {
        if tiers.is_empty() {
            if let Some(def) = profile
                .and_then(|p| p.get("defaultQuality"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .filter(|d| declared.iter().any(|x| x == d))
            {
                tiers.push(def);
            }
        }
        for id in declared {
            if !tiers.contains(&id) {
                tiers.push(id);
            }
        }
        tiers.truncate(3);
    }
    tiers
}

/// 将插件异常文本归一为结构化不可播原因码与友好提示。
pub(crate) fn classify_unavailable_error(raw: &str, source_name: &str) -> (&'static str, String) {
    let low = raw.to_ascii_lowercase();
    let prefix = if source_name.trim().is_empty() {
        "当前平台".to_string()
    } else {
        source_name.trim().to_string()
    };

    if low.contains("drm_protected") || low.contains("drm") || low.contains("加密") {
        return ("drm_protected", format!("{prefix} 该曲目受平台 DRM 加密保护，暂无法播放"));
    }
    if low.contains("vip_required") || low.contains("vip") || low.contains("会员") || low.contains("付费") {
        return ("vip_required", format!("{prefix} 该曲目需要平台会员或购买数字专辑，暂无法播放"));
    }
    if low.contains("copyright") || low.contains("版权") || low.contains("下架") {
        return ("copyright_restricted", format!("{prefix} 该曲目受版权限制或已下架，暂无法播放"));
    }
    if low.contains("region") || low.contains("地区") || low.contains("海外") {
        return ("region_locked", format!("{prefix} 该曲目受地区版权限制，暂无法播放"));
    }
    if low.contains("login_required") || low.contains("unauthorized") || low.contains("未登录") {
        return ("login_required", format!("{prefix} 需要登录账号后才可播放该曲目"));
    }
    if low.contains("quality_unsupported") || low.contains("unsupported quality") {
        return ("quality_unsupported", format!("{prefix} 当前曲目不支持所选音质"));
    }
    if low.contains("timeout") || low.contains("network") || low.contains("超时") {
        return ("network_error", format!("{prefix} 获取音频地址超时，请检查网络后重试"));
    }
    let cleaned = raw
        .trim()
        .trim_start_matches("Error:")
        .trim_start_matches("SourceError:")
        .trim();
    if !cleaned.is_empty() && cleaned.chars().count() <= 80 && !low.contains("referenceerror") && !low.contains("typeerror") {
        return ("unavailable", cleaned.to_string());
    }
    ("unavailable", format!("{prefix} 暂无法提供该曲目的可播放音频流"))
}

/// 解析指定曲目的可用音质列表（优先插件动态 getTrackQualities，否则回退到平台 profile.qualities）。
pub(crate) async fn resolve_track_qualities_payload(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
) -> Value {
    let Some(rt) = st.plugin_manager.get_source_runtime(source_id) else {
        return json!({
            "sourceId": source_id,
            "sourceName": source_id,
            "supportsQualitySwitch": false,
            "qualities": [],
        });
    };

    let mut dynamic = Value::Null;
    if rt.capabilities.iter().any(|c| c == "playback.audio@1") {
        if let Ok(Ok(raw)) = tokio::time::timeout(
            Duration::from_millis(QUALITIES_TIMEOUT_MS),
            st.plugin_manager.invoke_capability(
                source_id,
                "playback.audio@1",
                "getTrackQualities",
                std::slice::from_ref(song),
            ),
        )
        .await
        {
            dynamic = raw;
        }
    }

    let mut qualities = normalize_qualities(&dynamic);
    let profile = rt.profile.as_ref();
    if qualities.is_empty() {
        qualities = qualities_from_profile(profile);
    }
    let supports_switch = !qualities.is_empty() && dynamic.get("supportsQualitySwitch")
        .and_then(Value::as_bool)
        .or_else(|| profile?.get("supportsQualitySwitch")?.as_bool())
        .unwrap_or(qualities.len() > 1);
    let default_quality = dynamic.get("defaultQuality").and_then(Value::as_str)
        .or_else(|| profile?.get("defaultQuality")?.as_str())
        .filter(|id| qualities.iter().any(|q| q["id"].as_str() == Some(*id)))
        .or_else(|| qualities.first()?.get("id")?.as_str());

    json!({
        "sourceId": rt.source_id,
        "sourceName": rt.name,
        "supportsQualitySwitch": supports_switch,
        "defaultQuality": default_quality,
        "qualities": qualities,
        "profile": rt.profile,
    })
}

pub(crate) async fn resolve_track_qualities(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<TrackQualitiesBody>,
) -> Response {
    let source_id = body.song.get("sourceId").and_then(Value::as_str).unwrap_or("");
    let payload = resolve_track_qualities_payload(&st, source_id, &body.song).await;
    ok(payload)
}
