// 纯插件音频解析、跨插件完整音源匹配、歌词社区回退与实时热搜聚合路由。

use super::media::shuffle_slice;
pub(crate) use super::media_match::{is_suspiciously_short_audio_bytes, score_cross_match_candidate};
use super::{err_resp, ok, BridgeState};
use crate::domain::models::extract_artist_text;
use crate::domain::models::PluginEnableMode;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

#[derive(Deserialize)]
pub(crate) struct PlaybackBody {
    song: Value,
    quality: Option<String>,
}

fn attach_proxy_ticket(st: &BridgeState, audio: &mut Value) {
    let Some(obj) = audio.as_object_mut() else { return };
    let Some(url) = obj.get("url").and_then(|v| v.as_str()).map(|s| s.to_string()) else { return };
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return;
    }
    let mut map: HashMap<String, String> = HashMap::new();
    if let Some(hdrs) = obj.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in hdrs {
            if let Some(s) = v.as_str() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    let ticket = st.proxy_tickets.issue(url, map);
    obj.insert("proxiedUrl".to_string(), Value::String(format!("/api/proxy/audio?ticket={ticket}")));
}

fn is_trial_audio(audio: &Value) -> bool {
    audio.get("isTrial").and_then(|v| v.as_bool()).unwrap_or(false)
}

const SINGLE_AUDIO_TIMEOUT_MS: u64 = 4_500;
const FALLBACK_SEARCH_TIMEOUT_MS: u64 = 2_800;
const FALLBACK_RESOLVE_TIMEOUT_MS: u64 = 3_200;
const AUDIO_HEAD_PROBE_TIMEOUT_MS: u64 = 1_800;
const PLAYBACK_CACHE_TTL_SECS: u64 = 180;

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
    allow_standard_fallback: bool,
    target_duration_ms: i64,
) -> Option<Value> {
    let rt = st.plugin_manager.get_source_runtime(source_id)?;
    if !rt.capabilities.iter().any(|c| c == "playback.audio@1") {
        return None;
    }
    // 多数插件忽略音质参数或服务端自动降级，精简为最多 2~3 级关键档位（请求档 -> lossless -> standard），兼顾 hires->lossless 降级与秒切速度
    let mut tiers = vec![requested.to_string()];
    if allow_standard_fallback {
        if matches!(requested, "jymaster" | "hires") {
            tiers.push("lossless".to_string());
        }
        if requested != "standard" {
            tiers.push("standard".to_string());
        }
    }
    let effective_dur = if target_duration_ms > 0 {
        target_duration_ms
    } else {
        song.get("durationMs").and_then(Value::as_i64).unwrap_or(0)
    };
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
        if let Ok(Ok(mut audio)) = invoked {
            if audio.get("url").and_then(|v| v.as_str()).map(|u| !u.is_empty()).unwrap_or(false) {
                if let Some(obj) = audio.as_object_mut() {
                    obj.entry("quality").or_insert_with(|| Value::String(tier));
                    obj.entry("resolvedBy").or_insert_with(|| Value::String(rt.name.clone()));
                }
                match probe_audio_stream_validity(st, &audio, effective_dur).await {
                    AudioProbeStatus::Unusable => return None,
                    AudioProbeStatus::TrialClip => {
                        if let Some(obj) = audio.as_object_mut() {
                            obj.insert("isTrial".to_string(), Value::Bool(true));
                        }
                        return Some(audio);
                    }
                    AudioProbeStatus::Valid => return Some(audio),
                }
            }
        }
    }
    None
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
            let audio = resolve_from_single_plugin(&st_cl, &cand_id, &hit, &req, false, target_duration_ms).await?;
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

pub(crate) async fn resolve_playback(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<PlaybackBody>,
) -> Response {
    let requested = body.quality.unwrap_or_else(|| "lossless".to_string());
    let source_id = body.song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("");
    let song_id = body.song.get("id").and_then(|v| v.as_str()).unwrap_or("");
    let target_duration_ms = body.song.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    let cache_key = (!source_id.is_empty() && !song_id.is_empty())
        .then(|| format!("playback:{}:{}:{}", source_id.to_ascii_lowercase(), song_id, requested));

    if let Some(key) = cache_key.as_deref() {
        if let Some(mut cached) = st.media_cache.get(key) {
            attach_proxy_ticket(&st, &mut cached);
            return ok(json!({ "audio": cached }));
        }
    }

    // 1. 优先歌曲原来源插件；若仅返回 30s 试听片段则自动并发跨已安装插件匹配原唱完整版
    let primary = resolve_from_single_plugin(&st, source_id, &body.song, &requested, true, target_duration_ms).await;
    if let Some(mut audio) = primary.clone() {
        if !is_trial_audio(&audio) {
            if let Some(key) = cache_key {
                st.media_cache.insert(key, audio.clone(), Duration::from_secs(PLAYBACK_CACHE_TTL_SECS));
            }
            attach_proxy_ticket(&st, &mut audio);
            return ok(json!({ "audio": audio }));
        }
        if let Some(mut full) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, true).await {
            if let Some(key) = cache_key {
                st.media_cache.insert(key, full.clone(), Duration::from_secs(PLAYBACK_CACHE_TTL_SECS));
            }
            attach_proxy_ticket(&st, &mut full);
            return ok(json!({ "audio": full }));
        }
        attach_proxy_ticket(&st, &mut audio);
        return ok(json!({ "audio": audio }));
    }

    if let Some(mut fallback) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, false).await {
        if !is_trial_audio(&fallback) {
            if let Some(key) = cache_key {
                st.media_cache.insert(key, fallback.clone(), Duration::from_secs(PLAYBACK_CACHE_TTL_SECS));
            }
        }
        attach_proxy_ticket(&st, &mut fallback);
        return ok(json!({ "audio": fallback }));
    }

    // 2. 支持 foreignSongs 的跨源换源插件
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
                attach_proxy_ticket(&st, &mut audio);
                return ok(json!({ "audio": audio }));
            }
        }
    }

    // 3. 洛雪自定义音源脚本回退
    if let Some(mut lx_audio) = st.lx_manager.resolve_url(&body.song, &requested).await {
        attach_proxy_ticket(&st, &mut lx_audio);
        return ok(json!({ "audio": lx_audio }));
    }

    err_resp(StatusCode::NOT_FOUND, "未能从已安装的插件或自定义音源解析到可用音频流")
}

#[derive(Deserialize)]
pub(crate) struct LyricsBody {
    song: Value,
    #[serde(rename = "allowCommunityFallback")]
    allow_community_fallback: Option<bool>,
}

async fn fetch_community_lyrics(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let title = song.get("title").and_then(|v| v.as_str())?;
    let artist = extract_artist_text(song);
    let primary_artist = artist.split('/').next().unwrap_or("").trim();
    let mut query = vec![
        ("track_name", title.to_string()),
        ("artist_name", primary_artist.to_string()),
    ];
    if let Some(dur) = song.get("durationMs").and_then(|v| v.as_f64()).filter(|&d| d > 0.0) {
        query.push(("duration", (dur / 1000.0).round().to_string()));
    }
    let res = client
        .get("https://lrclib.net/api/get")
        .query(&query)
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let data: Value = res.json().await.ok()?;
    if data.get("instrumental").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Some(json!({ "instrumental": true, "provider": "LRCLIB" }));
    }
    if let Some(s) = data.get("syncedLyrics").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        return Some(json!({ "lrc": s, "provider": "LRCLIB" }));
    }
    if let Some(p) = data.get("plainLyrics").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        return Some(json!({ "lrc": p, "provider": "LRCLIB" }));
    }
    None
}

pub(crate) async fn resolve_lyrics(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<LyricsBody>,
) -> Response {
    let source_id = body.song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(rt) = st.plugin_manager.get_source_runtime(source_id) {
        if rt.capabilities.iter().any(|c| c == "lyrics@1") {
            if let Ok(mut payload) = st
                .plugin_manager
                .invoke_capability(source_id, "lyrics@1", "getLyrics", &[body.song.clone()])
                .await
            {
                let has_content = payload.get("instrumental").and_then(|v| v.as_bool()).unwrap_or(false)
                    || payload.get("lrc").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false)
                    || payload.get("main").and_then(|m| m.get("text")).and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false);
                if has_content {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.entry("provider").or_insert_with(|| Value::String(rt.name));
                    }
                    return ok(json!({ "lyrics": payload }));
                }
            }
        }
    }

    if body.allow_community_fallback.unwrap_or(true) {
        if let Some(fallback) = fetch_community_lyrics(&st.http_for_overseas(), &body.song).await {
            return ok(json!({ "lyrics": fallback }));
        }
    }
    ok(json!({ "lyrics": null }))
}

#[derive(Deserialize)]
pub(crate) struct HotSearchQuery {
    #[serde(rename = "sourceId")]
    source_id: Option<String>,
}

/// 并发调用已安装插件的 explore@1.getHotKeywords 聚合实时热搜词（带 180s TTL 缓存与 3.5s 单源软超时），每次返回均重新洗牌。
pub(crate) async fn hot_search_keywords(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<HotSearchQuery>,
) -> Response {
    let source_id = q.source_id.unwrap_or_else(|| "aggregate".to_string());
    let norm = source_id.trim().to_ascii_lowercase();
    let cache_key = format!("hot:{}", if norm.is_empty() { "aggregate" } else { &norm });

    if let Some(cached) = st.media_cache.get(&cache_key) {
        if let Some(arr) = cached.as_array() {
            let mut list: Vec<String> = arr.iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
            if !list.is_empty() {
                shuffle_slice(&mut list);
                list.truncate(24);
                return ok(json!({ "sourceId": source_id, "keywords": list }));
            }
        }
    }

    let targets: Vec<_> = st
        .plugin_manager
        .list_sources()
        .into_iter()
        .filter(|s| s.mode == PluginEnableMode::Enabled && s.capabilities.iter().any(|c| c == "explore@1"))
        .filter(|s| norm.is_empty() || norm == "aggregate" || s.id.eq_ignore_ascii_case(&norm))
        .collect();

    let mut handles = Vec::with_capacity(targets.len());
    for src in targets {
        let st_cl = st.clone();
        handles.push(tokio::spawn(async move {
            tokio::time::timeout(
                Duration::from_millis(3_500),
                st_cl
                    .plugin_manager
                    .invoke_capability(&src.id, "explore@1", "getHotKeywords", &[]),
            )
            .await
            .ok()
            .and_then(|r| r.ok())
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
        }));
    }

    let mut seen = HashSet::new();
    let mut merged = Vec::new();
    for h in handles {
        if let Ok(arr) = h.await {
            for item in arr {
                if let Some(raw) = item.as_str() {
                    let cleaned = raw.trim().trim_matches(|c: char| c == '#' || c == '【' || c == '】' || c == '"');
                    if cleaned.is_empty() || cleaned.chars().count() > 16 {
                        continue;
                    }
                    if seen.insert(cleaned.to_lowercase()) {
                        merged.push(cleaned.to_string());
                    }
                }
            }
        }
    }
    if !merged.is_empty() {
        let cache_val = Value::Array(merged.iter().cloned().map(Value::String).collect());
        st.media_cache.insert(cache_key, cache_val, Duration::from_secs(180));
    }
    shuffle_slice(&mut merged);
    merged.truncate(24);
    ok(json!({ "sourceId": source_id, "keywords": merged }))
}
