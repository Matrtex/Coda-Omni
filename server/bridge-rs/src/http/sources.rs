// 已安装插件音源列表查询、启停切换、通用能力调用与云端资料库歌单分组拉取路由。

use super::{
    auth, err_resp,
    favorites_sort::{
        load_full_source_liked_songs, slice_sorted_page, sort_liked_songs, LikedSort,
        LIKED_CACHE_TTL_SECS,
    },
    liked_time::normalize_liked_at,
    media, ok, BridgeState,
};
use crate::domain::models::{PluginEnableMode, PluginFormat};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

pub(crate) async fn list_sources(State(st): State<Arc<BridgeState>>) -> Response {
    ok(json!({ "sources": st.plugin_manager.list_sources() }))
}

#[derive(Deserialize)]
pub(crate) struct TogglePlatformBody {
    enabled: bool,
}

pub(crate) async fn toggle_platform(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<TogglePlatformBody>,
) -> Response {
    let Some(plugin_id) = st.plugin_manager.find_plugin_id_by_source(&id) else {
        return err_resp(StatusCode::NOT_FOUND, format!("未找到已安装的平台插件: {id}"));
    };
    let mode = if body.enabled {
        PluginEnableMode::Enabled
    } else {
        PluginEnableMode::Disabled
    };
    match st.plugin_manager.set_plugin_mode(&plugin_id, mode).await {
        Ok(plugin) => {
            super::plugins::invalidate_plugin(&st, &plugin);
            if body.enabled {
                auth::restore_package(&st, &plugin.id).await;
            }
            ok(json!({ "ok": true, "id": id, "pluginId": plugin_id, "enabled": body.enabled }))
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
pub(crate) struct InvokeBody {
    capability: String,
    method: String,
    #[serde(default)]
    args: Vec<Value>,
}

pub(crate) async fn invoke_source(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Json(body): Json<InvokeBody>,
) -> Response {
    if body.method == "postComment" {
        return err_resp(StatusCode::FORBIDDEN, "请使用曲目评论专用接口");
    }
    match st
        .plugin_manager
        .invoke_capability(&id, &body.capability, &body.method, &body.args)
        .await
    {
        Ok(result) => ok(json!({ "result": result })),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e),
    }
}

/// 按歌单的 groupId / groupOrder 汇总有序分组摘要，供全端侧栏与「我的歌单」大屏统一消费。
pub(crate) fn summarize_playlist_groups(playlists: &[Value]) -> Vec<Value> {
    let mut bucket: BTreeMap<(i64, String), (String, String, String, usize)> = BTreeMap::new();
    for pl in playlists {
        let gid = pl
            .get("groupId")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("default")
            .to_string();
        let gname = pl
            .get("groupName")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("个人歌单")
            .to_string();
        let gorder = pl.get("groupOrder").and_then(|v| v.as_i64()).unwrap_or(50);
        let src_id = pl.get("sourceId").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let src_name = pl.get("sourceName").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let entry = bucket
            .entry((gorder, gid))
            .or_insert_with(|| (gname, src_id, src_name, 0));
        entry.3 += 1;
    }
    bucket
        .into_iter()
        .map(|((order, id), (name, source_id, source_name, count))| {
            json!({
                "id": id,
                "name": name,
                "sourceId": source_id,
                "sourceName": source_name,
                "order": order,
                "count": count,
            })
        })
        .collect()
}

#[derive(Deserialize)]
pub(crate) struct LibraryQuery {
    #[serde(default, deserialize_with = "super::deserialize_flexible_bool")]
    summary: bool,
}

pub(crate) async fn get_source_library(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Query(query): Query<LibraryQuery>,
) -> Response {
    let scope=st.auth_store.scope(&id);
    let Some(rt) = st.plugin_manager.get_source_runtime(&id) else {
        return err_resp(StatusCode::NOT_FOUND, format!("音源未启用或不存在: {id}"));
    };
    let src_name = rt.name.clone();

    let valid_page = |val: &Value| {
        val.is_array() || ["items", "songs", "playlists"].iter().any(|key| val[*key].is_array())
    };
    let tag_items = |val: Value| -> Vec<Value> {
        let arr = match val {
            Value::Array(list) => list,
            Value::Object(mut obj) => ["items", "songs", "playlists"]
                .iter()
                .find_map(|key| match obj.remove(*key) {
                    Some(Value::Array(rows)) => Some(rows),
                    _ => None,
                })
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        arr.into_iter()
            .map(|mut item| {
                if let Some(obj) = item.as_object_mut() {
                    obj.entry("sourceId")
                        .or_insert_with(|| Value::String(id.clone()));
                    obj.entry("sourceName")
                        .or_insert_with(|| Value::String(src_name.clone()));
                }
                super::library_like::normalize_track_popularity(&mut item);
                media::rewrite_item_cover_proxy(&mut item);
                item
            })
            .collect()
    };

    if query.summary {
        let method = match rt.format {
            PluginFormat::Coda => "__playlistSummary",
            PluginFormat::Qplug => "getUserPlaylists",
        };
        let Ok(data @ Value::Array(_)) = st.plugin_manager.invoke_capability(&id, "library@1", method, &[]).await else {
            return err_resp(StatusCode::BAD_GATEWAY, "暂时无法获取歌单摘要");
        };
        let playlists = tag_items(data);
        let groups = summarize_playlist_groups(&playlists);
        return super::scoped_response(&scope, json!({ "sourceId": id, "playlists": playlists, "playlistGroups": groups }));
    }

    // 优先调用完整资料库聚合接口 library@1.getUserLibrary（单次返回分组与喜爱曲目）
    if let Ok(full) = st
        .plugin_manager
        .invoke_capability(&id, "library@1", "getUserLibrary", &[])
        .await
    {
        if let Some(obj) = full.as_object().filter(|obj| {
            ["playlists", "likedSongs", "albums", "artists", "recentSongs"]
                .iter()
                .any(|key| obj.get(*key).is_some_and(valid_page))
        }) {
            let playlists = obj
                .get("playlists")
                .cloned()
                .map(&tag_items)
                .unwrap_or_default();
            let liked_songs = obj
                .get("likedSongs")
                .cloned()
                .map(&tag_items)
                .map(|mut list| {
                    for item in &mut list {
                        normalize_liked_at(item);
                    }
                    list
                })
                .unwrap_or_default();
            let albums = obj.get("albums").cloned().map(&tag_items).unwrap_or_default();
            let artists = obj.get("artists").cloned().map(&tag_items).unwrap_or_default();
            let recent_songs = obj
                .get("recentSongs")
                .cloned()
                .map(&tag_items)
                .unwrap_or_default();
            let groups = obj
                .get("playlistGroups")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_else(|| summarize_playlist_groups(&playlists));
            return super::scoped_response(&scope, json!({
                "sourceId": id,
                "playlists": playlists,
                "playlistGroups": groups,
                "likedSongs": liked_songs,
                "albums": albums,
                "artists": artists,
                "recentSongs": recent_songs,
            }));
        }
    }

    // 旧插件允许仅实现单项接口，区分合法空列表与所有接口均失败。
    let mut loaded = false;
    let mut load = |result: Result<Value, String>| {
        result.ok().filter(valid_page).map(|page| {
            loaded = true;
            tag_items(page)
        }).unwrap_or_default()
    };
    let manager = &st.plugin_manager;
    let playlists = load(manager.invoke_capability(&id, "library@1", "getUserPlaylists", &[]).await);
    let mut liked_songs = load(manager.invoke_capability(&id, "library@1", "getLikedSongs", &[]).await);
    for item in &mut liked_songs {
        normalize_liked_at(item);
    }
    let albums = load(manager.invoke_capability(&id, "library@1", "getUserAlbums", &[]).await);
    let artists = load(manager.invoke_capability(&id, "library@1", "getFollowedArtists", &[]).await);
    let recent_songs = load(manager.invoke_capability(&id, "library@1", "getRecentSongs", &[json!(50)]).await);
    if !loaded {
        return err_resp(StatusCode::BAD_GATEWAY, "暂时无法获取资料库");
    }
    let groups = summarize_playlist_groups(&playlists);

    super::scoped_response(&scope, json!({
        "sourceId": id,
        "playlists": playlists,
        "playlistGroups": groups,
        "likedSongs": liked_songs,
        "albums": albums,
        "artists": artists,
        "recentSongs": recent_songs,
    }))
}

#[derive(Deserialize)]
pub(crate) struct LikedSongsPageQuery {
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
    #[serde(default, deserialize_with = "super::deserialize_flexible_bool")]
    refresh: bool,
    #[serde(default)]
    sort: Option<String>,
}

pub(crate) fn tag_song_list(val: Value, source_id: &str, source_name: &str) -> Vec<Value> {
    let arr = match val {
        Value::Array(list) => list,
        Value::Object(mut obj) => ["items", "songs", "tracks"]
            .iter()
            .find_map(|key| match obj.remove(*key) {
                Some(Value::Array(rows)) => Some(rows),
                _ => None,
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    arr.into_iter()
        .map(|mut item| {
            if let Some(obj) = item.as_object_mut() {
                obj.entry("sourceId")
                    .or_insert_with(|| Value::String(source_id.to_string()));
                obj.entry("sourceName")
                    .or_insert_with(|| Value::String(source_name.to_string()));
            }
            normalize_liked_at(&mut item);
            super::library_like::normalize_track_popularity(&mut item);
            media::rewrite_item_cover_proxy(&mut item);
            item
        })
        .collect()
}

/// 分页拉取指定平台「我喜欢的音乐」：支持可选 sort 参数全局排序后切片，旧调用保持原生分页路径。
pub(crate) async fn get_source_liked_songs_page(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Query(query): Query<LikedSongsPageQuery>,
) -> Response {
    let Some(rt) = st.plugin_manager.get_source_runtime(&id) else {
        return err_resp(StatusCode::NOT_FOUND, format!("音源未启用或不存在: {id}"));
    };
    let src_name = rt.name.clone();
    let offset = query.offset;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let sort_opt = LikedSort::parse(query.sort.as_deref());
    let scope = st.auth_store.scope(&id);
    let epoch = st.auth_store.get(&id).map(|s| s.updated_at).unwrap_or(0);
    if query.refresh {
        st.media_cache.remove_prefix(&format!("liked:{id}:"));
        st.media_cache.remove_prefix("fav_sorted:");
    }
    let sort_tag = sort_opt.map_or("native", LikedSort::as_str);
    let page_key = format!("liked:{id}:{epoch}:page:{sort_tag}:{offset}:{limit}");
    if let Some(cached) = st.media_cache.get(&page_key) {
        return ok(cached);
    }

    // 显式要求排序时，在内存中一次性完成全量排序并缓存，再按 offset/limit 切片。
    if let Some(sort_mode) = sort_opt {
        let sorted_key = format!("liked:{id}:{epoch}:sorted:{}", sort_mode.as_str());
        let sorted_all = if let Some(Value::Array(cached)) = st.media_cache.get(&sorted_key) {
            cached
        } else {
            let full = match load_full_source_liked_songs(&st, &id, &src_name, epoch, &scope).await {
                Ok(list) => list,
                Err(msg) => return err_resp(StatusCode::BAD_GATEWAY, msg),
            };
            let sorted = sort_liked_songs(full, sort_mode, std::slice::from_ref(&id));
            st.media_cache.insert_scoped(
                sorted_key,
                Value::Array(sorted.clone()),
                Duration::from_secs(LIKED_CACHE_TTL_SECS),
                scope.clone(),
            );
            sorted
        };
        let (slice, total, start, end, has_more) = slice_sorted_page(&sorted_all, offset, limit);
        let payload = json!({
            "sourceId": id,
            "items": slice,
            "total": total,
            "offset": start,
            "limit": limit,
            "nextOffset": end,
            "hasMore": has_more,
            "sort": sort_mode.as_str(),
            "sorted": true,
        });
        st.media_cache.insert_scoped(
            page_key,
            payload.clone(),
            Duration::from_secs(LIKED_CACHE_TTL_SECS),
            scope.clone(),
        );
        return super::scoped_response(&scope, payload);
    }

    // 未指定 sort 时保留原生分页直通路径。
    if let Ok(raw) = st
        .plugin_manager
        .invoke_capability(
            &id,
            "library@1",
            "getLikedSongsPage",
            &[json!(offset), json!(limit), json!(query.refresh)],
        )
        .await
    {
        let arr_opt = raw
            .get("items")
            .or_else(|| raw.get("songs"))
            .or_else(|| raw.get("tracks"))
            .and_then(Value::as_array);
        if let Some(arr) = arr_opt {
            let items = tag_song_list(Value::Array(arr.clone()), &id, &src_name);
            let count = items.len();
            let next_offset = raw
                .get("nextOffset")
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .unwrap_or(offset.saturating_add(count));
            let total = raw
                .get("total")
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .unwrap_or(next_offset)
                .max(next_offset);
            let has_more = raw
                .get("hasMore")
                .and_then(Value::as_bool)
                .unwrap_or(count > 0 && next_offset < total);
            let payload = json!({
                "sourceId": id,
                "items": items,
                "total": total,
                "offset": offset,
                "limit": limit,
                "nextOffset": next_offset,
                "hasMore": has_more,
            });
            if !(offset == 0 && count == 0) {
                st.media_cache.insert_scoped(
                    page_key,
                    payload.clone(),
                    Duration::from_secs(LIKED_CACHE_TTL_SECS),
                    scope.clone(),
                );
            }
            return super::scoped_response(&scope, payload);
        }
    }

    let full_items = match load_full_source_liked_songs(&st, &id, &src_name, epoch, &scope).await {
        Ok(list) => list,
        Err(msg) => return err_resp(StatusCode::BAD_GATEWAY, msg),
    };
    let (slice, total, start, end, has_more) = slice_sorted_page(&full_items, offset, limit);
    let payload = json!({
        "sourceId": id,
        "items": slice,
        "total": total,
        "offset": start,
        "limit": limit,
        "nextOffset": end,
        "hasMore": has_more,
    });
    st.media_cache.insert_scoped(
        page_key,
        payload.clone(),
        Duration::from_secs(LIKED_CACHE_TTL_SECS),
        scope.clone(),
    );
    super::scoped_response(&scope, payload)
}
