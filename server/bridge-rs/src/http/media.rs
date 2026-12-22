// 纯插件媒体聚合、跨插件完整音源匹配、搜索、热搜、歌词回退、评论与详情路由。

use super::{err_resp, ok, BridgeState};
use crate::domain::models::{extract_artist_text, PluginEnableMode};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RECOMMEND_SOURCE_TIMEOUT_MS: u64 = 6_000;
const SEARCH_SOURCE_TIMEOUT_MS: u64 = 5_500;
const DETAIL_SOURCE_TIMEOUT_MS: u64 = 5_000;
const DETAIL_CACHE_TTL_SECS: u64 = 300;
const SEARCH_CACHE_TTL_SECS: u64 = 90;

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

fn interleave_buckets(buckets: Vec<Vec<Value>>) -> Vec<Value> {
    if buckets.len() <= 1 {
        return buckets.into_iter().next().unwrap_or_default();
    }
    let max_len = buckets.iter().map(|b| b.len()).max().unwrap_or(0);
    let mut merged = Vec::new();
    for idx in 0..max_len {
        for b in &buckets {
            if let Some(item) = b.get(idx) {
                merged.push(item.clone());
            }
        }
    }
    merged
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
pub(crate) struct RecommendQuery {
    #[serde(rename = "pluginId")]
    plugin_id: Option<String>,
}

/// 并发聚合全部已启用插件的推荐曲目、精选/每日歌单与新碟专辑（个人推荐置顶、其余随机洗牌并跨源交错）。
pub(crate) async fn aggregate_recommend(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<RecommendQuery>,
) -> Response {
    let filter_id = q.plugin_id.unwrap_or_default();
    let targets: Vec<_> = st
        .plugin_manager
        .list_sources()
        .into_iter()
        .filter(|s| s.mode == PluginEnableMode::Enabled)
        .filter(|s| {
            filter_id.is_empty()
                || filter_id.eq_ignore_ascii_case("aggregate")
                || s.id == filter_id
                || s.plugin_id == filter_id
        })
        .collect();

    let mut handles = Vec::with_capacity(targets.len());
    for src in targets {
        let st_cl = st.clone();
        handles.push(tokio::spawn(async move {
            let mut s_tracks: Vec<Value> = Vec::new();
            let mut s_pls: Vec<Value> = Vec::new();
            let mut s_albs: Vec<Value> = Vec::new();

            let tag = |mut v: Value, sid: &str, sname: &str| -> Value {
                if let Some(obj) = v.as_object_mut() {
                    obj.entry("sourceId").or_insert_with(|| Value::String(sid.to_string()));
                    obj.entry("sourceName").or_insert_with(|| Value::String(sname.to_string()));
                }
                rewrite_item_cover_proxy(&mut v);
                v
            };

            if src.capabilities.iter().any(|c| c == "recommendations@1") {
                let rec_res = tokio::time::timeout(
                    Duration::from_millis(RECOMMEND_SOURCE_TIMEOUT_MS),
                    st_cl
                        .plugin_manager
                        .invoke_capability(&src.id, "recommendations@1", "getRecommendations", &[]),
                )
                .await;
                if let Ok(Ok(payload)) = rec_res {
                    if let Some(arr) = payload.get("songs").or_else(|| payload.get("tracks")).and_then(|v| v.as_array()) {
                        s_tracks.extend(arr.iter().cloned().map(|x| tag(x, &src.id, &src.name)));
                    }
                    if let Some(arr) = payload.get("playlists").and_then(|v| v.as_array()) {
                        s_pls.extend(arr.iter().cloned().map(|x| tag(x, &src.id, &src.name)));
                    }
                    if let Some(arr) = payload.get("albums").and_then(|v| v.as_array()) {
                        s_albs.extend(arr.iter().cloned().map(|x| tag(x, &src.id, &src.name)));
                    }
                } else {
                    if let Ok(Ok(Value::Array(arr))) = tokio::time::timeout(
                        Duration::from_millis(RECOMMEND_SOURCE_TIMEOUT_MS),
                        st_cl.plugin_manager.invoke_capability(&src.id, "recommendations@1", "getRecommendedSongs", &[]),
                    )
                    .await
                    {
                        s_tracks.extend(arr.into_iter().map(|x| tag(x, &src.id, &src.name)));
                    }
                    if let Ok(Ok(Value::Array(arr))) = tokio::time::timeout(
                        Duration::from_millis(RECOMMEND_SOURCE_TIMEOUT_MS),
                        st_cl.plugin_manager.invoke_capability(&src.id, "recommendations@1", "getRecommendedPlaylists", &[]),
                    )
                    .await
                    {
                        s_pls.extend(arr.into_iter().map(|x| tag(x, &src.id, &src.name)));
                    }
                }
            } else if src.capabilities.iter().any(|c| c == "recommend@1") {
                if let Ok(Ok(payload)) = tokio::time::timeout(
                    Duration::from_millis(RECOMMEND_SOURCE_TIMEOUT_MS),
                    st_cl.plugin_manager.invoke_capability(&src.id, "recommend@1", "getHome", &[]),
                )
                .await
                {
                    if let Some(arr) = payload.get("songs").or_else(|| payload.get("tracks")).and_then(|v| v.as_array()) {
                        s_tracks.extend(arr.iter().cloned().map(|x| tag(x, &src.id, &src.name)));
                    }
                    if let Some(arr) = payload.get("playlists").and_then(|v| v.as_array()) {
                        s_pls.extend(arr.iter().cloned().map(|x| tag(x, &src.id, &src.name)));
                    }
                }
            }

            shuffle_slice(&mut s_tracks);
            let (mut personal, mut general): (Vec<Value>, Vec<Value>) = s_pls
                .into_iter()
                .partition(|p| p.get("isPersonalized").and_then(|v| v.as_bool()).unwrap_or(false));
            shuffle_slice(&mut general);
            personal.extend(general);
            shuffle_slice(&mut s_albs);
            (s_tracks, personal, s_albs)
        }));
    }

    let mut track_buckets = Vec::new();
    let mut pl_buckets = Vec::new();
    let mut alb_buckets = Vec::new();
    for h in handles {
        if let Ok((t, p, a)) = h.await {
            if !t.is_empty() { track_buckets.push(t); }
            if !p.is_empty() { pl_buckets.push(p); }
            if !a.is_empty() { alb_buckets.push(a); }
        }
    }

    ok(json!({
        "tracks": interleave_buckets(track_buckets),
        "playlists": interleave_buckets(pl_buckets),
        "albums": interleave_buckets(alb_buckets),
    }))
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
                .invoke_capability(&cand.id, "search@1", "searchSongs", &[Value::String(kw.clone()), Value::from(3), Value::from(0)])
                .await
            {
                if let Some(first) = page.get("items").and_then(|v| v.as_array()).and_then(|a| a.first()) {
                    if let Some((items, total, has_more)) =
                        invoke_comments_on_source(&st, &cand.id, first, &sort, limit, offset).await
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
    let mut detail = if rt.capabilities.iter().any(|c| c == "catalog@1") {
        let entity = json!({
            "id": id,
            "sourceId": source_id,
            "name": name.unwrap_or(""),
            "artist": artist.unwrap_or(""),
        });
        tokio::time::timeout(
            Duration::from_millis(DETAIL_SOURCE_TIMEOUT_MS),
            st.plugin_manager.invoke_capability(source_id, "catalog@1", method, &[entity]),
        )
        .await
        .ok()?
        .ok()?
    } else if rt.capabilities.iter().any(|c| c == legacy_cap) {
        tokio::time::timeout(
            Duration::from_millis(DETAIL_SOURCE_TIMEOUT_MS),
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
        st.media_cache
            .insert(cache_key, detail.clone(), Duration::from_secs(DETAIL_CACHE_TTL_SECS));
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

pub(crate) async fn aggregate_search(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<SearchBody>,
) -> Response {
    let stype = body.search_type.as_deref().unwrap_or("songs");
    let method = match stype {
        "albums" => "searchAlbums",
        "artists" => "searchArtists",
        "playlists" => "searchPlaylists",
        _ => "searchSongs",
    };
    let limit = body.limit.unwrap_or(20);
    let offset = body.offset.unwrap_or(0);
    let filter_ids = body.source_ids.unwrap_or_default();
    let mut filter_sorted = filter_ids.clone();
    filter_sorted.sort();
    let cache_key = format!(
        "search:{}:{}:{}:{}:{}",
        stype,
        filter_sorted.join(","),
        limit,
        offset,
        body.keyword.trim().to_ascii_lowercase()
    );
    if let Some(cached) = st.media_cache.get(&cache_key) {
        return ok(cached);
    }

    let targets: Vec<_> = st
        .plugin_manager
        .list_sources()
        .into_iter()
        .filter(|s| s.mode == PluginEnableMode::Enabled && s.capabilities.iter().any(|c| c == "search@1"))
        .filter(|s| filter_ids.is_empty() || filter_ids.contains(&s.id))
        .collect();

    let mut handles = Vec::new();
    for src in targets {
        let st_cl = st.clone();
        let kw = body.keyword.clone();
        handles.push(tokio::spawn(async move {
            let call_res = tokio::time::timeout(
                Duration::from_millis(SEARCH_SOURCE_TIMEOUT_MS),
                st_cl.plugin_manager.invoke_capability(
                    &src.id,
                    "search@1",
                    method,
                    &[Value::String(kw), Value::from(limit), Value::from(offset)],
                ),
            )
            .await;
            match call_res {
                Ok(Ok(page)) => {
                    let items: Vec<Value> = page
                        .get("items")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|mut item| {
                            if let Some(obj) = item.as_object_mut() {
                                obj.insert("sourceId".to_string(), Value::String(src.id.clone()));
                                obj.entry("sourceName").or_insert_with(|| Value::String(src.name.clone()));
                            }
                            rewrite_item_cover_proxy(&mut item);
                            item
                        })
                        .collect();
                    json!({
                        "sourceId": src.id,
                        "sourceName": src.name,
                        "items": items,
                        "total": page.get("total").cloned().unwrap_or(Value::Null),
                        "hasMore": page.get("hasMore").cloned().unwrap_or(Value::Bool(false)),
                    })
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
    let payload = json!({ "results": results });
    if results.iter().any(|b| b.get("items").and_then(|v| v.as_array()).map(|a| !a.is_empty()).unwrap_or(false)) {
        st.media_cache
            .insert(cache_key, payload.clone(), Duration::from_secs(SEARCH_CACHE_TTL_SECS));
    }
    ok(payload)
}
