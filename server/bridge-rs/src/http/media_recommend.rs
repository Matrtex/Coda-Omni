// 推荐按平台并发拉取，共享总截止时间，兼容整包交错排序和逐源 NDJSON 流式返回。

use super::media::{rewrite_item_cover_proxy, shuffle_slice};
use super::{ok, BridgeState};
use crate::domain::models::{ActiveSourceSummary, PluginEnableMode};
use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use futures_util::stream::{self, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::{timeout_at, Instant};

const RECOMMEND_BUDGET: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
pub(crate) struct RecommendQuery {
    #[serde(rename = "pluginId")]
    plugin_id: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Shelf {
    source_id: String,
    failed: bool,
    tracks: Vec<Value>,
    playlists: Vec<Value>,
    albums: Vec<Value>,
}

fn targets(st: &BridgeState, q: RecommendQuery) -> Vec<ActiveSourceSummary> {
    let id = q.plugin_id.unwrap_or_default();
    st.plugin_manager
        .list_sources()
        .into_iter()
        .filter(|s| s.mode == PluginEnableMode::Enabled)
        .filter(|s| id.is_empty() || id.eq_ignore_ascii_case("aggregate") || s.id == id || s.plugin_id == id)
        .filter(|s| {
            s.capabilities
                .iter()
                .any(|c| matches!(c.as_str(), "recommendations@1" | "recommend@1"))
        })
        .collect()
}

fn take_list(value: &mut Value) -> Vec<Value> {
    match value.take() {
        Value::Array(list) => list,
        _ => Vec::new(),
    }
}

async fn load_shelf(st: Arc<BridgeState>, src: ActiveSourceSummary, deadline: Instant) -> Shelf {
    let modern = src.capabilities.iter().any(|c| c == "recommendations@1");
    let capability = if modern { "recommendations@1" } else { "recommend@1" };
    let call = |method: &'static str| async {
        if Instant::now() >= deadline {
            return None;
        }
        timeout_at(
            deadline,
            st.plugin_manager.invoke_capability(&src.id, capability, method, &[]),
        )
        .await
        .ok()?
        .ok()
    };
    let mut tracks = Vec::new();
    let mut playlists = Vec::new();
    let mut albums = Vec::new();
    // 有效的空数组表示平台明确没有推荐，超时或方法出错则保留客户端上一次结果。
    let mut failed = true;
    if let Some(mut payload) = call(if modern { "getRecommendations" } else { "getHome" }).await {
        if let Some(obj) = payload.as_object_mut() {
            let key = if obj.contains_key("songs") { "songs" } else { "tracks" };
            failed = ![key, "playlists", "albums"]
                .iter()
                .any(|field| obj.get(*field).is_some_and(Value::is_array));
            tracks = obj.get_mut(key).map(take_list).unwrap_or_default();
            playlists = obj.get_mut("playlists").map(take_list).unwrap_or_default();
            albums = obj.get_mut("albums").map(take_list).unwrap_or_default();
        }
    } else if modern {
        // 兼容只实现分项方法的插件，剩余时间耗尽后不再排入额外调用。
        if let Some(Value::Array(items)) = call("getRecommendedSongs").await {
            tracks = items;
            failed = false;
        }
        if let Some(Value::Array(items)) = call("getRecommendedPlaylists").await {
            playlists = items;
            failed = false;
        }
    }
    for item in tracks.iter_mut().chain(&mut playlists).chain(&mut albums) {
        if let Some(obj) = item.as_object_mut() {
            obj.entry("sourceId").or_insert_with(|| Value::String(src.id.clone()));
            obj.entry("sourceName")
                .or_insert_with(|| Value::String(src.name.clone()));
        }
        rewrite_item_cover_proxy(item);
    }
    shuffle_slice(&mut tracks);
    shuffle_slice(&mut albums);
    let (mut personal, mut general): (Vec<_>, Vec<_>) = playlists
        .into_iter()
        .partition(|p| p.get("isPersonalized").and_then(Value::as_bool).unwrap_or(false));
    shuffle_slice(&mut general);
    personal.extend(general);
    Shelf {
        source_id: src.id,
        failed,
        tracks,
        playlists: personal,
        albums,
    }
}

fn interleave(buckets: Vec<Vec<Value>>) -> Vec<Value> {
    let mut buckets: Vec<_> = buckets.into_iter().map(Vec::into_iter).collect();
    let mut merged = Vec::new();
    while !buckets.is_empty() {
        merged.extend(buckets.iter_mut().filter_map(Iterator::next));
        buckets.retain(|bucket| bucket.len() != 0);
    }
    merged
}

pub(crate) async fn aggregate_recommend(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<RecommendQuery>,
) -> Response {
    let deadline = Instant::now() + RECOMMEND_BUDGET;
    let tasks = targets(&st, q)
        .into_iter()
        .map(|src| load_shelf(st.clone(), src, deadline));
    let mut tracks = Vec::new();
    let mut playlists = Vec::new();
    let mut albums = Vec::new();
    for shelf in futures_util::future::join_all(tasks).await {
        tracks.push(shelf.tracks);
        playlists.push(shelf.playlists);
        albums.push(shelf.albums);
    }
    ok(json!({
        "tracks": interleave(tracks),
        "playlists": interleave(playlists),
        "albums": interleave(albums),
    }))
}

pub(crate) async fn recommend_stream(State(st): State<Arc<BridgeState>>, Query(q): Query<RecommendQuery>) -> Response {
    let deadline = Instant::now() + RECOMMEND_BUDGET;
    let sources = targets(&st, q);
    let count = sources.len().max(1);
    // 由响应体持有请求，客户端断开时同步取消未完成的等待。
    let lines = stream::iter(sources)
        .map(move |src| load_shelf(st.clone(), src, deadline))
        .buffer_unordered(count)
        .map(|shelf| {
            let mut line = serde_json::to_vec(&shelf)?;
            line.push(b'\n');
            Ok::<_, serde_json::Error>(line)
        });
    (
        [
            (header::CONTENT_TYPE, "application/x-ndjson; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(lines),
    )
        .into_response()
}
