// 已安装插件音源列表查询、启停切换、通用能力调用与云端资料库歌单分组拉取路由。

use super::{auth, err_resp, media, ok, BridgeState};
use crate::domain::models::{PluginEnableMode, PluginFormat};
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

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
        Ok(_) => {
            st.media_cache.clear();
            if body.enabled {
                auth::restore_saved_sessions(&st).await;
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
    #[serde(default)]
    summary: bool,
}

pub(crate) async fn get_source_library(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
    Query(query): Query<LibraryQuery>,
) -> Response {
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
        return ok(json!({ "sourceId": id, "playlists": playlists, "playlistGroups": groups }));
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
            return ok(json!({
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
    let liked_songs = load(manager.invoke_capability(&id, "library@1", "getLikedSongs", &[]).await);
    let albums = load(manager.invoke_capability(&id, "library@1", "getUserAlbums", &[]).await);
    let artists = load(manager.invoke_capability(&id, "library@1", "getFollowedArtists", &[]).await);
    let recent_songs = load(manager.invoke_capability(&id, "library@1", "getRecentSongs", &[json!(50)]).await);
    if !loaded {
        return err_resp(StatusCode::BAD_GATEWAY, "暂时无法获取资料库");
    }
    let groups = summarize_playlist_groups(&playlists);

    ok(json!({
        "sourceId": id,
        "playlists": playlists,
        "playlistGroups": groups,
        "likedSongs": liked_songs,
        "albums": albums,
        "artists": artists,
        "recentSongs": recent_songs,
    }))
}
