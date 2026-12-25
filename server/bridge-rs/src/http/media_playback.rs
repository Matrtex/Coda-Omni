// 严格原源音频解析、可选显式跨源匹配、歌词解析与实时热搜聚合路由。

pub(crate) use super::media_match::{is_suspiciously_short_audio_bytes, score_cross_match_candidate};
use super::media_quality::{
    build_platform_quality_tiers, classify_unavailable_error, qualities_from_profile,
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
use std::time::Duration;

#[derive(Deserialize)]
pub(crate) struct PlaybackBody {
    song: Value,
    quality: Option<String>,
    #[serde(default, rename = "allowCrossSourceFallback")]
    allow_cross_source_fallback: bool,
    #[serde(rename = "allowQualityDowngrade")]
    allow_quality_downgrade: Option<bool>,
    #[serde(default, rename = "preferHighestAvailable")]
    prefer_highest_available: bool,
}

fn is_trial_audio(audio: &Value) -> bool {
    audio.get("isTrial").and_then(|v| v.as_bool()).unwrap_or(false)
}

const SINGLE_AUDIO_TIMEOUT_MS: u64 = 4_500;
const FALLBACK_SEARCH_TIMEOUT_MS: u64 = 2_800;
const FALLBACK_RESOLVE_TIMEOUT_MS: u64 = 3_200;
const AUDIO_HEAD_PROBE_TIMEOUT_MS: u64 = 1_800;


enum AudioProbeStatus {
    Valid,
    TrialClip,
    Unusable,
}

/// 轻量 HEAD 校验远端音频流：拦截返回「仅在某平台播放」语音提示（<280KB）或未标注试听的短片段，同时对不支持 HEAD/本地测例保持放行。
async fn probe_audio_stream_validity(
    st: &BridgeState,
    audio: &Value,
    target_duration_ms: i64,
) -> AudioProbeStatus {
    if is_trial_audio(audio) {
        return AudioProbeStatus::TrialClip;
    }
    let Some(url) = audio.get("url").and_then(|v| v.as_str()) else {
        return AudioProbeStatus::Unusable;
    };
    let lower = url.to_ascii_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        return AudioProbeStatus::Valid;
    }
    if lower.contains("://127.0.0.1")
        || lower.contains("://localhost")
        || lower.contains(".example.")
        || lower.contains(".invalid")
        || lower.contains(".m3u8")
        || lower.contains(".mpd")
    {
        return AudioProbeStatus::Valid;
    }
    let client = st.http_for_url(url);
    let mut req = client
        .head(url)
        .header(
            reqwest::header::USER_AGENT,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .timeout(Duration::from_millis(AUDIO_HEAD_PROBE_TIMEOUT_MS));
    if let Some(hdrs) = audio.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in hdrs {
            if let Some(s) = v.as_str() {
                req = req.header(k.as_str(), s);
            }
        }
    }
    let Ok(resp) = req.send().await else {
        return AudioProbeStatus::Valid;
    };
    let code = resp.status().as_u16();
    if matches!(code, 403 | 404 | 410) {
        return AudioProbeStatus::Unusable;
    }
    if code >= 400 {
        return AudioProbeStatus::Valid;
    }
    if let Some(ct) = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()) {
        let ct_low = ct.to_ascii_lowercase();
        if ct_low.contains("mpegurl") || ct_low.contains("dash+xml") {
            return AudioProbeStatus::Valid;
        }
        if ct_low.contains("text/html") || ct_low.contains("application/json") || ct_low.starts_with("text/") {
            return AudioProbeStatus::Unusable;
        }
    }
    let content_len = resp
        .headers()
        .get(reqwest::header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    if content_len > 0 && is_suspiciously_short_audio_bytes(content_len, target_duration_ms) {
        return if content_len < 280_000 {
            AudioProbeStatus::Unusable
        } else {
            AudioProbeStatus::TrialClip
        };
    }
    AudioProbeStatus::Valid
}

async fn resolve_from_single_plugin(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    requested: &str,
    allow_downgrade: bool,
    best_available: bool,
    target_duration_ms: i64,
) -> Result<Value, (&'static str, String)> {
    let Some(rt) = st.plugin_manager.get_source_runtime(source_id) else {
        return Err(("source_not_installed", format!("音源未启用或未安装：{source_id}")));
    };
    if !rt.capabilities.iter().any(|c| c == "playback.audio@1") {
        return Err(("unavailable", format!("{} 未提供音频播放能力", rt.name)));
    }
    let mut tiers = if best_available {
        let vip = st.auth_store.get(source_id).and_then(|s| s.membership)
            .is_some_and(|membership| membership["isVip"] == true);
        let candidates = super::media_quality::preferred_tiers(rt.profile.as_ref(), requested, vip);
        if !vip && candidates.as_ref().is_some_and(Vec::is_empty)
            && super::media_quality::preferred_tiers(rt.profile.as_ref(), requested, true).is_some_and(|v| !v.is_empty()) {
            return Err(("vip_required", format!("{} 当前可选音质需要平台会员", rt.name)));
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
    let effective_dur = if target_duration_ms > 0 {
        target_duration_ms
    } else {
        song.get("durationMs").and_then(Value::as_i64).unwrap_or(0)
    };
    let mut last_err: Option<String> = None;
    let mut denied = None;
    let mut trial = None;
    for (idx, tier) in tiers.into_iter().enumerate() {
        let timeout_ms = if idx == 0 { SINGLE_AUDIO_TIMEOUT_MS } else { FALLBACK_RESOLVE_TIMEOUT_MS };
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
                if audio.get("unavailable").and_then(Value::as_bool) == Some(true) {
                    let raw = audio
                        .get("reason")
                        .and_then(Value::as_str)
                        .or_else(|| audio.get("message").and_then(Value::as_str))
                        .unwrap_or("unavailable");
                    let (code, default_msg) = classify_unavailable_error(raw, &rt.name);
                    let msg = audio
                        .get("message")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(str::to_string)
                        .unwrap_or(default_msg);
                    if best_available && matches!(code, "vip_required" | "quality_unsupported" | "login_required" | "unavailable") {
                        denied = Some((code, msg));
                        continue;
                    }
                    return Err((code, msg));
                }
                if audio.get("url").and_then(Value::as_str).map(|u| !u.is_empty()).unwrap_or(false) {
                    if let Some(obj) = audio.as_object_mut() {
                        obj.entry("quality").or_insert_with(|| Value::String(tier));
                        obj.entry("resolvedBy").or_insert_with(|| Value::String(rt.name.clone()));
                    }
                    match probe_audio_stream_validity(st, &audio, effective_dur).await {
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
                                continue;
                            }
                            return Ok(audio);
                        }
                        AudioProbeStatus::Valid => return Ok(audio),
                    }
                }
            }
            Ok(Err(e)) => {
                if best_available {
                    let (code, msg) = classify_unavailable_error(&e, &rt.name);
                    if matches!(code, "drm_protected" | "copyright_restricted" | "region_locked") {
                        return Err((code, msg));
                    }
                }
                last_err = Some(e);
            }
            Err(_) => {
                last_err = Some("timeout".to_string());
            }
        }
    }
    if let Some(preview) = trial {
        return Ok(preview);
    }
    if let Some(error) = denied {
        return Err(error);
    }
    Err(classify_unavailable_error(last_err.as_deref().unwrap_or(""), &rt.name))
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
    require_full_only: bool,
    target_duration_ms: i64,
) -> (Option<Value>, Option<Value>) {
    let mut join_set = tokio::task::JoinSet::new();
    for (score, cand_id, cand_name, hit) in batch {
        let st_cl = st.clone();
        let req = requested.to_string();
        join_set.spawn(async move {
            let audio = resolve_from_single_plugin(&st_cl, &cand_id, &hit, &req, false, false, target_duration_ms).await.ok()?;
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
        let (full, trial) =
            resolve_ranked_batch(st, official_primary, requested, require_full_only, target_duration_ms).await;
        if full.is_some() {
            return full;
        }
        if trial_fallback.is_none() {
            trial_fallback = trial;
        }
    }
    if !official_secondary.is_empty() {
        let (full, trial) =
            resolve_ranked_batch(st, official_secondary, requested, require_full_only, target_duration_ms).await;
        if full.is_some() {
            return full;
        }
        if trial_fallback.is_none() {
            trial_fallback = trial;
        }
    }
    if !ugc_hits.is_empty() {
        ugc_hits.sort_by(|a, b| b.0.cmp(&a.0));
        ugc_hits.truncate(2);
        let (full, trial) =
            resolve_ranked_batch(st, ugc_hits, requested, require_full_only, target_duration_ms).await;
        if full.is_some() {
            return full;
        }
        if trial_fallback.is_none() {
            trial_fallback = trial;
        }
    }
    trial_fallback
}

fn unavailable_resp(
    source_id: &str,
    source_name: &str,
    reason: &str,
    message: String,
    qualities: &[Value],
) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "status": "unavailable",
            "reason": reason,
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
    let best_available = body.prefer_highest_available && body.allow_quality_downgrade.unwrap_or(true);
    let requested = body.quality.unwrap_or_else(|| if best_available { String::new() } else { "lossless".to_string() });
    let allow_cross = body.allow_cross_source_fallback;
    let allow_downgrade = body.allow_quality_downgrade.unwrap_or(true);
    let source_id = body.song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("");
    let song_id = body.song.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let target_duration_ms = body.song.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    let rt = st.plugin_manager.get_source_runtime(source_id);
    let source_name = rt.as_ref().map(|r| r.name.clone()).unwrap_or_else(|| source_id.to_string());
    let available_qualities = qualities_from_profile(rt.as_ref().and_then(|r| r.profile.as_ref()));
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
    let primary = resolve_from_single_plugin(&st, source_id, &body.song, &requested, allow_downgrade, best_available, target_duration_ms).await;
    match primary {
        Ok(audio) => {
            if !is_trial_audio(&audio) {
                return session.respond(audio, session.primary.clone(), cache_key);
            }
            if allow_cross {
                if let Some(full) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, true).await {
                    return session.matched(full, cache_key);
                }
            }
            return session.respond(audio, session.primary.clone(), None);
        }
        Err((reason, message)) if !allow_cross => {
            if rt.is_none() {
                if let Some(lx_audio) = st.lx_manager.resolve_url(&body.song, &requested).await {
                    return session.respond(lx_audio, session.primary.clone(), None);
                }
            }
            return unavailable_resp(source_id, &source_name, reason, message, &available_qualities);
        }
        Err(_) => {}
    }

    // 2. 仅当调用方显式开启 allowCrossSourceFallback 时，才尝试跨插件原唱匹配与自定义音源
    if let Some(fallback) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, false).await {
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

    if let Some(lx_audio) = st.lx_manager.resolve_url(&body.song, &requested).await {
        return session.respond(lx_audio, session.primary.clone(), None);
    }

    unavailable_resp(
        source_id,
        &source_name,
        "unavailable",
        format!("{source_name} 暂无法解析该曲目的可用音频流"),
        &available_qualities,
    )
}
