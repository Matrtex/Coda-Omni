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

const DETAIL_SOURCE_TIMEOUT_MS: u64 = 9_000;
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

/// 规范化图片 URL：补全协议相对地址（//）并展开常见的 {size} 尺寸模板占位。
pub(crate) fn normalize_image_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let upgraded = if trimmed.starts_with("//") {
        format!("https:{trimmed}")
    } else {
        trimmed.to_string()
    };
    if upgraded.contains("{size}") {
        upgraded.replace("{size}", "400")
    } else {
        upgraded
    }
}

fn rewrite_url_field(obj: &mut serde_json::Map<String, Value>, key: &str, referer: &str) {
    let Some(raw) = obj.get(key).and_then(|v| v.as_str()).map(str::to_string) else {
        return;
    };
    let normalized = normalize_image_url(&raw);
    if normalized.is_empty() {
        return;
    }
    let next = if !referer.is_empty()
        && (normalized.starts_with("http://") || normalized.starts_with("https://"))
    {
        format!(
            "/api/proxy/image?url={}&referer={}",
            urlencoding::encode(&normalized),
            urlencoding::encode(referer)
        )
    } else {
        normalized
    };
    if next != raw {
        obj.insert(key.to_string(), Value::String(next));
    }
}

/// 规范化条目封面/头像字段；若插件返回了 coverReferer，自动转为本地防盗链图片代理路径。
pub(crate) fn rewrite_item_cover_proxy(item: &mut Value) {
    let Some(obj) = item.as_object_mut() else {
        return;
    };
    let referer = obj
        .get("coverReferer")
        .or_else(|| obj.get("avatarReferer"))
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    for key in ["coverUrl", "avatarUrl", "avatar", "picUrl", "imgUrl", "pic", "userPic"] {
        rewrite_url_field(obj, key, &referer);
    }
    for nested in ["artist", "album", "user"] {
        if let Some(sub) = obj.get_mut(nested).and_then(Value::as_object_mut) {
            for key in ["coverUrl", "avatarUrl", "avatar", "picUrl", "imgUrl", "pic"] {
                rewrite_url_field(sub, key, &referer);
            }
        }
    }
}

pub(super) fn tag_and_rewrite_item(item: &mut Value, source_id: &str, source_name: &str) {
    if let Some(obj) = item.as_object_mut() {
        obj.entry("sourceId")
            .or_insert_with(|| Value::String(source_id.to_string()));
        obj.entry("sourceName")
            .or_insert_with(|| Value::String(source_name.to_string()));
    }
    rewrite_item_cover_proxy(item);
}

fn rewrite_detail_covers(detail: &mut Value, source_id: &str, source_name: &str) {
    tag_and_rewrite_item(detail, source_id, source_name);
    for key in ["tracks", "songs", "hotSongs", "albums"] {
        if let Some(arr) = detail.get_mut(key).and_then(|v| v.as_array_mut()) {
            for item in arr {
                tag_and_rewrite_item(item, source_id, source_name);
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
    #[serde(default, rename = "allowCrossSourceFallback")]
    allow_cross_source_fallback: bool,
}

pub(super) async fn invoke_detail_on_source(
    st: &BridgeState,
    source_id: &str,
    kind: &str,
    id: &str,
    name: Option<&str>,
    artist: Option<&str>,
) -> Option<Value> {
    let rt = st.plugin_manager.get_source_runtime(source_id)?;
    let src_name = rt.name.clone();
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
    rewrite_detail_covers(&mut detail, source_id, &src_name);
    Some(detail)
}

pub(super) fn playlist_complete(detail: &Value) -> bool {
    let expected = detail.get("trackCount").and_then(Value::as_u64).unwrap_or(0);
    let loaded = ["tracks", "songs"]
        .iter()
        .filter_map(|key| detail.get(*key)?.as_array().map(Vec::len))
        .max()
        .unwrap_or(0);
    loaded > 0 && loaded as u64 >= expected
}

/// 歌单/专辑/歌手详情路由：内存 TTL 缓存 + 严格优先原平台（仅未指定来源或显式允许时才跨平台回退）。
pub(crate) async fn resolve_detail(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<DetailBody>,
) -> Response {
    if !matches!(body.kind.as_str(), "playlist" | "album" | "artist") {
        return err_resp(StatusCode::BAD_REQUEST, "未知详情类型 kind");
    }
    let req_source = body.source_id.trim();
    let mut scope = st.auth_store.scope(req_source);
    let epoch = if body.kind == "playlist" {
        st.auth_store.get(req_source).map(|s| s.updated_at).unwrap_or(0)
    } else {
        0
    };
    let cache_key = format!(
        "detail:{}:{}:{}:{}:{}:{}",
        body.kind,
        req_source.to_ascii_lowercase(),
        epoch,
        body.id.trim(),
        body.name.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
        body.artist.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
    );
    if let Some(cached) = st.media_cache.get(&cache_key) {
        return ok(json!({ "detail": cached }));
    }

    let allow_cross = body.allow_cross_source_fallback
        || req_source.is_empty()
        || req_source.eq_ignore_ascii_case("local")
        || req_source.eq_ignore_ascii_case("aggregate");

    if !req_source.is_empty() {
        if let Some(detail) = invoke_detail_on_source(
            &st,
            req_source,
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
                    .insert_scoped(cache_key, detail.clone(), Duration::from_secs(DETAIL_CACHE_TTL_SECS), scope.clone());
            }
            return super::scoped_response(&scope, json!({ "detail": detail }));
        }
    }

    if allow_cross && matches!(body.kind.as_str(), "artist" | "album") {
        let mut join_set = tokio::task::JoinSet::new();
        for cand in st.plugin_manager.list_sources() {
            if cand.id == req_source || cand.mode != PluginEnableMode::Enabled {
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
            let provider = st_cl.auth_store.scope(&cid);
            join_set.spawn(async move {
                invoke_detail_on_source(&st_cl, &cid, &kind, "", name.as_deref(), artist.as_deref()).await
                    .map(|detail|(detail,provider))
            });
        }
        while let Some(res) = join_set.join_next().await {
            if let Ok(Some((detail,provider))) = res {
                if !provider.current() { continue; }
                scope.include(&provider);
                join_set.abort_all();
                st.media_cache
                    .insert_scoped(cache_key, detail.clone(), Duration::from_secs(DETAIL_CACHE_TTL_SECS), scope.clone());
                return super::scoped_response(&scope, json!({ "detail": detail }));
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

    #[test]
    fn rewrite_item_cover_proxy_normalizes_comment_and_artist_avatars() {
        let mut comment = json!({
            "content": "好听",
            "user": { "nickname": "乐迷", "avatarUrl": "//img.example.test/u/{size}/a.jpg" }
        });
        rewrite_item_cover_proxy(&mut comment);
        assert_eq!(
            comment["user"]["avatarUrl"],
            "https://img.example.test/u/400/a.jpg"
        );

        let mut artist = json!({
            "name": "测试歌手",
            "avatarUrl": "http://img.example.test/softhead/{size}/s.jpg",
            "coverReferer": "https://ref.example.test/"
        });
        rewrite_item_cover_proxy(&mut artist);
        let rewritten = artist["avatarUrl"].as_str().unwrap();
        assert!(rewritten.starts_with("/api/proxy/image?url="));
        assert!(rewritten.contains("400"));
        assert!(rewritten.contains("referer="));
    }
}
