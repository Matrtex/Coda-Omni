// 严格原源音频解析、可选显式跨源匹配、歌词解析与实时热搜聚合路由。

pub(crate) use super::media_match::{is_suspiciously_short_audio_bytes, score_cross_match_candidate};
use super::media_quality::{
    build_platform_quality_tiers, classify_unavailable_for_auth, qualities_from_profile,
    sanitize_unplayable_message, sanitize_unplayable_message_for_auth,
};
use super::BridgeState;
use crate::domain::models::{extract_artist_text, PluginEnableMode};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use super::playback_session::PlaybackSession;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Deserialize)]
pub(crate) struct PlaybackBody {
    song: Value,
    quality: Option<String>,
    #[serde(default, rename = "allowCrossSourceFallback")]
    allow_cross_source_fallback: bool,
    #[serde(default, rename = "allowLxFallback")]
    allow_lx_fallback: bool,
    #[serde(rename = "allowQualityDowngrade")]
    allow_quality_downgrade: Option<bool>,
    #[serde(rename = "preferHighestAvailable")]
    prefer_highest_available: Option<bool>,
}

pub(super) fn is_trial_audio(audio: &Value) -> bool {
    audio["isTrial"] == true || audio["isPreview"] == true
}

const SINGLE_AUDIO_TIMEOUT_MS: u64 = 4_500;
const OVERSEAS_AUDIO_TIMEOUT_MS: u64 = 8_500;
const FALLBACK_SEARCH_TIMEOUT_MS: u64 = 2_800;
const FALLBACK_RESOLVE_TIMEOUT_MS: u64 = 3_000;
const OVERSEAS_FALLBACK_RESOLVE_TIMEOUT_MS: u64 = 5_500;
const AUDIO_HEAD_PROBE_TIMEOUT_MS: u64 = 1_200;
const OVERSEAS_HEAD_PROBE_TIMEOUT_MS: u64 = 2_200;
const MAX_TIERS_PER_PLAYBACK: usize = 4;

enum AudioProbeStatus {
    Valid,
    TrialClip,
    Unusable,
}

fn classify_probe_headers(headers: &reqwest::header::HeaderMap, target_duration_ms: i64) -> AudioProbeStatus {
    if let Some(ct) = headers.get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) {
        let ct_low = ct.to_ascii_lowercase();
        if ct_low.contains("mpegurl") || ct_low.contains("dash+xml") {
            return AudioProbeStatus::Valid;
        }
        if ct_low.contains("text/html") || ct_low.contains("application/json") || ct_low.starts_with("text/") {
            return AudioProbeStatus::Unusable;
        }
    }
    let content_len = headers.get(reqwest::header::CONTENT_RANGE).and_then(|v| v.to_str().ok())
        .and_then(|s| s.rsplit('/').next()).and_then(|s| s.trim().parse::<u64>().ok()).filter(|&n| n > 0)
        .or_else(|| headers.get(reqwest::header::CONTENT_LENGTH).and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u64>().ok()))
        .unwrap_or(0);
    if content_len > 0 && is_suspiciously_short_audio_bytes(content_len, target_duration_ms) {
        return if content_len < 280_000 { AudioProbeStatus::Unusable } else { AudioProbeStatus::TrialClip };
    }
    AudioProbeStatus::Valid
}

/// 轻量校验音频流：校验受控本地 Blob 归属、海外代理与声明 127.0.0.1 的受控本机流，并在 HEAD 返回 403/405 时改用 Range 0-1 探测。
async fn probe_audio_stream_validity(
    st: &BridgeState, audio: &Value, target_duration_ms: i64, plugin_id: &str, overseas: bool, allow_loopback: bool,
) -> AudioProbeStatus {
    if is_trial_audio(audio) { return AudioProbeStatus::TrialClip; }
    let Some(url) = audio.get("url").and_then(|v| v.as_str()) else { return AudioProbeStatus::Unusable; };
    if let Some(valid) = st.media_blobs.check_blob_url(plugin_id, url) {
        return if valid { AudioProbeStatus::Valid } else { AudioProbeStatus::Unusable };
    }
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") { return AudioProbeStatus::Valid; }
    if !crate::runtime::cookie_jar::is_safe_plugin_audio_url(url, allow_loopback) {
        return AudioProbeStatus::Unusable;
    }
    if lower.contains(".example.")
        || lower.contains(".invalid")
        || lower.contains(".m3u8")
        || lower.contains(".mpd")
    {
        return AudioProbeStatus::Valid;
    }
    let client = st.network.client_for_plugin(overseas, url);
    let timeout = Duration::from_millis(if overseas { OVERSEAS_HEAD_PROBE_TIMEOUT_MS } else { AUDIO_HEAD_PROBE_TIMEOUT_MS });
    let apply_headers = |mut req: reqwest::RequestBuilder| {
        req = req
            .header(reqwest::header::USER_AGENT, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
            .timeout(timeout);
        if let Some(hdrs) = audio.get("headers").and_then(|v| v.as_object()) {
            for (k, v) in hdrs {
                if let Some(s) = v.as_str() {
                    req = req.header(k.as_str(), s);
                }
            }
        }
        req
    };
    let Ok(resp) = apply_headers(client.head(url)).send().await else { return AudioProbeStatus::Valid; };
    let code = resp.status().as_u16();
    if matches!(code, 404 | 410) {
        return AudioProbeStatus::Unusable;
    }
    if matches!(code, 403 | 405) {
        let Ok(range_resp) = apply_headers(client.get(url)).header(reqwest::header::RANGE, "bytes=0-1").send().await else {
            return AudioProbeStatus::Valid;
        };
        let rcode = range_resp.status().as_u16();
        if matches!(rcode, 403 | 404 | 410) {
            return AudioProbeStatus::Unusable;
        }
        return if rcode >= 400 { AudioProbeStatus::Valid } else { classify_probe_headers(range_resp.headers(), target_duration_ms) };
    }
    if code >= 400 { AudioProbeStatus::Valid } else { classify_probe_headers(resp.headers(), target_duration_ms) }
}

fn bound_quality_tiers(mut tiers: Vec<String>) -> Vec<String> {
    if tiers.len() > MAX_TIERS_PER_PLAYBACK {
        let last = tiers.pop();
        tiers.truncate(MAX_TIERS_PER_PLAYBACK - 1);
        if let Some(tail) = last.filter(|t| !tiers.contains(t)) {
            tiers.push(tail);
        }
    }
    tiers
}

async fn resolve_from_single_plugin(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    requested: &str,
    allow_downgrade: bool,
    best_available: bool,
    target_duration_ms: i64,
    allow_lx: bool,
) -> Result<Value, (&'static str, String)> {
    let Some(rt) = st.plugin_manager.get_source_runtime(source_id) else {
        return Err(("source_not_installed", format!("音源未启用或未安装：{source_id}")));
    };
    if !rt.capabilities.iter().any(|c| c == "playback.audio@1") {
        return Err(("unavailable", format!("{} 未提供音频播放能力", rt.name)));
    }
    let logged_in = st.auth_store.get(source_id).is_some();
    let mut tiers = if best_available {
        let vip = st.auth_store.get(source_id).and_then(|s| s.membership)
            .is_some_and(|membership| membership["isVip"] == true);
        let dyn_profile = super::media_quality::resolve_best_available_profile(
            st, source_id, song, requested, rt.profile.as_ref(),
        ).await;
        let eff_profile = dyn_profile.as_ref().or(rt.profile.as_ref());
        let candidates = super::media_quality::preferred_tiers(eff_profile, requested, vip);
        if !vip && candidates.as_ref().is_some_and(Vec::is_empty)
            && super::media_quality::preferred_tiers(eff_profile, requested, true).is_some_and(|v| !v.is_empty()) {
            return Err(("vip_required", "该曲目需平台 VIP 权限".to_string()));
        }
        candidates.unwrap_or_else(|| build_platform_quality_tiers(None, requested, true))
    } else {
        build_platform_quality_tiers(rt.profile.as_ref(), requested, allow_downgrade)
    };
    // 单曲可以声明平台静态目录之外的专属档位，显式切换时按单曲结果校验。
    if tiers.is_empty() && !allow_downgrade {
        let payload = super::media_quality::resolve_track_qualities_payload(st, source_id, song).await;
        if payload["supportsQualitySwitch"] == true && payload["qualities"].as_array().is_some_and(|options| {
            options.iter().any(|q| q["id"] == requested && q["available"] != false && q["selectable"] != false)
        }) {
            tiers.push(requested.to_owned());
        }
    }
    if tiers.is_empty() {
        return Err(("quality_unsupported", format!("{} 当前曲目不支持所选音质", rt.name)));
    }
    if best_available { tiers = bound_quality_tiers(tiers); }
    let effective_dur = if target_duration_ms > 0 { target_duration_ms } else { song.get("durationMs").and_then(Value::as_i64).unwrap_or(0) };
    let started = Instant::now();
    let declared_ms = rt.profile.as_ref().and_then(|p| p.pointer("/playback/resolveTimeoutMs")).and_then(Value::as_u64).filter(|&v| v > 0).map(|v| v.clamp(8_500, 60_000));
    let first_timeout_ms = declared_ms.unwrap_or(if rt.overseas { OVERSEAS_AUDIO_TIMEOUT_MS } else { SINGLE_AUDIO_TIMEOUT_MS });
    let next_timeout_ms = declared_ms.unwrap_or(if rt.overseas { OVERSEAS_FALLBACK_RESOLVE_TIMEOUT_MS } else { FALLBACK_RESOLVE_TIMEOUT_MS });
    let total_budget = Duration::from_millis(declared_ms.map(|v| v.max(15_000)).unwrap_or(if rt.overseas { 15_000 } else { 8_500 }));
    let mut last_err: Option<String> = None;
    let mut denied = None;
    let mut trial = None;
    let mut trial_retried = false;
    let mut unavailable_retried = false;
    let mut consecutive_timeouts = 0u8;
    let total_tiers = tiers.len();
    for (idx, tier) in tiers.into_iter().enumerate() {
        let elapsed = started.elapsed();
        if idx > 0 && elapsed >= total_budget {
            break;
        }
        let base_timeout_ms = if idx == 0 { first_timeout_ms } else { next_timeout_ms };
        let timeout_ms = if idx == 0 {
            base_timeout_ms
        } else {
            let remaining_ms = total_budget.saturating_sub(elapsed).as_millis() as u64;
            base_timeout_ms.min(remaining_ms.max(1))
        };
        let invoked = tokio::time::timeout(
            Duration::from_millis(timeout_ms),
            st.plugin_manager.invoke_capability(
                source_id,
                "playback.audio@1",
                "getAudioSource",
                &[song.clone(), Value::String(tier.clone())],
            ),
        )
        .await;
        match invoked {
            Ok(Ok(mut audio)) => {
                consecutive_timeouts = 0;
                if audio.get("unavailable").and_then(Value::as_bool) == Some(true) {
                    let raw = audio
                        .get("reason")
                        .and_then(Value::as_str)
                        .or_else(|| audio.get("message").and_then(Value::as_str))
                        .unwrap_or("unavailable");
                    let (code, default_msg) = classify_unavailable_for_auth(raw, &rt.name, logged_in);
                    if allow_lx && code == "unavailable" {
                        if let Some(error) = super::playback_session::restriction(raw, &audio, &rt.name, logged_in) { return Err(error); }
                    }
                    let msg = if matches!(code, "vip_required" | "copyright_restricted" | "region_locked" | "login_required" | "network_error" | "drm_protected") {
                        default_msg
                    } else {
                        audio
                            .get("message")
                            .and_then(Value::as_str)
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| sanitize_unplayable_message_for_auth(s, &rt.name, logged_in))
                            .unwrap_or(default_msg)
                    };
                    if best_available && matches!(code, "vip_required" | "quality_unsupported") {
                        denied = Some((code, msg));
                        continue;
                    }
                    if best_available && code == "unavailable" && !unavailable_retried && idx + 1 < total_tiers {
                        unavailable_retried = true;
                        denied = Some((code, msg));
                        continue;
                    }
                    return Err((code, msg));
                }
                if audio.get("url").and_then(Value::as_str).map(|u| !u.is_empty()).unwrap_or(false) {
                    if let Some(obj) = audio.as_object_mut() {
                        let missing_or_same_case = obj
                            .get("quality")
                            .and_then(Value::as_str)
                            .map_or(true, |q| q.trim().is_empty() || q.trim().eq_ignore_ascii_case(&tier));
                        if missing_or_same_case {
                            obj.insert("quality".to_string(), Value::String(tier));
                        }
                        obj.entry("resolvedBy").or_insert_with(|| Value::String(rt.name.clone()));
                    }
                    match probe_audio_stream_validity(st, &audio, effective_dur, &rt.plugin_id, rt.overseas, rt.allow_loopback_stream).await {
                        AudioProbeStatus::Unusable if best_available => continue,
                        AudioProbeStatus::Unusable => {
                            return Err(("unavailable", format!("{} 返回的音频流无效或受版权限制", rt.name)));
                        }
                        AudioProbeStatus::TrialClip => {
                            if let Some(obj) = audio.as_object_mut() {
                                obj.insert("isTrial".to_string(), Value::Bool(true));
                            }
                            if best_available {
                                trial.get_or_insert(audio);
                                if trial_retried {
                                    break;
                                }
                                trial_retried = true;
                                continue;
                            }
                            return Ok(audio);
                        }
                        AudioProbeStatus::Valid => return Ok(audio),
                    }
                }
            }
            Ok(Err(e)) => {
                consecutive_timeouts = 0;
                if allow_lx && logged_in && super::media_quality::is_account_or_auth_nag(&e) {
                    return Err(("auth_unavailable", "该曲目暂无法播放".into()));
                }
                if best_available {
                    let (code, msg) = classify_unavailable_for_auth(&e, &rt.name, logged_in);
                    if matches!(
                        code,
                        "drm_protected" | "copyright_restricted" | "region_locked" | "login_required"
                    ) {
                        return Err((code, msg));
                    }
                }
                last_err = Some(e);
            }
            Err(_) => {
                last_err = Some("timeout".to_string());
                consecutive_timeouts += 1;
                if consecutive_timeouts >= 2 {
                    break;
                }
            }
        }
    }
    if let Some(preview) = trial {
        return Ok(preview);
    }
    if let Some(error) = denied {
        return Err(error);
    }
    Err(classify_unavailable_for_auth(last_err.as_deref().unwrap_or(""), &rt.name, logged_in))
}

fn decorate_matched_audio(audio: &mut Value, cand_id: &str, cand_name: &str, hit: &Value) {
    if let Some(obj) = audio.as_object_mut() {
        let base = obj.get("resolvedBy").and_then(|v| v.as_str()).unwrap_or(cand_name).to_string();
        obj.insert("resolvedBy".to_string(), Value::String(format!("{base} · 完整版")));
        obj.insert("matchedSourceId".to_string(), Value::String(cand_id.to_string()));
        if let Some(mt) = hit.get("title").and_then(Value::as_str) {
            obj.insert("matchedTitle".to_string(), Value::String(mt.to_string()));
        }
        obj.insert("matchedArtist".to_string(), Value::String(extract_artist_text(hit)));
    }
}

async fn resolve_ranked_batch(
    st: &Arc<BridgeState>,
    batch: Vec<(i32, String, String, Value)>,
    requested: &str,
    allow_downgrade: bool,
    require_full_only: bool,
    target_duration_ms: i64,
) -> (Option<Value>, Option<Value>) {
    let mut join_set = tokio::task::JoinSet::new();
    for (score, cand_id, cand_name, hit) in batch {
        let st_cl = st.clone();
        let req = requested.to_string();
        join_set.spawn(async move {
            let audio = resolve_from_single_plugin(&st_cl, &cand_id, &hit, &req, allow_downgrade, false, target_duration_ms, false).await.ok()?;
            Some((score, cand_id, cand_name, hit, audio))
        });
    }
    let mut best_full: Option<(i32, Value)> = None;
    let mut trial_fallback: Option<Value> = None;
    while let Some(res) = join_set.join_next().await {
        let Ok(Some((score, cand_id, cand_name, hit, mut audio))) = res else { continue };
        if !is_trial_audio(&audio) {
            decorate_matched_audio(&mut audio, &cand_id, &cand_name, &hit);
            if score >= 240 {
                join_set.abort_all();
                return (Some(audio), trial_fallback);
            }
            if best_full.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best_full = Some((score, audio));
            }
        } else if !require_full_only && trial_fallback.is_none() {
            if let Some(obj) = audio.as_object_mut() {
                obj.insert("matchedSourceId".to_owned(), Value::String(cand_id));
            }
            trial_fallback = Some(audio);
        }
    }
    (best_full.map(|(_, a)| a), trial_fallback)
}

async fn cross_match_plugins_audio(
    st: &Arc<BridgeState>,
    exclude_source_id: &str,
    song: &Value,
    requested: &str,
    allow_downgrade: bool,
    require_full_only: bool,
) -> Option<Value> {
    let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let artist = extract_artist_text(song);
    let primary_artist = artist.split('/').next().unwrap_or("").trim();
    let keyword = if primary_artist.is_empty() || primary_artist == "未知歌手" {
        title.to_string()
    } else {
        format!("{title} {primary_artist}")
    };

    // 全部候选插件并发检索（单源 2.8s 超时），把原本 6 源串行 5~10s 缩短至单次并发 RTT
    let mut search_set = tokio::task::JoinSet::new();
    for cand in st.plugin_manager.list_sources() {
        if cand.id == exclude_source_id || cand.mode != PluginEnableMode::Enabled {
            continue;
        }
        if !cand.capabilities.iter().any(|c| c == "search@1")
            || !cand.capabilities.iter().any(|c| c == "playback.audio@1")
        {
            continue;
        }
        let st_cl = st.clone();
        let cid = cand.id;
        let cname = cand.name;
        let kw = keyword.clone();
        let target = song.clone();
        search_set.spawn(async move {
            let page = tokio::time::timeout(
                Duration::from_millis(FALLBACK_SEARCH_TIMEOUT_MS),
                st_cl.plugin_manager.invoke_capability(
                    &cid,
                    "search@1",
                    "searchSongs",
                    &[Value::String(kw), Value::from(6), Value::from(0)],
                ),
            )
            .await
            .ok()?
            .ok()?;
            let hits = page.get("items").and_then(|v| v.as_array())?;
            let mut per_source: Vec<(i32, String, String, Value)> = hits
                .iter()
                .take(6)
                .filter_map(|hit| {
                    score_cross_match_candidate(&target, &cid, hit, true)
                        .map(|score| (score, cid.clone(), cname.clone(), hit.clone()))
                })
                .collect();
            per_source.sort_by(|a, b| b.0.cmp(&a.0));
            per_source.truncate(2);
            Some(per_source)
        });
    }

    let mut official_primary = Vec::new();
    let mut official_secondary = Vec::new();
    let mut ugc_hits = Vec::new();
    while let Some(res) = search_set.join_next().await {
        let Ok(Some(mut list)) = res else { continue };
        if list.is_empty() {
            continue;
        }
        if list[0].0 >= 200 {
            official_primary.push(list.remove(0));
            if !list.is_empty() {
                official_secondary.push(list.remove(0));
            }
        } else {
            ugc_hits.extend(list);
        }
    }

    let target_duration_ms = song.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    // 优先并发抢答所有正版音乐平台最优候选，绝不让 UGC 抢在正版原唱之前
    let mut trial_fallback: Option<Value> = None;
    if !official_primary.is_empty() {
        let (full, trial) = resolve_ranked_batch(st, official_primary, requested, allow_downgrade, require_full_only, target_duration_ms).await;
        if full.is_some() { return full; }
        trial_fallback = trial_fallback.or(trial);
    }
    if !official_secondary.is_empty() {
        let (full, trial) = resolve_ranked_batch(st, official_secondary, requested, allow_downgrade, require_full_only, target_duration_ms).await;
        if full.is_some() { return full; }
        trial_fallback = trial_fallback.or(trial);
    }
    if !ugc_hits.is_empty() {
        ugc_hits.sort_by(|a, b| b.0.cmp(&a.0));
        ugc_hits.truncate(2);
        let (full, trial) = resolve_ranked_batch(st, ugc_hits, requested, allow_downgrade, require_full_only, target_duration_ms).await;
        if full.is_some() { return full; }
        trial_fallback = trial_fallback.or(trial);
    }
    trial_fallback
}

fn unavailable_resp(
    source_id: &str,
    source_name: &str,
    reason: &str,
    message: String,
    logged_in: bool,
    qualities: &[Value],
) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "status": "unavailable",
            "reason": reason,
            "loggedIn": logged_in,
            "error": message,
            "message": message,
            "sourceId": source_id,
            "sourceName": source_name,
            "availableQualities": qualities,
        })),
    )
        .into_response()
}

pub(crate) async fn resolve_playback(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<PlaybackBody>,
) -> Response {
    let allow_downgrade = body.allow_quality_downgrade.unwrap_or(true);
    let prefer_highest = body.prefer_highest_available.unwrap_or(body.quality.is_none());
    let best_available = prefer_highest && allow_downgrade;
    let requested = body.quality.unwrap_or_else(|| if best_available { String::new() } else { "lossless".to_string() });
    let source_id = body.song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("");
    let song_id = body.song.get("id").and_then(|v| {
        v.as_str().map(str::to_owned).or_else(|| v.as_i64().map(|n| n.to_string())).or_else(|| v.as_u64().map(|n| n.to_string()))
    }).unwrap_or_default();
    let target_duration_ms = body.song.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    let rt = st.plugin_manager.get_source_runtime(source_id);
    let source_name = rt.as_ref().map(|r| r.name.clone()).unwrap_or_else(|| source_id.to_string());
    let profile = rt.as_ref().and_then(|r| r.profile.as_ref());
    let (allow_cross, allow_lx) = super::media_quality::fallback_policy(profile, body.allow_cross_source_fallback, body.allow_lx_fallback);
    let available_qualities = qualities_from_profile(profile);
    let session = PlaybackSession::new(&st, source_id, &source_name, &available_qualities, allow_cross);
    let mode_tag = match (allow_cross, allow_downgrade) {
        (true, true) => "cross",
        (true, false) => "cross_exact",
        (false, true) => "strict",
        (false, false) => "exact",
    };
    let vip = best_available && st.auth_store.get(source_id).and_then(|s| s.membership)
        .is_some_and(|m| m["isVip"] == true);
    let cache_key = (!source_id.is_empty() && !song_id.is_empty())
        .then(|| json!(["playback", mode_tag, source_id, song_id, requested, best_available, vip]).to_string());

    if let Some((cached, grant)) = cache_key.as_deref().and_then(|key| st.media_cache.get_scoped(key)) {
        return session.respond(cached, grant, None);
    }

    // 1. 严格优先歌曲原来源插件：默认绝不跨平台或切 UGC 翻唱，避免曲目信息与音源错位
    let primary = resolve_from_single_plugin(&st, source_id, &body.song, &requested, allow_downgrade, best_available, target_duration_ms, allow_lx).await;
    let primary_err = match primary {
        Ok(audio) => {
            if !is_trial_audio(&audio) {
                return session.respond(audio, session.primary.clone(), cache_key);
            }
            if allow_cross {
                if let Some(full) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, allow_downgrade, true).await {
                    return session.matched(full, cache_key);
                }
            }
            return session.respond(audio, session.primary.clone(), None);
        }
        Err((reason, message)) if !allow_cross => {
            if !session.primary.current() {
                return super::err_resp(StatusCode::CONFLICT, "平台状态已变化，请重新解析");
            }
            if rt.is_none() || (allow_lx && matches!(reason, "unavailable" | "network_error" | "quality_unsupported")) {
                if let Some(response) = session.lx(&body.song, &requested, allow_downgrade).await { return response; }
            }
            return unavailable_resp(source_id, &source_name, reason, message, st.auth_store.get(source_id).is_some(), &available_qualities);
        }
        Err(err) => Some(err),
    };

    // 2. 仅当调用方显式开启 allowCrossSourceFallback 时，才尝试跨插件原唱匹配与自定义音源
    if let Some(fallback) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, allow_downgrade, false).await {
        return session.matched(fallback, cache_key);
    }

    for src in st.plugin_manager.list_foreign_playback_sources(source_id) {
        let artists_vec: Vec<Value> = extract_artist_text(&body.song).split(" / ").map(|s| Value::String(s.to_string())).collect();
        let album_str = body.song.get("album").and_then(|a| a.as_str().or_else(|| a.get("name").and_then(|n| n.as_str()))).unwrap_or("");
        let foreign_song = json!({
            "source": source_id,
            "id": body.song.get("id").cloned().unwrap_or(Value::Null),
            "data": body.song.get("data").cloned().unwrap_or(Value::Null),
            "title": body.song.get("title").cloned().unwrap_or(Value::String(String::new())),
            "artists": artists_vec,
            "album": album_str,
            "durationMs": body.song.get("durationMs").cloned().unwrap_or(Value::from(0)),
        });
        if let Ok(mut audio) = st
            .plugin_manager
            .invoke_capability(&src.source_id, "playback.audio@1", "getAudioSource", &[foreign_song, Value::String(requested.clone())])
            .await
        {
            if audio.get("url").and_then(|v| v.as_str()).map(|u| !u.is_empty()).unwrap_or(false) {
                if let Some(obj) = audio.as_object_mut() {
                    obj.insert("resolvedBy".to_string(), Value::String(src.name));
                }
                return session.foreign(audio, &src.source_id, None);
            }
        }
    }

    if let Some(response) = session.lx(&body.song, &requested, allow_downgrade).await {
        return response;
    }

    if !session.primary.current() {
        return super::err_resp(StatusCode::CONFLICT, "平台状态已变化，请重新解析");
    }
    let (reason, message) = primary_err.unwrap_or_else(|| {
        ("unavailable", sanitize_unplayable_message("", &source_name))
    });
    unavailable_resp(source_id, &source_name, reason, message, st.auth_store.get(source_id).is_some(), &available_qualities)
}
