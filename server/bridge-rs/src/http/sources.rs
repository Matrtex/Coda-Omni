// 已激活音源列表查询、通用能力调用与云端资料库拉取 HTTP 路由。

use super::{err_resp, ok, BridgeState};
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

pub(crate) async fn list_sources(State(st): State<Arc<BridgeState>>) -> Response {
    ok(json!({ "sources": st.plugin_manager.list_sources() }))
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

pub(crate) async fn get_source_library(
    State(st): State<Arc<BridgeState>>,
    Path(id): Path<String>,
) -> Response {
    let Some(rt) = st.plugin_manager.get_source_runtime(&id) else {
        return err_resp(StatusCode::NOT_FOUND, format!("音源未启用或不存在: {id}"));
    };
    let src_name = rt.name.clone();

    let tag_items = |val: Value| -> Vec<Value> {
        let arr = match val {
            Value::Array(list) => list,
            Value::Object(ref obj) => obj
                .get("items")
                .or_else(|| obj.get("songs"))
                .or_else(|| obj.get("playlists"))
                .and_then(|v| v.as_array())
                .cloned()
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
                item
            })
            .collect()
    };

    let playlists = st
        .plugin_manager
        .invoke_capability(&id, "library@1", "getUserPlaylists", &[])
        .await
        .map(&tag_items)
        .unwrap_or_default();
    let liked_songs = st
        .plugin_manager
        .invoke_capability(&id, "library@1", "getLikedSongs", &[])
        .await
        .map(&tag_items)
        .unwrap_or_default();
    let albums = st
        .plugin_manager
        .invoke_capability(&id, "library@1", "getUserAlbums", &[])
        .await
        .map(&tag_items)
        .unwrap_or_default();
    let artists = st
        .plugin_manager
        .invoke_capability(&id, "library@1", "getFollowedArtists", &[])
        .await
        .map(&tag_items)
        .unwrap_or_default();
    let recent_songs = st
        .plugin_manager
        .invoke_capability(&id, "library@1", "getRecentSongs", &[json!(50)])
        .await
        .map(&tag_items)
        .unwrap_or_default();

    ok(json!({
        "sourceId": id,
        "playlists": playlists,
        "likedSongs": liked_songs,
        "albums": albums,
        "artists": artists,
        "recentSongs": recent_songs,
    }))
}
