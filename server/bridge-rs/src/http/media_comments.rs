// 标准化跨平台曲目评论与轻量评论总数路由：支持 GET /api/tracks/{source}/{id}/comments 与 POST /api/comments。

use super::{media::rewrite_item_cover_proxy, ok, BridgeState};
use crate::domain::models::{extract_artist_text, PluginEnableMode};
use axum::extract::{Path, Query, State};
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

const COMMENTS_SOURCE_TIMEOUT_MS: u64 = 6_000;
const CROSS_COMMENT_SEARCH_TIMEOUT_MS: u64 = 2_800;
const COMMENT_COUNT_CACHE_TTL_SECS: u64 = 60;

#[derive(Deserialize)]
pub(crate) struct CommentsBody {
    song: Value,
    sort: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
    #[serde(default, rename = "countOnly", alias = "count_only")]
    count_only: bool,
    #[serde(default = "default_post_cross_fallback", rename = "allowCrossSourceFallback")]
    allow_cross_source_fallback: bool,
}

fn default_post_cross_fallback() -> bool {
    true
}

#[derive(Deserialize)]
pub(crate) struct TrackCommentsQuery {
    sort: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
    #[serde(default, rename = "countOnly", alias = "count_only")]
    count_only: Option<String>,
    title: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    #[serde(default, rename = "allowCrossSourceFallback")]
    allow_cross_source_fallback: Option<String>,
}

fn parse_bool_flag(raw: Option<&str>) -> bool {
    raw.map(str::trim).is_some_and(|s| {
        matches!(
            s.to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

fn extract_song_id(song: &Value) -> String {
    song.get("id")
        .and_then(|v| {
            v.as_str()
                .map(str::to_owned)
                .or_else(|| v.as_i64().map(|n| n.to_string()))
                .or_else(|| v.as_u64().map(|n| n.to_string()))
        })
        .unwrap_or_default()
}

fn count_cache_key(source_id: &str, track_id: &str, allow_cross: bool) -> String {
    format!(
        "comment_count:{}:{}:{}",
        source_id.to_ascii_lowercase(),
        track_id,
        u8::from(allow_cross)
    )
}

#[allow(clippy::too_many_arguments)]
fn build_comment_payload(
    st: &BridgeState,
    source_id: &str,
    track_id: &str,
    items: Vec<Value>,
    total: u64,
    has_more: bool,
    supported: bool,
    count_only: bool,
    matched_source_id: Option<&str>,
) -> Value {
    let mut payload = json!({
        "sourceId": source_id,
        "trackId": track_id,
        "items": items,
        "total": total,
        "hasMore": has_more,
        "supported": supported,
        "countOnly": count_only,
        "canPostComment": matched_source_id.is_none() && super::post_comment::can_post(st, source_id),
    });
    if let Some(matched) = matched_source_id.filter(|s| !s.is_empty()) {
        payload["matchedSourceId"] = Value::String(matched.to_owned());
    }
    payload
}

fn store_count_cache(
    st: &BridgeState,
    key: String,
    source_id: &str,
    total: u64,
    supported: bool,
    matched_source_id: Option<&str>,
) {
    let mut scope = st.auth_store.scope(source_id);
    if let Some(m) = matched_source_id {
        scope.include(&st.auth_store.scope(m));
    }
    st.media_cache.insert_scoped(
        key,
        json!({
            "total": total,
            "supported": supported,
            "matchedSourceId": matched_source_id,
        }),
        Duration::from_secs(COMMENT_COUNT_CACHE_TTL_SECS),
        scope,
    );
}

fn read_count_cache(
    st: &BridgeState,
    key: &str,
    source_id: &str,
    track_id: &str,
) -> Option<Value> {
    let cached = st.media_cache.get(key)?;
    let total = cached.get("total").and_then(Value::as_u64)?;
    let supported = cached.get("supported").and_then(Value::as_bool).unwrap_or(true);
    let matched = cached.get("matchedSourceId").and_then(Value::as_str);
    Some(build_comment_payload(
        st,
        source_id,
        track_id,
        Vec::new(),
        total,
        total > 0,
        supported,
        true,
        matched,
    ))
}

fn parse_total(raw: &Value) -> Option<u64> {
    for key in ["total", "totalCount", "total_count", "commentCount", "comment_count"] {
        if let Some(v) = raw.get(key) {
            if let Some(n) = v
                .as_u64()
                .or_else(|| v.as_i64().filter(|&n| n >= 0).map(|n| n as u64))
                .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
            {
                return Some(n);
            }
        }
    }
    None
}

enum CommentFetch {
    Unsupported,
    Failed,
    Ok {
        items: Vec<Value>,
        total: u64,
        has_more: bool,
    },
}

fn source_supports_comments(st: &BridgeState, source_id: &str) -> bool {
    st.plugin_manager
        .get_source_runtime(source_id)
        .is_some_and(|rt| {
            rt.capabilities
                .iter()
                .any(|c| c == "coda.comments@1" || c == "comments@1")
        })
}

async fn invoke_comments_on_source(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    sort: &str,
    limit: u64,
    offset: u64,
) -> CommentFetch {
    let Some(rt) = st.plugin_manager.get_source_runtime(source_id) else {
        return CommentFetch::Unsupported;
    };
    let timeout = Duration::from_millis(COMMENTS_SOURCE_TIMEOUT_MS);
    let raw = if rt.capabilities.iter().any(|c| c == "coda.comments@1") {
        match tokio::time::timeout(
            timeout,
            st.plugin_manager.invoke_capability(
                source_id,
                "coda.comments@1",
                "getComments",
                &[
                    song.clone(),
                    Value::String(sort.to_string()),
                    Value::from(offset),
                    Value::from(limit),
                ],
            ),
        )
        .await
        {
            Ok(Ok(v)) => v,
            _ => return CommentFetch::Failed,
        }
    } else if rt.capabilities.iter().any(|c| c == "comments@1") {
        match tokio::time::timeout(
            timeout,
            st.plugin_manager.invoke_capability(
                source_id,
                "comments@1",
                "getSongComments",
                &[song.clone(), Value::from(limit), Value::from(offset)],
            ),
        )
        .await
        {
            Ok(Ok(v)) => v,
            _ => return CommentFetch::Failed,
        }
    } else {
        return CommentFetch::Unsupported;
    };
    let mut items = raw
        .get("items")
        .or_else(|| raw.get("comments"))
        .or_else(|| raw.get("hotComments"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    for item in &mut items {
        rewrite_item_cover_proxy(item);
    }
    let total = parse_total(&raw).unwrap_or(items.len() as u64);
    let has_more = raw
        .get("hasMore")
        .and_then(|v| v.as_bool())
        .unwrap_or(total > offset.saturating_add(items.len() as u64));
    CommentFetch::Ok {
        items,
        total,
        has_more,
    }
}

async fn resolve_cross_source_comments(
    st: &Arc<BridgeState>,
    source_id: &str,
    song: &Value,
    sort: &str,
    limit: u64,
    offset: u64,
) -> Option<(String, Vec<Value>, u64, bool)> {
    let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let artist = extract_artist_text(song);
    let primary_artist = artist.split('/').next().unwrap_or("").trim();
    let kw = if primary_artist.is_empty() || primary_artist == "未知歌手" {
        title.to_string()
    } else {
        format!("{title} {primary_artist}")
    };
    let mut join_set = tokio::task::JoinSet::new();
    for cand in st.plugin_manager.list_sources() {
        if cand.id == source_id || cand.mode != PluginEnableMode::Enabled {
            continue;
        }
        let has_comment = cand
            .capabilities
            .iter()
            .any(|c| c == "coda.comments@1" || c == "comments@1");
        let has_search = cand.capabilities.iter().any(|c| c == "search@1");
        if !has_comment || !has_search {
            continue;
        }
        let st_cl = st.clone();
        let cand_id = cand.id;
        let kw_cl = kw.clone();
        let song_cl = song.clone();
        let sort_cl = sort.to_string();
        join_set.spawn(async move {
            let page = tokio::time::timeout(
                Duration::from_millis(CROSS_COMMENT_SEARCH_TIMEOUT_MS),
                st_cl.plugin_manager.invoke_capability(
                    &cand_id,
                    "search@1",
                    "searchSongs",
                    &[Value::String(kw_cl), Value::from(5), Value::from(0)],
                ),
            )
            .await
            .ok()?
            .ok()?;
            let best_hit = page
                .get("items")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .filter_map(|h| {
                            super::media_playback::score_cross_match_candidate(
                                &song_cl, &cand_id, h, false,
                            )
                            .map(|sc| (sc, h))
                        })
                        .max_by_key(|(sc, _)| *sc)
                        .map(|(_, h)| h)
                })?;
            if let CommentFetch::Ok { items, total, has_more } =
                invoke_comments_on_source(&st_cl, &cand_id, best_hit, &sort_cl, limit, offset).await
            {
                if !items.is_empty() || total > 0 {
                    return Some((cand_id, items, total, has_more));
                }
            }
            None
        });
    }
    while let Some(res) = join_set.join_next().await {
        if let Ok(Some(found)) = res {
            join_set.abort_all();
            return Some(found);
        }
    }
    None
}

/// 标准化单曲评论与轻量评论总数接口：全平台始终返回 200 一致 JSON，无评论能力时返回 supported=false。
pub(crate) async fn get_track_comments(
    State(st): State<Arc<BridgeState>>,
    Path((source, id)): Path<(String, String)>,
    Query(q): Query<TrackCommentsQuery>,
) -> Response {
    let source_id = source.trim().to_string();
    let track_id = id.trim().to_string();
    let count_only = parse_bool_flag(q.count_only.as_deref());
    let allow_fallback = parse_bool_flag(q.allow_cross_source_fallback.as_deref());
    let limit = if count_only { 1 } else { q.limit.unwrap_or(20).min(100) };
    let offset = if count_only { 0 } else { q.offset.unwrap_or(0) };
    let sort = q
        .sort
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("hot");

    let ck = count_cache_key(&source_id, &track_id, allow_fallback);
    if count_only {
        if let Some(cached) = read_count_cache(&st, &ck, &source_id, &track_id) {
            return ok(cached);
        }
    }

    let song = json!({
        "sourceId": source_id,
        "id": track_id,
        "title": q.title.as_deref().unwrap_or(""),
        "artist": q.artist.as_deref().unwrap_or(""),
        "album": q.album.as_deref().unwrap_or(""),
    });

    match invoke_comments_on_source(&st, &source_id, &song, sort, limit, offset).await {
        CommentFetch::Ok { items, total, has_more }
            if total > 0 || !items.is_empty() || !allow_fallback =>
        {
            let out_items = if count_only || limit == 0 { Vec::new() } else { items };
            let payload = build_comment_payload(
                &st,
                &source_id,
                &track_id,
                out_items,
                total,
                if count_only { total > 0 } else { has_more },
                true,
                count_only,
                None,
            );
            if count_only && total > 0 {
                store_count_cache(&st, ck, &source_id, total, true, None);
            }
            ok(payload)
        }
        other => {
            if allow_fallback {
                if let Some((matched_src, items, total, has_more)) =
                    resolve_cross_source_comments(&st, &source_id, &song, sort, limit, offset).await
                {
                    let out_items = if count_only || limit == 0 { Vec::new() } else { items };
                    let payload = build_comment_payload(
                        &st,
                        &source_id,
                        &track_id,
                        out_items,
                        total,
                        if count_only { total > 0 } else { has_more },
                        true,
                        count_only,
                        Some(&matched_src),
                    );
                    if count_only && total > 0 {
                        store_count_cache(&st, ck, &source_id, total, true, Some(&matched_src));
                    }
                    return ok(payload);
                }
            }
            let supported = match other {
                CommentFetch::Unsupported => false,
                CommentFetch::Ok { .. } | CommentFetch::Failed => {
                    source_supports_comments(&st, &source_id)
                }
            };
            ok(build_comment_payload(
                &st,
                &source_id,
                &track_id,
                Vec::new(),
                0,
                false,
                supported,
                count_only,
                None,
            ))
        }
    }
}

/// 评论转发：优先原音源插件（支持携带扩展 song.data），可选跨源匹配并与 GET 共享强类型响应 Schema。
pub(crate) async fn resolve_comments(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<CommentsBody>,
) -> Response {
    let source_id = body
        .song
        .get("sourceId")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let track_id = extract_song_id(&body.song);
    let count_only = body.count_only;
    let allow_fallback = body.allow_cross_source_fallback;
    let limit = if count_only { 1 } else { body.limit.unwrap_or(20).min(100) };
    let offset = if count_only { 0 } else { body.offset.unwrap_or(0) };
    let sort = body.sort.unwrap_or_else(|| "hot".to_string());
    let ck = (!source_id.is_empty() && !track_id.is_empty())
        .then(|| count_cache_key(&source_id, &track_id, allow_fallback));
    if count_only {
        if let Some(cached) = ck
            .as_deref()
            .and_then(|k| read_count_cache(&st, k, &source_id, &track_id))
        {
            return ok(cached);
        }
    }

    let primary_supported = source_supports_comments(&st, &source_id);
    if let CommentFetch::Ok { items, total, has_more } =
        invoke_comments_on_source(&st, &source_id, &body.song, &sort, limit, offset).await
    {
        if count_only {
            if total > 0 {
                if let Some(key) = ck {
                    store_count_cache(&st, key, &source_id, total, true, None);
                }
                return ok(build_comment_payload(
                    &st,
                    &source_id, &track_id, Vec::new(), total, true, true, true, None,
                ));
            }
        } else if !items.is_empty() || limit <= 1 || total > 0 || !allow_fallback {
            return ok(build_comment_payload(
                &st,
                &source_id, &track_id, items, total, has_more, true, false, None,
            ));
        }
    }

    if allow_fallback {
        if let Some((matched_src, items, total, has_more)) =
            resolve_cross_source_comments(&st, &source_id, &body.song, &sort, limit, offset).await
        {
            let out_items = if count_only { Vec::new() } else { items };
            if count_only && total > 0 {
                if let Some(key) = ck {
                    store_count_cache(&st, key, &source_id, total, true, Some(&matched_src));
                }
            }
            return ok(build_comment_payload(
                &st,
                &source_id,
                &track_id,
                out_items,
                total,
                if count_only { total > 0 } else { has_more },
                true,
                count_only,
                Some(&matched_src),
            ));
        }
    }

    ok(build_comment_payload(
        &st,
        &source_id,
        &track_id,
        Vec::new(),
        0,
        false,
        primary_supported,
        count_only,
        None,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_total_handles_numeric_string_and_alias_fields() {
        assert_eq!(parse_total(&json!({"total": 12345})), Some(12345));
        assert_eq!(parse_total(&json!({"total": "9876"})), Some(9876));
        assert_eq!(parse_total(&json!({"totalCount": 420})), Some(420));
        assert_eq!(parse_total(&json!({"commentCount": "77"})), Some(77));
        assert_eq!(parse_total(&json!({"items": []})), None);
    }
}
