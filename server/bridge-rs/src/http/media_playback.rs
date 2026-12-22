// 纯插件音频解析、跨插件完整音源匹配、歌词社区回退与实时热搜聚合路由。

use super::media::shuffle_slice;
use super::{err_resp, ok, BridgeState};
use crate::domain::models::{extract_artist_text, PluginEnableMode, QUALITY_ORDER};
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

async fn resolve_from_single_plugin(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    requested: &str,
) -> Option<Value> {
    let rt = st.plugin_manager.get_source_runtime(source_id)?;
    if !rt.capabilities.iter().any(|c| c == "playback.audio@1") {
        return None;
    }
    let idx = QUALITY_ORDER.iter().position(|&q| q == requested).unwrap_or(3);
    let mut tiers: Vec<String> = vec![requested.to_string()];
    for &lower in QUALITY_ORDER[..idx].iter().rev() {
        if lower != requested {
            tiers.push(lower.to_string());
        }
    }
    for tier in tiers {
        if let Ok(mut audio) = st
            .plugin_manager
            .invoke_capability(source_id, "playback.audio@1", "getAudioSource", &[song.clone(), Value::String(tier.clone())])
            .await
        {
            if audio.get("url").and_then(|v| v.as_str()).map(|u| !u.is_empty()).unwrap_or(false) {
                if let Some(obj) = audio.as_object_mut() {
                    obj.entry("quality").or_insert_with(|| Value::String(tier));
                    obj.entry("resolvedBy").or_insert_with(|| Value::String(rt.name.clone()));
                }
                return Some(audio);
            }
        }
    }
    None
}

const COVER_MARKERS: &[&str] = &[
    "原唱", "翻唱", "cover", "伴奏", "纯音乐", "钢琴版", "吉他版", "dj", "remix",
    "加速", "降调", "教学", "弹唱", "铃声", "片段", "合集", "串烧", "翻弹", "翻奏",
    "reaction", "卡拉ok", "karaoke", "demo", "bgm",
];
const LIVE_MARKERS: &[&str] = &["live", "现场", "演唱会", "音乐会", "巡演", "unplugged"];

fn normalize_match_text(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn strip_title_suffix(raw: &str) -> &str {
    let trimmed = raw.trim();
    for sep in ['(', '（', '[', '【', '|', '｜'] {
        if let Some(idx) = trimmed.find(sep) {
            let head = trimmed[..idx].trim();
            if !head.is_empty() {
                return head;
            }
        }
    }
    trimmed
}

fn parse_artist_tokens(song: &Value) -> Vec<String> {
    extract_artist_text(song)
        .split(['/', '、', ',', '&'])
        .map(normalize_match_text)
        .filter(|s| !s.is_empty() && s != "未知歌手")
        .collect()
}

/// 严格校验跨平台候选曲目与原曲的匹配度，过滤翻唱/原唱标注/伴奏/Live/串烧与不同歌手错配，返回可信度分值。
pub(crate) fn score_cross_match_candidate(
    target_song: &Value,
    cand_source_id: &str,
    hit: &Value,
    allow_ugc: bool,
) -> Option<i32> {
    let t_title_raw = target_song.get("title").and_then(Value::as_str).unwrap_or("").trim();
    let h_title_raw = hit.get("title").and_then(Value::as_str).unwrap_or("").trim();
    if t_title_raw.is_empty() || h_title_raw.is_empty() {
        return None;
    }

    let t_lower = t_title_raw.to_lowercase();
    let h_lower = h_title_raw.to_lowercase();
    for &marker in COVER_MARKERS {
        if h_lower.contains(marker) && !t_lower.contains(marker) {
            return None;
        }
    }
    for &marker in LIVE_MARKERS {
        if h_lower.contains(marker) && !t_lower.contains(marker) {
            return None;
        }
    }
    if h_lower.contains('+') && !t_lower.contains('+') {
        return None;
    }

    let t_dur = target_song.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    let h_dur = hit.get("durationMs").and_then(Value::as_i64).unwrap_or(0);
    if h_dur > 0 && (h_dur < 60_000 || h_dur > 600_000) {
        return None;
    }
    if t_dur > 30_000 && h_dur > 0 && (h_dur - t_dur).abs() > 25_000 {
        return None;
    }

    let t_base = normalize_match_text(strip_title_suffix(t_title_raw));
    let h_base = normalize_match_text(strip_title_suffix(h_title_raw));
    let h_full = normalize_match_text(h_title_raw);
    if t_base.is_empty() || h_full.is_empty() {
        return None;
    }
    let t_artists = parse_artist_tokens(target_song);
    let h_artists = parse_artist_tokens(hit);
    let is_ugc = cand_source_id.eq_ignore_ascii_case("bilibili");

    let mut score = if is_ugc {
        if !allow_ugc {
            return None;
        }
        if !h_full.contains(&t_base) {
            return None;
        }
        if let Some(primary) = t_artists.first() {
            if !h_full.contains(primary) {
                return None;
            }
        }
        if t_dur > 30_000 && h_dur > 0 && (h_dur - t_dur).abs() > 18_000 {
            return None;
        }
        let mut s = 80;
        if h_lower.contains("无损") || h_lower.contains("hi-res") || h_lower.contains("flac") {
            s += 20;
        }
        if h_lower.contains("mv") {
            s -= 25;
        }
        s
    } else {
        let title_exact = !h_base.is_empty() && t_base == h_base;
        let title_near = !h_base.is_empty()
            && t_base.chars().count() >= 2
            && (h_base.contains(&t_base) || t_base.contains(&h_base))
            && h_base.chars().count() <= t_base.chars().count() * 2 + 8;
        if !title_exact && !title_near {
            return None;
        }
        if !t_artists.is_empty() {
            let artist_matched = t_artists.iter().any(|ta| {
                h_artists
                    .iter()
                    .any(|ha| ha == ta || (ta.chars().count() >= 2 && (ha.contains(ta) || ta.contains(ha))))
            });
            if !artist_matched {
                return None;
            }
        }
        200 + if title_exact { 40 } else { 0 }
    };

    if t_dur > 30_000 && h_dur > 0 {
        let diff = (h_dur - t_dur).abs();
        if diff <= 6_000 {
            score += 30;
        } else if diff <= 14_000 {
            score += 15;
        }
    }
    Some(score)
}

async fn cross_match_plugins_audio(
    st: &BridgeState,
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

    // 先聚合所有已安装音源的合规匹配候选并按原唱可信度降序排序（正版音乐平台原唱 > UGC 无损原声，彻底剔除翻唱/错误歌手）
    let mut ranked: Vec<(i32, String, String, Value)> = Vec::new();
    for cand in st.plugin_manager.list_sources() {
        if cand.id == exclude_source_id || cand.mode != PluginEnableMode::Enabled {
            continue;
        }
        if !cand.capabilities.iter().any(|c| c == "search@1") || !cand.capabilities.iter().any(|c| c == "playback.audio@1") {
            continue;
        }
        let Ok(page) = st
            .plugin_manager
            .invoke_capability(&cand.id, "search@1", "searchSongs", &[Value::String(keyword.clone()), Value::from(6), Value::from(0)])
            .await
        else {
            continue;
        };
        let Some(hits) = page.get("items").and_then(|v| v.as_array()) else { continue };
        for hit in hits.iter().take(6) {
            if let Some(score) = score_cross_match_candidate(song, &cand.id, hit, true) {
                ranked.push((score, cand.id.clone(), cand.name.clone(), hit.clone()));
            }
        }
    }
    ranked.sort_by(|a, b| b.0.cmp(&a.0));

    let mut trial_fallback: Option<Value> = None;
    for (_, cand_id, cand_name, hit) in ranked {
        if let Some(mut audio) = resolve_from_single_plugin(st, &cand_id, &hit, requested).await {
            if !is_trial_audio(&audio) {
                if let Some(obj) = audio.as_object_mut() {
                    let base = obj.get("resolvedBy").and_then(|v| v.as_str()).unwrap_or(&cand_name).to_string();
                    obj.insert("resolvedBy".to_string(), Value::String(format!("{base} · 完整版")));
                    obj.insert("matchedSourceId".to_string(), Value::String(cand_id));
                    if let Some(mt) = hit.get("title").and_then(Value::as_str) {
                        obj.insert("matchedTitle".to_string(), Value::String(mt.to_string()));
                    }
                    obj.insert("matchedArtist".to_string(), Value::String(extract_artist_text(&hit)));
                }
                return Some(audio);
            }
            if !require_full_only && trial_fallback.is_none() {
                trial_fallback = Some(audio);
            }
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

    // 1. 优先歌曲原来源插件；若仅返回 30s 试听片段则自动跨已安装插件匹配完整公开版
    let primary = resolve_from_single_plugin(&st, source_id, &body.song, &requested).await;
    if let Some(mut audio) = primary.clone() {
        if !is_trial_audio(&audio) {
            attach_proxy_ticket(&st, &mut audio);
            return ok(json!({ "audio": audio }));
        }
        if let Some(mut full) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, true).await {
            attach_proxy_ticket(&st, &mut full);
            return ok(json!({ "audio": full }));
        }
        attach_proxy_ticket(&st, &mut audio);
        return ok(json!({ "audio": audio }));
    }

    if let Some(mut fallback) = cross_match_plugins_audio(&st, source_id, &body.song, &requested, false).await {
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
