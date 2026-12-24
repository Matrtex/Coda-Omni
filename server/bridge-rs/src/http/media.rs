// 纯插件媒体聚合、跨插件完整音源匹配、搜索、热搜、歌词回退、评论与详情路由。

use super::{err_resp, ok, BridgeState};
use crate::domain::models::{extract_artist_text, PluginEnableMode};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DETAIL_SOURCE_TIMEOUT_MS: u64 = 5_000;
const PLAYLIST_SOURCE_TIMEOUT_MS: u64 = 12_000;
const DETAIL_CACHE_TTL_SECS: u64 = 300;

static SHUFFLE_NONCE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

pub(super) fn shuffle_slice<T>(items: &mut [T]) {
    if items.len() <= 1 {
        return;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x517C_C1B7_2722_0A95);
    let mut state = nanos ^ SHUFFLE_NONCE.fetch_add(0x9E37_79B9_7F4A_7C15, Ordering::Relaxed);
    if state == 0 {
        state = 0x2545_F491_4F6C_DD1D;
    }
    for i in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let j = (state as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// 若插件返回了带 coverReferer 的封面地址，自动转为本地防盗链图片代理路径。
pub(crate) fn rewrite_item_cover_proxy(item: &mut Value) {
    let Some(obj) = item.as_object_mut() else {
        return;
    };
    let referer = obj
        .get("coverReferer")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if referer.is_empty() {
        return;
    }
    if let Some(cover) = obj.get("coverUrl").and_then(|v| v.as_str()).map(|s| s.to_string()) {
        if cover.starts_with("http://") || cover.starts_with("https://") {
            let proxied = format!(
                "/api/proxy/image?url={}&referer={}",
                urlencoding::encode(&cover),
                urlencoding::encode(&referer)
            );
            obj.insert("coverUrl".to_string(), Value::String(proxied));
        }
    }
}

fn rewrite_detail_covers(detail: &mut Value) {
    rewrite_item_cover_proxy(detail);
    for key in ["tracks", "songs", "hotSongs", "albums"] {
        if let Some(arr) = detail.get_mut(key).and_then(|v| v.as_array_mut()) {
            for item in arr {
                rewrite_item_cover_proxy(item);
            }
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct CommentsBody {
    song: Value,
    sort: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
}

async fn invoke_comments_on_source(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    sort: &str,
    limit: u64,
    offset: u64,
) -> Option<(Vec<Value>, u64, bool)> {
    let rt = st.plugin_manager.get_source_runtime(source_id)?;
    let raw = if rt.capabilities.iter().any(|c| c == "coda.comments@1") {
        st.plugin_manager
            .invoke_capability(
                source_id,
                "coda.comments@1",
                "getComments",
                &[song.clone(), Value::String(sort.to_string()), Value::from(offset), Value::from(limit)],
            )
            .await
            .ok()?
    } else if rt.capabilities.iter().any(|c| c == "comments@1") {
        st.plugin_manager
            .invoke_capability(
                source_id,
                "comments@1",
                "getSongComments",
                &[song.clone(), Value::from(limit), Value::from(offset)],
            )
            .await
            .ok()?
    } else {
        return None;
    };
    let items = raw
        .get("items")
        .or_else(|| raw.get("comments"))
        .or_else(|| raw.get("hotComments"))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let total = raw.get("total").and_then(|v| v.as_u64()).unwrap_or(items.len() as u64);
    let has_more = raw.get("hasMore").and_then(|v| v.as_bool()).unwrap_or(total > items.len() as u64);
    Some((items, total, has_more))
}

/// 评论转发：优先原音源插件，若不支持评论则按歌名+歌手跨已安装支持评论的插件自动匹配。
pub(crate) async fn resolve_comments(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<CommentsBody>,
) -> Response {
    let source_id = body.song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let limit = body.limit.unwrap_or(20);
    let offset = body.offset.unwrap_or(0);
    let sort = body.sort.unwrap_or_else(|| "hot".to_string());

    if let Some((items, total, has_more)) =
        invoke_comments_on_source(&st, &source_id, &body.song, &sort, limit, offset).await
    {
        if !items.is_empty() {
            return ok(json!({ "items": items, "total": total, "hasMore": has_more }));
        }
    }

    let title = body.song.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
    if !title.is_empty() {
        let artist = extract_artist_text(&body.song);
        let primary_artist = artist.split('/').next().unwrap_or("").trim();
        let kw = if primary_artist.is_empty() || primary_artist == "未知歌手" {
            title.to_string()
        } else {
            format!("{title} {primary_artist}")
        };
        for cand in st.plugin_manager.list_sources() {
            if cand.id == source_id || cand.mode != PluginEnableMode::Enabled {
                continue;
            }
            let has_comment = cand.capabilities.iter().any(|c| c == "coda.comments@1" || c == "comments@1");
            let has_search = cand.capabilities.iter().any(|c| c == "search@1");
            if !has_comment || !has_search {
                continue;
            }
            if let Ok(page) = st
                .plugin_manager
                .invoke_capability(&cand.id, "search@1", "searchSongs", &[Value::String(kw.clone()), Value::from(5), Value::from(0)])
                .await
            {
                let best_hit = page
                    .get("items")
                    .and_then(|v| v.as_array())
                    .and_then(|arr| {
                        arr.iter()
                            .filter_map(|h| {
                                super::media_playback::score_cross_match_candidate(&body.song, &cand.id, h, false)
                                    .map(|sc| (sc, h))
                            })
                            .max_by_key(|(sc, _)| *sc)
                            .map(|(_, h)| h)
                    });
                if let Some(matched) = best_hit {
                    if let Some((items, total, has_more)) =
                        invoke_comments_on_source(&st, &cand.id, matched, &sort, limit, offset).await
                    {
                        if !items.is_empty() {
                            return ok(json!({ "items": items, "total": total, "hasMore": has_more }));
                        }
                    }
                }
            }
        }
    }

    ok(json!({ "items": [], "total": 0, "hasMore": false }))
}

#[derive(Deserialize)]
pub(crate) struct DetailBody {
    #[serde(rename = "sourceId")]
    source_id: String,
    kind: String,
    id: String,
    name: Option<String>,
    artist: Option<String>,
}

async fn invoke_detail_on_source(
    st: &BridgeState,
    source_id: &str,
    kind: &str,
    id: &str,
    name: Option<&str>,
    artist: Option<&str>,
) -> Option<Value> {
    let rt = st.plugin_manager.get_source_runtime(source_id)?;
    let (legacy_cap, method) = match kind {
        "playlist" => ("playlist@1", "getPlaylistDetail"),
        "album" => ("album@1", "getAlbumDetail"),
        "artist" => ("artist@1", "getArtistDetail"),
        _ => return None,
    };
    // 长歌单可能需要分批补齐曲目，独立放宽等待时间，保持专辑和歌手的快速回退。
    let timeout = Duration::from_millis(if kind == "playlist" {
        PLAYLIST_SOURCE_TIMEOUT_MS
    } else {
        DETAIL_SOURCE_TIMEOUT_MS
    });
    let mut detail = if rt.capabilities.iter().any(|c| c == "catalog@1") {
        let entity = json!({
            "id": id,
            "sourceId": source_id,
            "name": name.unwrap_or(""),
            "artist": artist.unwrap_or(""),
        });
        tokio::time::timeout(
            timeout,
            st.plugin_manager.invoke_capability(source_id, "catalog@1", method, &[entity]),
        )
        .await
        .ok()?
        .ok()?
    } else if rt.capabilities.iter().any(|c| c == legacy_cap) {
        tokio::time::timeout(
            timeout,
            st.plugin_manager.invoke_capability(source_id, legacy_cap, method, &[Value::String(id.to_string())]),
        )
        .await
        .ok()?
        .ok()?
    } else {
        return None;
    };
    if detail.is_null() {
        return None;
    }
    rewrite_detail_covers(&mut detail);
    Some(detail)
}

fn playlist_complete(detail: &Value) -> bool {
    let expected = detail.get("trackCount").and_then(Value::as_u64).unwrap_or(0);
    let loaded = ["tracks", "songs"]
        .iter()
        .filter_map(|key| detail.get(*key)?.as_array().map(Vec::len))
        .max()
        .unwrap_or(0);
    loaded > 0 && loaded as u64 >= expected
}

/// 歌单/专辑/歌手详情路由：内存 TTL 缓存 + 优先原插件 + 跨平台并发抢答（首个有效详情立即返回，取消慢速候选）。
pub(crate) async fn resolve_detail(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<DetailBody>,
) -> Response {
    if !matches!(body.kind.as_str(), "playlist" | "album" | "artist") {
        return err_resp(StatusCode::BAD_REQUEST, "未知详情类型 kind");
    }
    let cache_key = format!(
        "detail:{}:{}:{}:{}:{}",
        body.kind,
        body.source_id.trim().to_ascii_lowercase(),
        body.id.trim(),
        body.name.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
        body.artist.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
    );
    if let Some(cached) = st.media_cache.get(&cache_key) {
        return ok(json!({ "detail": cached }));
    }

    if let Some(detail) = invoke_detail_on_source(
        &st,
        &body.source_id,
        &body.kind,
        &body.id,
        body.name.as_deref(),
        body.artist.as_deref(),
    )
    .await
    {
        // 缺页结果仍可展示，下次打开时允许插件重试。
        if body.kind != "playlist" || playlist_complete(&detail) {
            st.media_cache
                .insert(cache_key, detail.clone(), Duration::from_secs(DETAIL_CACHE_TTL_SECS));
        }
        return ok(json!({ "detail": detail }));
    }

    if matches!(body.kind.as_str(), "artist" | "album") {
        let mut join_set = tokio::task::JoinSet::new();
        for cand in st.plugin_manager.list_sources() {
            if cand.id == body.source_id || cand.mode != PluginEnableMode::Enabled {
                continue;
            }
            if !cand.capabilities.iter().any(|c| c == "catalog@1") {
                continue;
            }
            let st_cl = st.clone();
            let cid = cand.id;
            let kind = body.kind.clone();
            let name = body.name.clone();
            let artist = body.artist.clone();
            join_set.spawn(async move {
                invoke_detail_on_source(&st_cl, &cid, &kind, "", name.as_deref(), artist.as_deref()).await
            });
        }
        while let Some(res) = join_set.join_next().await {
            if let Ok(Some(detail)) = res {
                join_set.abort_all();
                st.media_cache
                    .insert(cache_key, detail.clone(), Duration::from_secs(DETAIL_CACHE_TTL_SECS));
                return ok(json!({ "detail": detail }));
            }
        }
    }
    ok(json!({ "detail": null }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incomplete_playlists_are_not_cached() {
        assert!(!playlist_complete(&json!({ "trackCount": 506, "tracks": vec![1; 150] })));
        assert!(!playlist_complete(&json!({ "tracks": [] })));
        assert!(playlist_complete(&json!({ "trackCount": 506, "tracks": vec![1; 506] })));
        assert!(playlist_complete(&json!({ "songs": [1, 2] })));
    }
}
