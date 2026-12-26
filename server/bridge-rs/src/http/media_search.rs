// 高性能跨平台并发搜索与 NDJSON 流式增量搜索路由：单源粒度共享缓存 + 沙盒内 Promise.all 真并发，彻底告别切换平台卡顿。

use super::media::rewrite_item_cover_proxy;
use super::{ok, BridgeState};
use crate::domain::models::PluginEnableMode;
use axum::body::Body;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use bytes::Bytes;
use futures_util::stream;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

const SEARCH_SINGLE_TIMEOUT_MS: u64 = 6_000;
const SEARCH_AGGREGATE_TIMEOUT_MS: u64 = 5_000;
const SEARCH_OVERSEAS_SINGLE_TIMEOUT_MS: u64 = 10_500;
const SEARCH_OVERSEAS_AGGREGATE_TIMEOUT_MS: u64 = 9_500;
const SEARCH_SOURCE_CACHE_TTL_SECS: u64 = 120;

fn source_timeout_ms(single_source: bool, overseas: bool) -> u64 {
    match (single_source, overseas) {
        (true, true) => SEARCH_OVERSEAS_SINGLE_TIMEOUT_MS,
        (false, true) => SEARCH_OVERSEAS_AGGREGATE_TIMEOUT_MS,
        (true, false) => SEARCH_SINGLE_TIMEOUT_MS,
        (false, false) => SEARCH_AGGREGATE_TIMEOUT_MS,
    }
}

#[derive(Deserialize)]
pub(crate) struct SearchBody {
    keyword: String,
    #[serde(rename = "type")]
    search_type: Option<String>,
    #[serde(rename = "sourceIds")]
    source_ids: Option<Vec<String>>,
    limit: Option<u64>,
    offset: Option<u64>,
}

#[derive(Deserialize)]
pub(crate) struct SearchStreamBody {
    keyword: String,
    #[serde(rename = "sourceIds")]
    source_ids: Option<Vec<String>>,
    #[serde(rename = "songLimit")]
    song_limit: Option<u64>,
    #[serde(rename = "artistLimit")]
    artist_limit: Option<u64>,
    #[serde(rename = "albumLimit")]
    album_limit: Option<u64>,
    offset: Option<u64>,
}

fn source_cache_key(prefix: &str, stype: &str, source_id: &str, limit: u64, offset: u64, keyword: &str) -> String {
    format!(
        "{prefix}:{}:{}:{}:{}:{}",
        stype,
        source_id.to_ascii_lowercase(),
        limit,
        offset,
        keyword.trim().to_ascii_lowercase()
    )
}

struct StreamCancelState {
    rx: mpsc::Receiver<Result<Bytes, std::io::Error>>,
    handles: Vec<tokio::task::JoinHandle<()>>,
}

impl Drop for StreamCancelState {
    fn drop(&mut self) {
        for h in &self.handles {
            h.abort();
        }
    }
}

fn tag_search_items(page: &Value, source_id: &str, source_name: &str) -> Vec<Value> {
    page.get("items")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|mut item| {
            if let Some(obj) = item.as_object_mut() {
                obj.insert("sourceId".to_string(), Value::String(source_id.to_string()));
                obj.entry("sourceName")
                    .or_insert_with(|| Value::String(source_name.to_string()));
            }
            super::library_like::normalize_track_popularity(&mut item);
            rewrite_item_cover_proxy(&mut item);
            item
        })
        .collect()
}

/// 标准聚合搜索接口（按单源粒度共享缓存，综合搜过一次后切任意单平台直接 0ms 命中缓存）。
pub(crate) async fn aggregate_search(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<SearchBody>,
) -> Response {
    let kw = body.keyword.trim().to_string();
    if kw.is_empty() {
        return ok(json!({ "results": [] }));
    }
    let (stype, method) = match body.search_type.as_deref().unwrap_or("songs") {
        "albums" => ("albums", "searchAlbums"),
        "artists" => ("artists", "searchArtists"),
        "playlists" => ("playlists", "searchPlaylists"),
        _ => ("songs", "searchSongs"),
    };
    let limit = body.limit.unwrap_or(20).clamp(1, 100);
    let offset = body.offset.unwrap_or(0);
    let filter_ids: Vec<String> = body
        .source_ids
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    let single_source = filter_ids.len() == 1;

    let targets: Vec<_> = st
        .plugin_manager
        .list_sources()
        .into_iter()
        .filter(|s| s.mode == PluginEnableMode::Enabled && s.capabilities.iter().any(|c| c == "search@1"))
        .filter(|s| filter_ids.is_empty() || filter_ids.iter().any(|f| f == &s.id.to_ascii_lowercase()))
        .collect();

    let mut handles = Vec::with_capacity(targets.len());
    for src in targets {
        let st_cl = st.clone();
        let kw_cl = kw.clone();
        let stype_owned = stype.to_string();
        let timeout_ms = source_timeout_ms(single_source, src.overseas);
        handles.push(tokio::spawn(async move {
            let scope = st_cl.auth_store.scope(&src.id);
            let ck = source_cache_key("search_src", &stype_owned, &src.id, limit, offset, &kw_cl);
            if let Some(cached_bucket) = st_cl.media_cache.get(&ck) {
                return cached_bucket;
            }
            let call_res = tokio::time::timeout(
                Duration::from_millis(timeout_ms),
                st_cl.plugin_manager.invoke_capability(
                    &src.id,
                    "search@1",
                    method,
                    &[Value::String(kw_cl), Value::from(limit), Value::from(offset)],
                ),
            )
            .await;
            if !scope.current() {
                return json!({ "sourceId": src.id, "sourceName": src.name, "items": [], "error": "账号已变化" });
            }
            match call_res {
                Ok(Ok(page)) => {
                    let items = tag_search_items(&page, &src.id, &src.name);
                    let bucket = json!({
                        "sourceId": src.id,
                        "sourceName": src.name,
                        "items": items,
                        "total": page.get("total").cloned().unwrap_or(Value::Null),
                        "hasMore": page.get("hasMore").cloned().unwrap_or(Value::Bool(false)),
                    });
                    if !items.is_empty() {
                        st_cl
                            .media_cache
                            .insert_scoped(ck, bucket.clone(), Duration::from_secs(SEARCH_SOURCE_CACHE_TTL_SECS), scope);
                    }
                    bucket
                }
                Ok(Err(err)) => json!({ "sourceId": src.id, "sourceName": src.name, "items": [], "error": err }),
                Err(_) => json!({ "sourceId": src.id, "sourceName": src.name, "items": [], "error": "搜索超时" }),
            }
        }));
    }

    let mut results = Vec::new();
    for h in handles {
        if let Ok(bucket) = h.await {
            results.push(bucket);
        }
    }
    ok(json!({ "results": results }))
}

/// NDJSON 流式并发聚合搜索：每个插件沙盒内 Promise.all 并发查单曲+歌手+专辑，谁先回来立刻推给前端（首屏 <200ms），并自动回填单源缓存。
pub(crate) async fn aggregate_search_stream(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<SearchStreamBody>,
) -> Response {
    let kw = body.keyword.trim().to_string();
    let filter_ids = body.source_ids.unwrap_or_default();
    let song_lim = body.song_limit.unwrap_or(25).clamp(1, 30);
    let artist_lim = body.artist_limit.unwrap_or(14).clamp(1, 20);
    let album_lim = body.album_limit.unwrap_or(15).clamp(1, 25);
    let offset = body.offset.unwrap_or(0);
    let single_source = filter_ids.len() == 1;

    let targets: Vec<_> = st
        .plugin_manager
        .list_sources()
        .into_iter()
        .filter(|s| s.mode == PluginEnableMode::Enabled && s.capabilities.iter().any(|c| c == "search@1"))
        .filter(|s| filter_ids.is_empty() || filter_ids.contains(&s.id))
        .collect();

    let (tx, rx) = mpsc::channel::<Result<Bytes, std::io::Error>>(32);
    let mut handles = Vec::new();
    if !kw.is_empty() {
        for src in targets {
            let st_cl = st.clone();
            let kw_cl = kw.clone();
            let tx_cl = tx.clone();
            let timeout_ms = source_timeout_ms(single_source, src.overseas);
            handles.push(tokio::spawn(async move {
                let t0 = Instant::now();
                let scope = st_cl.auth_store.scope(&src.id);
                // 使用独立流式缓存前缀，避免覆盖 /api/aggregate/search 的 total/hasMore 字段。
                let ck_s = source_cache_key("search_stream_src", "songs", &src.id, song_lim, offset, &kw_cl);
                let ck_ar = source_cache_key("search_stream_src", "artists", &src.id, artist_lim, offset, &kw_cl);
                let ck_al = source_cache_key("search_stream_src", "albums", &src.id, album_lim, offset, &kw_cl);

                let cached_s = st_cl.media_cache.get(&ck_s);
                let cached_ar = st_cl.media_cache.get(&ck_ar);
                let cached_al = st_cl.media_cache.get(&ck_al);

                let (songs, artists, albums, from_cache) =
                    if let (Some(cs), Some(car), Some(cal)) = (cached_s, cached_ar, cached_al) {
                        (
                            cs.get("items").and_then(Value::as_array).cloned().unwrap_or_default(),
                            car.get("items").and_then(Value::as_array).cloned().unwrap_or_default(),
                            cal.get("items").and_then(Value::as_array).cloned().unwrap_or_default(),
                            true,
                        )
                    } else {
                        let bundle_res = tokio::time::timeout(
                            Duration::from_millis(timeout_ms),
                            st_cl.plugin_manager.invoke_capability(
                                &src.id,
                                "search@1",
                                "__bundle",
                                &[
                                    Value::String(kw_cl.clone()),
                                    Value::from(song_lim),
                                    Value::from(artist_lim),
                                    Value::from(album_lim),
                                    Value::from(offset),
                                ],
                            ),
                        )
                        .await;
                        let (s_items, ar_items, al_items) = match bundle_res {
                            Ok(Ok(bundle)) => (
                                tag_search_items(bundle.get("songs").unwrap_or(&Value::Null), &src.id, &src.name),
                                tag_search_items(bundle.get("artists").unwrap_or(&Value::Null), &src.id, &src.name),
                                tag_search_items(bundle.get("albums").unwrap_or(&Value::Null), &src.id, &src.name),
                            ),
                            Ok(Err(_)) => {
                                // 兼容不支持 __bundle 的 QPlayer 插件，回退为仅单曲快速查询
                                let fallback = tokio::time::timeout(
                                    Duration::from_millis(timeout_ms),
                                    st_cl.plugin_manager.invoke_capability(
                                        &src.id,
                                        "search@1",
                                        "searchSongs",
                                        &[Value::String(kw_cl.clone()), Value::from(song_lim), Value::from(offset)],
                                    ),
                                )
                                .await;
                                let s = match fallback {
                                    Ok(Ok(page)) => tag_search_items(&page, &src.id, &src.name),
                                    _ => Vec::new(),
                                };
                                (s, Vec::new(), Vec::new())
                            }
                            Err(_) => (Vec::new(), Vec::new(), Vec::new()),
                        };
                        let ttl = Duration::from_secs(SEARCH_SOURCE_CACHE_TTL_SECS);
                        if !s_items.is_empty() || !ar_items.is_empty() || !al_items.is_empty() {
                            st_cl.media_cache.insert_scoped(
                                ck_s,
                                json!({ "sourceId": src.id, "sourceName": src.name, "items": s_items }),
                                ttl, scope.clone(),
                            );
                            st_cl.media_cache.insert_scoped(
                                ck_ar,
                                json!({ "sourceId": src.id, "sourceName": src.name, "items": ar_items }),
                                ttl, scope.clone(),
                            );
                            st_cl.media_cache.insert_scoped(
                                ck_al,
                                json!({ "sourceId": src.id, "sourceName": src.name, "items": al_items }),
                                ttl, scope.clone(),
                            );
                        }
                        (s_items, ar_items, al_items, false)
                    };

                if !scope.current() {return;}
                let line = json!({
                    "sourceId": src.id,
                    "sourceName": src.name,
                    "order": src.order,
                    "songs": songs,
                    "artists": artists,
                    "albums": albums,
                    "cached": from_cache,
                    "elapsedMs": t0.elapsed().as_millis() as u64,
                })
                .to_string()
                    + "\n";
                let _ = tx_cl.send(Ok(Bytes::from(line))).await;
            }));
        }
    }
    drop(tx);

    let state = StreamCancelState { rx, handles };
    let body_stream = stream::unfold(state, |mut st| async move {
        st.rx.recv().await.map(|item| (item, st))
    });
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        Body::from_stream(body_stream),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overseas_sources_receive_longer_search_timeout_without_slowing_domestic() {
        assert!(source_timeout_ms(false, true) > source_timeout_ms(false, false));
        assert!(source_timeout_ms(true, true) >= source_timeout_ms(false, true));
        assert!(source_timeout_ms(true, false) >= source_timeout_ms(false, false));
        assert!(source_timeout_ms(false, true) >= 9_000);
    }
}
