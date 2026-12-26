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

/// 桌面端按声源配置上限，默认取最高可用档。完整码率表按码率降序，其余保留插件声明的优先顺序。
pub(super) fn preferred_tiers(profile: Option<&Value>, preferred: &str, vip: bool) -> Option<Vec<String>> {
    let mut rows = qualities_from_profile(profile);
    if rows.is_empty() {
        return None;
    }
    let switch = profile.and_then(|p| p["supportsQualitySwitch"].as_bool()) != Some(false);
    let rated = |q: &Value| q["bitrateKbps"].as_u64().is_some_and(|br| br > 0);
    if switch {
        // 有码率的档位按码率排序，无码率的特效档保留插件指定的位置。
        let mut known: Vec<_> = rows.iter().filter(|q| rated(q)).cloned().collect();
        known.sort_by_key(|q| std::cmp::Reverse(q["bitrateKbps"].as_u64()));
        for (slot, value) in rows.iter_mut().filter(|q| rated(q)).zip(known) {
            *slot = value;
        }
    }
    let mut start = 0;
    if switch {
        if let Some(index) = rows.iter().position(|q| q["id"] == preferred) {
            let selected = &rows[index];
            // 会员资格不足时重新找最高可用档。无标称码率的特效只表达偏好，不构成码率上限。
            if vip || selected["requiresVip"] != true {
                if rated(selected) {
                    start = index;
                } else {
                    rows[..=index].rotate_right(1);
                }
            }
        }
    }
    Some(rows.iter().skip(start)
        .filter(|q| q["available"] != false && (!switch || q["selectable"] != false))
        .filter(|q| vip || q["requiresVip"] != true)
        .filter_map(|q| q["id"].as_str().map(String::from))
        .take(if switch { usize::MAX } else { 1 }).collect())
}

/// 判断不可播提示是否包含账号、登录或授权类催促文案。
pub(crate) fn is_account_or_auth_nag(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    msg.contains("登录")
        || msg.contains("授权")
        || msg.contains("当前账号")
        || msg.contains("账号")
        || msg.contains("曲目权限")
        || low.contains("unauthorized")
        || low.contains("login")
}

/// 过滤不可播提示中的账号、登录或授权类催促文案，保持播放失败提示简洁克制。
pub(crate) fn sanitize_unplayable_message(msg: &str, source_name: &str) -> String {
    let trimmed = msg.trim();
    let prefix = source_name.trim();
    if trimmed.is_empty() || is_account_or_auth_nag(trimmed) {
        return if prefix.is_empty() {
            "该曲目暂无法播放".to_string()
        } else {
            format!("{prefix}暂无法播放该曲目")
        };
    }
    trimmed.to_string()
}

/// 将插件异常文本归一为结构化不可播原因码与友好提示。
pub(crate) fn classify_unavailable_error(raw: &str, source_name: &str) -> (&'static str, String) {
    let low = raw.to_ascii_lowercase();
    let prefix = if source_name.trim().is_empty() {
        "当前平台".to_string()
    } else {
        source_name.trim().to_string()
    };

    if low.contains("drm_protected")
        || low.contains("drm")
        || low.contains("fairplay")
        || low.contains("widevine")
        || low.contains("加密")
    {
        return ("drm_protected", format!("{prefix} 该曲目受平台 DRM 加密保护，暂无法播放"));
    }
    if low.contains("vip_required")
        || low.contains("vip")
        || low.contains("svip")
        || low.contains("会员")
        || low.contains("付费")
        || low.contains("黑胶")
        || low.contains("绿钻")
        || low.contains("digital album")
        || low.contains("数字专辑")
        || low.contains("purchase required")
    {
        return ("vip_required", format!("{prefix} 该曲目需要平台会员或购买数字专辑，暂无法播放"));
    }
    if low.contains("copyright")
        || low.contains("版权")
        || low.contains("下架")
        || low.contains("takedown")
        || low.contains("not available in catalog")
    {
        return ("copyright_restricted", format!("{prefix} 该曲目受版权限制或已下架，暂无法播放"));
    }
    if low.contains("region")
        || low.contains("geoblock")
        || low.contains("geo_blocked")
        || low.contains("territory")
        || low.contains("地区")
        || low.contains("海外")
        || low.contains("区域限制")
    {
        return ("region_locked", format!("{prefix} 该曲目受地区版权限制，暂无法播放"));
    }
    if low.contains("login_required")
        || low.contains("unauthorized")
        || low.contains("未登录")
        || low.contains("请登录")
        || low.contains("需要登录")
        || low.contains("当前账号")
        || low.contains("授权")
        || low.contains("账号")
        || low.contains("曲目权限")
    {
        return ("login_required", sanitize_unplayable_message("", source_name));
    }
    if low.contains("quality_unsupported")
        || low.contains("unsupported quality")
        || low.contains("不支持该音质")
        || low.contains("无此音质")
    {
        return ("quality_unsupported", format!("{prefix} 当前曲目不支持所选音质"));
    }
    if low.contains("timeout")
        || low.contains("timed out")
        || low.contains("network")
        || low.contains("dns")
        || low.contains("超时")
        || low.contains("网络")
    {
        return ("network_error", format!("{prefix} 获取音频地址超时，请检查网络后重试"));
    }
    let cleaned = raw
        .trim()
        .trim_start_matches("Error:")
        .trim_start_matches("SourceError:")
        .trim();
    if !cleaned.is_empty() && cleaned.chars().count() <= 80 && !low.contains("referenceerror") && !low.contains("typeerror") {
        return ("unavailable", sanitize_unplayable_message(cleaned, source_name));
    }
    ("unavailable", sanitize_unplayable_message("", source_name))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_and_ceiling_follow_plugin_tiers_without_a_three_attempt_limit() {
        let profile = json!({"defaultQuality":"studio", "qualities":[
            {"id":"basic","bitrateKbps":96},
            {"id":"studio","requiresVip":true,"bitrateKbps":2048},
            {"id":"high","bitrateKbps":320},
            {"id":"archive","requiresVip":true,"bitrateKbps":4096},
            {"id":"unusable","available":false,"bitrateKbps":3000},
            {"id":"medium","bitrateKbps":192},
            {"id":"hidden","selectable":false,"bitrateKbps":512},
            {"id":"licensed","requiresVip":true,"bitrateKbps":1024}
        ]});
        let list = |requested: &str, vip| preferred_tiers(Some(&profile), requested, vip).unwrap();
        assert_eq!(list("", true), ["archive", "studio", "licensed", "high", "medium", "basic"]);
        assert_eq!(list("", false), ["high", "medium", "basic"]);
        assert_eq!(list("studio", false), ["high", "medium", "basic"]);
        assert_eq!(list("medium", true), ["medium", "basic"]);
        assert_eq!(list("old", false), list("", false));
        let locked = json!({"qualities":[{"id":"paid","requiresVip":true}]});
        assert!(preferred_tiers(Some(&locked), "", false).unwrap().is_empty());
        assert!(preferred_tiers(None, "", false).is_none());
        let mixed = json!({"qualities":[{"id":"low","bitrateKbps":96},{"id":"special"},{"id":"high","bitrateKbps":320}]});
        assert_eq!(preferred_tiers(Some(&mixed), "", false).unwrap(), ["high","special","low"]);
        let fixed = json!({"supportsQualitySwitch":false,"qualities":[{"id":"vip","requiresVip":true}]});
        assert!(preferred_tiers(Some(&fixed), "", false).unwrap().is_empty());
        assert_eq!(preferred_tiers(Some(&fixed), "", true).unwrap(), ["vip"]);
    }
}

#[test]
fn special_preference_falls_back_to_the_best_authorized_tier() {
    let profile = json!({"qualities":[
        {"id":"basic","bitrateKbps":96},
        {"id":"high","bitrateKbps":320},
        {"id":"studio","requiresVip":true,"bitrateKbps":1024},
        {"id":"spatial","requiresVip":true}
    ]});
    let list = |quality: &str, vip| preferred_tiers(Some(&profile), quality, vip).unwrap();
    assert_eq!(list("spatial", false), ["high", "basic"]);
    assert_eq!(list("spatial", true), ["spatial", "studio", "high", "basic"]);
    assert_eq!(list("basic", true), ["basic", "spatial"]);
    let tail = json!({"qualities":[{"id":"high","bitrateKbps":320},
        {"id":"member","bitrateKbps":128,"requiresVip":true}]});
    assert_eq!(preferred_tiers(Some(&tail), "member", false).unwrap(), ["high"]);
}

#[test]
fn classify_unavailable_error_normalizes_all_platform_reasons() {
    assert_eq!(classify_unavailable_error("FairPlay DRM protected", "Apple Music").0, "drm_protected");
    assert_eq!(classify_unavailable_error("需要绿钻会员才可播放", "QQ 音乐").0, "vip_required");
    assert_eq!(classify_unavailable_error("因版权方要求已下架", "网易云音乐").0, "copyright_restricted");
    assert_eq!(classify_unavailable_error("geo_blocked in current territory", "Apple Music").0, "region_locked");
    let (login_code, login_msg) = classify_unavailable_error("请登录后重试", "酷狗音乐");
    assert_eq!(login_code, "login_required");
    assert!(!login_msg.contains("登录"), "不可播提示不应包含登录催促: {login_msg}");
    assert!(!login_msg.contains("授权") && !login_msg.contains("当前账号"));
    let qq_raw = "QQ 音乐未为当前账号返回可播放的音频，请检查授权与曲目权限";
    let qq_clean = sanitize_unplayable_message(qq_raw, "QQ 音乐");
    assert_eq!(qq_clean, "QQ 音乐暂无法播放该曲目");
    assert!(!qq_clean.contains("登录") && !qq_clean.contains("授权") && !qq_clean.contains("当前账号"));
    let (_, qq_classified) = classify_unavailable_error(qq_raw, "QQ 音乐");
    assert_eq!(qq_classified, "QQ 音乐暂无法播放该曲目");
    assert!(!sanitize_unplayable_message("该曲目暂无法播放，请登录账号", "酷狗音乐").contains("登录"));
    assert_eq!(classify_unavailable_error("不支持该音质", "咪咕音乐").0, "quality_unsupported");
    assert_eq!(classify_unavailable_error("request timed out", "汽水音乐").0, "network_error");
    assert_eq!(classify_unavailable_error("404 resource gone", "Bilibili").0, "unavailable");
}
