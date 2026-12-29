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
const NATIVE_ADDON_QUALITIES_TIMEOUT_MS: u64 = 8_000;
const QUALITIES_CACHE_TTL: Duration = Duration::from_secs(120);

/// 声明原生扩展模块的插件在冷启动 worker 与实网探针时需要更充裕的动态音质探测超时。
pub(super) fn qualities_timeout_ms(has_native_addon: bool) -> u64 {
    if has_native_addon {
        NATIVE_ADDON_QUALITIES_TIMEOUT_MS
    } else {
        QUALITIES_TIMEOUT_MS
    }
}

fn track_qualities_cache_key(source_id: &str, song: &Value) -> Option<String> {
    let song_id = song.get("id").and_then(|v| {
        v.as_str()
            .map(str::to_owned)
            .or_else(|| v.as_i64().map(|n| n.to_string()))
            .or_else(|| v.as_u64().map(|n| n.to_string()))
    })?;
    if source_id.is_empty() || song_id.is_empty() {
        return None;
    }
    Some(format!("qualities:{source_id}:{song_id}"))
}

fn merge_dynamic_profile(base_profile: Option<&Value>, payload: &Value) -> Option<Value> {
    let qualities = payload.get("qualities")?.as_array()?;
    if qualities.is_empty() {
        return None;
    }
    let mut obj = base_profile
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    obj.insert("qualities".to_string(), Value::Array(qualities.clone()));
    if let Some(def) = payload.get("defaultQuality").filter(|v| v.is_string()) {
        obj.insert("defaultQuality".to_string(), def.clone());
    }
    if let Some(sw) = payload.get("supportsQualitySwitch").filter(|v| v.is_boolean()) {
        obj.insert("supportsQualitySwitch".to_string(), sw.clone());
    }
    Some(Value::Object(obj))
}

/// 复用当前作用域内已缓存的单曲动态音质目录，供最优可用自动选档按需识别动态开放的高音质档位。
pub(super) fn cached_effective_profile(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    base_profile: Option<&Value>,
) -> Option<Value> {
    let key = track_qualities_cache_key(source_id, song)?;
    let (cached, _) = st.media_cache.get_scoped(&key)?;
    merge_dynamic_profile(base_profile, &cached)
}

/// 检查用户偏好档位是否在静态 profile 中被标记为不可用/不可选（需要动态探测解锁）。
pub(super) fn is_static_disabled_tier(profile: Option<&Value>, requested: &str) -> bool {
    let req = requested.trim();
    if req.is_empty() {
        return false;
    }
    qualities_from_profile(profile).into_iter().any(|q| {
        q.get("id").and_then(Value::as_str) == Some(req)
            && (q["available"] == false || q["selectable"] == false)
    })
}

/// 在 best_available 自动选档时按需合并缓存态单曲动态档位；若用户显式偏好静态置灰档位则触发一次动态探测。
pub(super) async fn resolve_best_available_profile(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    requested: &str,
    base_profile: Option<&Value>,
) -> Option<Value> {
    if let Some(merged) = cached_effective_profile(st, source_id, song, base_profile) {
        return Some(merged);
    }
    if is_static_disabled_tier(base_profile, requested) {
        let payload = resolve_track_qualities_payload(st, source_id, song).await;
        return merge_dynamic_profile(base_profile, &payload);
    }
    None
}

/// 官方播放器限定原源时，不把曲目信息交给其他插件或脚本尝试补全试听。
pub(super) fn fallback_policy(profile: Option<&Value>, cross: bool, lx: bool) -> (bool, bool) {
    if profile.is_some_and(|p| {
        let playback = &p["playback"];
        playback["strictSourceOnly"] == true && playback["webPlayer"].is_object()
    }) {
        return (false, false);
    }
    (cross, lx)
}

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
            let entry = item.as_str().map(|id| json!({"id": id}));
            let obj = entry.as_ref().unwrap_or(item).as_object()?;
            let id = obj.get("id").or_else(|| obj.get("quality")).and_then(Value::as_str)?.trim();
            if id.is_empty() || !seen.insert(id.to_owned()) {
                return None;
            }
            let label = obj
                .get("label")
                .or_else(|| obj.get("title"))
                .and_then(Value::as_str)
                .map(str::trim).filter(|s| !s.is_empty()).unwrap_or(id);
            let mut next = obj.clone();
            next.insert("id".to_string(), Value::String(id.to_string()));
            next.insert("label".to_string(), Value::String(label.to_string()));
            next.entry("available".to_string()).or_insert(Value::Bool(true));
            next.entry("selectable".to_string()).or_insert(Value::Bool(true));
            let disabled = next.get("available").and_then(Value::as_bool) == Some(false)
                || next.get("selectable").and_then(Value::as_bool) == Some(false);
            if disabled {
                let empty_reason = next
                    .get("reason")
                    .and_then(Value::as_str)
                    .is_none_or(|s| s.trim().is_empty());
                if empty_reason {
                    next.insert("reason".to_string(), Value::String("暂不可用".to_string()));
                }
            }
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

/// 根据平台实际登录态过滤并归一化不可播提示：仅在平台确实未登录且属于鉴权受限时才提示登录，已登录时绝不催促登录。
pub(crate) fn sanitize_unplayable_message_for_auth(
    msg: &str,
    source_name: &str,
    logged_in: bool,
) -> String {
    let trimmed = msg.trim();
    if trimmed.is_empty() {
        return "该曲目暂无法播放".to_string();
    }
    if is_account_or_auth_nag(trimmed) {
        return if !logged_in {
            "该曲目需登录对应平台播放".to_string()
        } else {
            "该曲目暂无法播放".to_string()
        };
    }
    let _ = source_name;
    trimmed.to_string()
}

/// 兼容默认调用入口（按已登录口径绝不误弹登录催促）。
pub(crate) fn sanitize_unplayable_message(msg: &str, source_name: &str) -> String {
    sanitize_unplayable_message_for_auth(msg, source_name, true)
}

/// 按平台登录态与上游真实错误文本生成精准不可播原因码与用户友好文案。
pub(crate) fn classify_unavailable_for_auth(
    raw: &str,
    source_name: &str,
    logged_in: bool,
) -> (&'static str, String) {
    let low = raw.to_ascii_lowercase();

    if low.contains("drm_protected")
        || low.contains("drm")
        || low.contains("fairplay")
        || low.contains("widevine")
        || low.contains("加密")
    {
        return ("drm_protected", "该曲目受数字版权保护，暂无法播放".to_string());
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
        return ("vip_required", "该曲目需平台 VIP 权限".to_string());
    }
    if low.contains("copyright")
        || low.contains("版权")
        || low.contains("下架")
        || low.contains("removed")
        || low.contains("takedown")
        || low.contains("not available in catalog")
    {
        return ("copyright_restricted", "该曲目暂无版权或已下架".to_string());
    }
    if low.contains("region")
        || low.contains("geoblock")
        || low.contains("geo_blocked")
        || low.contains("territory")
        || low.contains("地区")
        || low.contains("海外")
        || low.contains("区域限制")
    {
        return ("region_locked", "该曲目暂无版权或已下架".to_string());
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
        return if !logged_in {
            ("login_required", "该曲目需登录对应平台播放".to_string())
        } else {
            ("unavailable", "该曲目暂无法播放".to_string())
        };
    }
    if low.contains("quality_unsupported")
        || low.contains("unsupported quality")
        || low.contains("不支持该音质")
        || low.contains("无此音质")
    {
        return ("quality_unsupported", "当前曲目不支持所选音质".to_string());
    }
    if low.contains("timeout")
        || low.contains("timed out")
        || low.contains("network")
        || low.contains("dns")
        || low.contains("超时")
        || low.contains("网络")
    {
        return ("network_error", "音频加载超时或网络异常".to_string());
    }
    let cleaned = raw
        .trim()
        .trim_start_matches("Error:")
        .trim_start_matches("SourceError:")
        .trim();
    if !cleaned.is_empty()
        && cleaned.chars().count() <= 80
        && !low.contains("referenceerror")
        && !low.contains("typeerror")
    {
        return (
            "unavailable",
            sanitize_unplayable_message_for_auth(cleaned, source_name, logged_in),
        );
    }
    ("unavailable", "该曲目暂无法播放".to_string())
}

/// 兼容默认调用入口（按已登录口径分类）。
#[cfg(test)]
pub(crate) fn classify_unavailable_error(raw: &str, source_name: &str) -> (&'static str, String) {
    classify_unavailable_for_auth(raw, source_name, true)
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
    let scope = st.auth_store.scope(source_id);
    if rt.capabilities.iter().any(|c| c == "playback.audio@1") {
        if let Ok(Ok(raw)) = tokio::time::timeout(
            Duration::from_millis(qualities_timeout_ms(rt.has_native_addon)),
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
    let has_dynamic = !qualities.is_empty();
    let profile = rt.profile.as_ref();
    let profile_qualities = qualities_from_profile(profile);
    super::quality_labels::fill_labels(&mut qualities, &profile_qualities);
    let explicit_no_switch = dynamic
        .get("supportsQualitySwitch")
        .and_then(Value::as_bool)
        .or_else(|| profile.and_then(|p| p.get("supportsQualitySwitch")).and_then(Value::as_bool))
        == Some(false);
    if qualities.is_empty() {
        qualities = profile_qualities;
    } else if !explicit_no_switch {
        // 插件开启切换菜单且在 profile 中静态声明为不可用且不可选的档位，动态列表省略时仍置灰保留，供用户查看状态。
        let mut head = Vec::new();
        let mut tail = Vec::new();
        for (idx, q) in profile_qualities.into_iter().enumerate() {
            let Some(qid) = q["id"].as_str() else { continue };
            let static_disabled = q["available"] == false && q["selectable"] == false;
            if !static_disabled || qualities.iter().any(|d| d["id"].as_str().is_some_and(|id| id.eq_ignore_ascii_case(qid))) {
                continue;
            }
            let mut item = q;
            if let Some(obj) = item.as_object_mut() {
                obj.insert("available".to_string(), Value::Bool(false));
                obj.insert("selectable".to_string(), Value::Bool(false));
                if obj.get("reason").and_then(Value::as_str).is_none_or(|s| s.trim().is_empty()) {
                    obj.insert("reason".to_string(), Value::String("暂不可用".to_string()));
                }
            }
            if idx == 0 { head.push(item); } else { tail.push(item); }
        }
        if !head.is_empty() {
            head.append(&mut qualities);
            qualities = head;
        }
        qualities.append(&mut tail);
    }
    let supports_switch = !qualities.is_empty() && dynamic.get("supportsQualitySwitch")
        .and_then(Value::as_bool)
        .or_else(|| profile?.get("supportsQualitySwitch")?.as_bool())
        .unwrap_or(qualities.len() > 1);
    let default_quality = dynamic.get("defaultQuality").and_then(Value::as_str)
        .or_else(|| profile?.get("defaultQuality")?.as_str())
        .filter(|id| qualities.iter().any(|q| q["id"].as_str() == Some(*id) && q["available"] != false && q["selectable"] != false))
        .or_else(|| qualities.iter().find(|q| q["available"] != false && q["selectable"] != false).and_then(|q| q.get("id")?.as_str()))
        .or_else(|| qualities.first()?.get("id")?.as_str());

    let payload = json!({
        "sourceId": rt.source_id,
        "sourceName": rt.name,
        "supportsQualitySwitch": supports_switch,
        "defaultQuality": default_quality,
        "qualities": qualities,
        "profile": rt.profile,
    });
    if has_dynamic {
        if let Some(key) = track_qualities_cache_key(source_id, song) {
            st.media_cache
                .insert_scoped(key, payload.clone(), QUALITIES_CACHE_TTL, scope);
        }
    }
    payload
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
    #[test]
    fn strict_web_player_preserves_origin_and_preview() {
        let strict = serde_json::json!({"playback":{"strictSourceOnly":true,"webPlayer":{}}});
        assert_eq!(super::fallback_policy(Some(&strict), true, true), (false, false));
        assert_eq!(super::fallback_policy(None, false, true), (false, true));
        let other = serde_json::json!({"playback":{"strictSourceOnly":true}});
        assert_eq!(super::fallback_policy(Some(&other), true, true), (true, true));
        assert!(super::super::media_playback::is_trial_audio(&serde_json::json!({"isPreview":true})));
    }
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
    let (vip_code, vip_msg) = classify_unavailable_for_auth("需要绿钻会员才可播放", "QQ 音乐", true);
    assert_eq!(vip_code, "vip_required");
    assert_eq!(vip_msg, "该曲目需平台 VIP 权限");

    let (cr_code, cr_msg) = classify_unavailable_for_auth("因版权方要求已下架", "网易云音乐", true);
    assert_eq!(cr_code, "copyright_restricted");
    assert_eq!(cr_msg, "该曲目暂无版权或已下架");

    let (geo_code, geo_msg) = classify_unavailable_for_auth("geo_blocked in current territory", "Apple Music", true);
    assert_eq!(geo_code, "region_locked");
    assert_eq!(geo_msg, "该曲目暂无版权或已下架");

    // 平台确实未登录时，鉴权失败准确提示登录；已登录时绝不催促登录。
    let (logged_out_code, logged_out_msg) = classify_unavailable_for_auth("请登录后重试", "酷狗音乐", false);
    assert_eq!(logged_out_code, "login_required");
    assert_eq!(logged_out_msg, "该曲目需登录对应平台播放");

    let (logged_in_code, logged_in_msg) = classify_unavailable_for_auth("请登录后重试", "酷狗音乐", true);
    assert_eq!(logged_in_code, "unavailable");
    assert_eq!(logged_in_msg, "该曲目暂无法播放");
    assert!(!logged_in_msg.contains("登录") && !logged_in_msg.contains("授权") && !logged_in_msg.contains("当前账号"));

    let qq_raw = "QQ 音乐未为当前账号返回可播放的音频，请检查授权与曲目权限";
    assert_eq!(sanitize_unplayable_message_for_auth(qq_raw, "QQ 音乐", true), "该曲目暂无法播放");
    assert_eq!(sanitize_unplayable_message_for_auth(qq_raw, "QQ 音乐", false), "该曲目需登录对应平台播放");

    let (net_code, net_msg) = classify_unavailable_for_auth("request timed out", "汽水音乐", true);
    assert_eq!(net_code, "network_error");
    assert_eq!(net_msg, "音频加载超时或网络异常");

    assert_eq!(classify_unavailable_for_auth("不支持该音质", "咪咕音乐", true).0, "quality_unsupported");
    assert_eq!(classify_unavailable_for_auth("404 resource gone", "Bilibili", true).0, "unavailable");
}
