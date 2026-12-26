// 歌词解析（原来源优先 + 可选社区歌词兜底）与全平台实时热搜聚合路由。

use super::media::shuffle_slice;
use super::{ok, BridgeState};
use crate::domain::models::{extract_artist_text, PluginEnableMode};
use axum::extract::{Query, State};
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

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
    let mut profile_allow_fallback: Option<bool> = None;
    if let Some(rt) = st.plugin_manager.get_source_runtime(source_id) {
        profile_allow_fallback = rt
            .profile
            .as_ref()
            .and_then(|p| p.get("lyrics"))
            .and_then(|l| l.get("allowCommunityFallback"))
            .and_then(Value::as_bool);
        if rt.capabilities.iter().any(|c| c == "lyrics@1") {
            if let Ok(mut payload) = st
                .plugin_manager
                .invoke_capability(source_id, "lyrics@1", "getLyrics", &[body.song.clone()])
                .await
            {
                let non_empty_field = |key: &str| {
                    payload
                        .get(key)
                        .and_then(|v| v.as_str().or_else(|| v.get("text").and_then(Value::as_str)))
                        .is_some_and(|s| !s.trim().is_empty())
                };
                let has_content = payload
                    .get("instrumental")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                    || ["main", "yrc", "qrc", "krc", "ttml", "lrcx", "verbatim", "lrc"]
                        .into_iter()
                        .any(non_empty_field);
                if has_content {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.entry("provider").or_insert_with(|| Value::String(rt.name));
                    }
                    return ok(json!({ "lyrics": payload }));
                }
            }
        }
    }

    let allow_fallback = body
        .allow_community_fallback
        .or(profile_allow_fallback)
        .unwrap_or(true);
    if allow_fallback {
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
    let mut scope=crate::domain::session_scope::Scope::default();
    for src in targets {
        scope.include(&st.auth_store.scope(&src.id));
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
        st.media_cache.insert_scoped(cache_key, cache_val, Duration::from_secs(180),scope.clone());
    }
    shuffle_slice(&mut merged);
    merged.truncate(24);
    super::scoped_response(&scope, json!({ "sourceId": source_id, "keywords": merged }))
}
