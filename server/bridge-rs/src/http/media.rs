// 聚合推荐、聚合搜索、音频解析与防盗链票据、歌词回退、评论及详情转发路由。

use super::{builtin_media, err_resp, ok, BridgeState};
use crate::domain::models::{extract_artist_text, PluginEnableMode, QUALITY_ORDER};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Deserialize)]
pub(crate) struct RecommendQuery {
    #[serde(rename = "pluginId")]
    plugin_id: Option<String>,
}

/// 聚合推荐（同时兼容标准 recommendations@1 与旧版 recommend@1）。
pub(crate) async fn aggregate_recommend(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<RecommendQuery>,
) -> Response {
    let filter_id = q.plugin_id.unwrap_or_default();
    let sources = st.plugin_manager.list_sources();
    let plugin_ids: HashSet<String> = sources.iter().map(|s| s.id.clone()).collect();
    let mut tracks: Vec<Value> = Vec::new();
    let mut playlists: Vec<Value> = Vec::new();

    for src in sources {
        if src.mode != PluginEnableMode::Enabled {
            continue;
        }
        if !filter_id.is_empty() && src.id != filter_id && src.plugin_id != filter_id {
            continue;
        }
        let mut push_track = |mut s: Value| {
            if let Some(obj) = s.as_object_mut() {
                obj.entry("sourceId").or_insert_with(|| Value::String(src.id.clone()));
                obj.entry("sourceName").or_insert_with(|| Value::String(src.name.clone()));
            }
            tracks.push(s);
        };
        let mut push_playlist = |mut p: Value| {
            if let Some(obj) = p.as_object_mut() {
                obj.entry("sourceId").or_insert_with(|| Value::String(src.id.clone()));
                obj.entry("sourceName").or_insert_with(|| Value::String(src.name.clone()));
            }
            playlists.push(p);
        };

        if src.capabilities.iter().any(|c| c == "recommendations@1") {
            if let Ok(payload) = st
                .plugin_manager
                .invoke_capability(&src.id, "recommendations@1", "getRecommendations", &[])
                .await
            {
                if let Some(arr) = payload
                    .get("songs")
                    .or_else(|| payload.get("tracks"))
                    .and_then(|v| v.as_array())
                {
                    for s in arr {
                        push_track(s.clone());
                    }
                }
                if let Some(arr) = payload.get("playlists").and_then(|v| v.as_array()) {
                    for p in arr {
                        push_playlist(p.clone());
                    }
                }
            } else {
                if let Ok(Value::Array(arr)) = st
                    .plugin_manager
                    .invoke_capability(&src.id, "recommendations@1", "getRecommendedSongs", &[])
                    .await
                {
                    for s in arr {
                        push_track(s);
                    }
                }
                if let Ok(Value::Array(arr)) = st
                    .plugin_manager
                    .invoke_capability(&src.id, "recommendations@1", "getRecommendedPlaylists", &[])
                    .await
                {
                    for p in arr {
                        push_playlist(p);
                    }
                }
            }
        } else if src.capabilities.iter().any(|c| c == "recommend@1") {
            if let Ok(payload) = st
                .plugin_manager
                .invoke_capability(&src.id, "recommend@1", "getHome", &[])
                .await
            {
                if let Some(arr) = payload
                    .get("songs")
                    .or_else(|| payload.get("tracks"))
                    .and_then(|v| v.as_array())
                {
                    for s in arr {
                        push_track(s.clone());
                    }
                }
                if let Some(arr) = payload.get("playlists").and_then(|v| v.as_array()) {
                    for p in arr {
                        push_playlist(p.clone());
                    }
                }
            }
        }
    }

    let (builtin_tracks, (builtin_playlists, builtin_albums)) = tokio::join!(
        builtin_media::collect_builtin_recommendations(&st, &filter_id, &plugin_ids),
        builtin_media::collect_builtin_discover_shelves(&st, &filter_id, &plugin_ids),
    );
    tracks.extend(builtin_tracks);
    playlists.extend(builtin_playlists);

    ok(json!({ "tracks": tracks, "playlists": playlists, "albums": builtin_albums }))
}

#[derive(Deserialize)]
pub(crate) struct CommentsBody {
    song: Value,
    sort: Option<String>,
    limit: Option<u64>,
    offset: Option<u64>,
}

/// 评论转发（同时兼容标准 coda.comments@1 与旧版 comments@1）。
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
    let limit = body.limit.unwrap_or(20);
    let offset = body.offset.unwrap_or(0);
    let sort = body.sort.unwrap_or_else(|| "hot".to_string());

    if let Some((items, total)) =
        builtin_media::resolve_builtin_comments(&st, &source_id, &body.song, &sort, limit, offset).await
    {
        return ok(json!({ "items": items, "total": total, "hasMore": total > (items.len() as u64) }));
    }

    let Some(rt) = st.plugin_manager.get_source_runtime(&source_id) else {
        return ok(json!({ "items": [], "total": 0, "hasMore": false }));
    };

    let raw = if rt.capabilities.iter().any(|c| c == "coda.comments@1") {
        st.plugin_manager
            .invoke_capability(
                &source_id,
                "coda.comments@1",
                "getComments",
                &[body.song, Value::String(sort), Value::from(offset), Value::from(limit)],
            )
            .await
            .ok()
    } else if rt.capabilities.iter().any(|c| c == "comments@1") {
        st.plugin_manager
            .invoke_capability(
                &source_id,
                "comments@1",
                "getSongComments",
                &[body.song, Value::from(limit), Value::from(offset)],
            )
            .await
            .ok()
    } else {
        None
    };

    if let Some(page) = raw {
        let items = page
            .get("items")
            .or_else(|| page.get("comments"))
            .or_else(|| page.get("hotComments"))
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        return ok(json!({
            "items": items,
            "total": page.get("total").cloned().unwrap_or(Value::Null),
            "hasMore": page.get("hasMore").and_then(|v| v.as_bool()).unwrap_or(false),
        }));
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

/// 歌单/专辑/歌手详情转发（优先内置合规适配器，其次兼容外部插件 catalog@1 与旧版能力）。
pub(crate) async fn resolve_detail(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<DetailBody>,
) -> Response {
    if let Some(detail) = builtin_media::resolve_builtin_detail(
        &st,
        &body.source_id,
        &body.kind,
        &body.id,
        body.name.as_deref(),
        body.artist.as_deref(),
    )
    .await
    {
        return ok(json!({ "detail": detail }));
    }
    let Some(rt) = st.plugin_manager.get_source_runtime(&body.source_id) else {
        return ok(json!({ "detail": null }));
    };
    let (legacy_cap, method) = match body.kind.as_str() {
        "playlist" => ("playlist@1", "getPlaylistDetail"),
        "album" => ("album@1", "getAlbumDetail"),
        "artist" => ("artist@1", "getArtistDetail"),
        _ => return err_resp(StatusCode::BAD_REQUEST, "未知详情类型 kind"),
    };

    let detail = if rt.capabilities.iter().any(|c| c == "catalog@1") {
        let entity_arg = json!({ "id": body.id, "sourceId": body.source_id });
        st.plugin_manager
            .invoke_capability(&body.source_id, "catalog@1", method, &[entity_arg])
            .await
            .ok()
    } else if rt.capabilities.iter().any(|c| c == legacy_cap) {
        st.plugin_manager
            .invoke_capability(&body.source_id, legacy_cap, method, &[Value::String(body.id)])
            .await
            .ok()
    } else {
        None
    };

    ok(json!({ "detail": detail }))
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

    let targets: Vec<_> = st
        .plugin_manager
        .list_sources()
        .into_iter()
        .filter(|s| s.mode == PluginEnableMode::Enabled && s.capabilities.iter().any(|c| c == "search@1"))
        .filter(|s| filter_ids.is_empty() || filter_ids.contains(&s.id))
        .collect();
    let plugin_ids: HashSet<String> = targets.iter().map(|s| s.id.clone()).collect();

    let mut handles = Vec::new();
    for src in targets {
        let st_cl = st.clone();
        let kw = body.keyword.clone();
        handles.push(tokio::spawn(async move {
            match st_cl
                .plugin_manager
                .invoke_capability(
                    &src.id,
                    "search@1",
                    method,
                    &[Value::String(kw), Value::from(limit), Value::from(offset)],
                )
                .await
            {
                Ok(page) => {
                    let items: Vec<Value> = page
                        .get("items")
                        .and_then(|v| v.as_array())
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .map(|mut item| {
                            if let Some(obj) = item.as_object_mut() {
                                obj.insert("sourceId".to_string(), Value::String(src.id.clone()));
                            }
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
                Err(err) => json!({
                    "sourceId": src.id,
                    "sourceName": src.name,
                    "items": [],
                    "error": err,
                }),
            }
        }));
    }

    let mut results = Vec::new();
    for h in handles {
        if let Ok(bucket) = h.await {
            results.push(bucket);
        }
    }
    let builtin_buckets = builtin_media::collect_builtin_search(
        &st,
        &body.keyword,
        stype,
        limit,
        offset,
        &filter_ids,
        &plugin_ids,
    )
    .await;
    results.extend(builtin_buckets);
    ok(json!({ "results": results }))
}

#[derive(Deserialize)]
pub(crate) struct PlaybackBody {
    song: Value,
    quality: Option<String>,
}

fn attach_proxy_ticket(st: &BridgeState, audio: &mut Value) {
    let Some(obj) = audio.as_object_mut() else {
        return;
    };
    let Some(url) = obj.get("url").and_then(|v| v.as_str()).map(|s| s.to_string()) else {
        return;
    };
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return;
    }
    let mut map: HashMap<String, String> = HashMap::new();
    if let Some(hdrs) = obj.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in hdrs {
            if let Some(s) = v.as_str() {
                map.insert(k.clone(), s.to_string());
            }
        }
    }
    let ticket = st.proxy_tickets.issue(url, map);
    obj.insert(
        "proxiedUrl".to_string(),
        Value::String(format!("/api/proxy/audio?ticket={ticket}")),
    );
}

pub(crate) async fn resolve_playback(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<PlaybackBody>,
) -> Response {
    let requested = body.quality.unwrap_or_else(|| "lossless".to_string());
    let source_id = body.song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("");

    // 1. 优先歌曲原来源插件，按音质阶梯自动降级
    if let Some(rt) = st.plugin_manager.get_source_runtime(source_id) {
        if rt.capabilities.iter().any(|c| c == "playback.audio@1") {
            let idx = QUALITY_ORDER
                .iter()
                .position(|&q| q == requested.as_str())
                .unwrap_or(3);
            let mut tiers: Vec<String> = vec![requested.clone()];
            for &lower in QUALITY_ORDER[..idx].iter().rev() {
                if lower != requested {
                    tiers.push(lower.to_string());
                }
            }
            for tier in tiers {
                if let Ok(mut audio) = st
                    .plugin_manager
                    .invoke_capability(
                        source_id,
                        "playback.audio@1",
                        "getAudioSource",
                        &[body.song.clone(), Value::String(tier.clone())],
                    )
                    .await
                {
                    if audio.get("url").and_then(|v| v.as_str()).map(|u| !u.is_empty()).unwrap_or(false) {
                        if let Some(obj) = audio.as_object_mut() {
                            obj.entry("quality").or_insert_with(|| Value::String(tier));
                            obj.insert("resolvedBy".to_string(), Value::String(rt.name.clone()));
                        }
                        attach_proxy_ticket(&st, &mut audio);
                        return ok(json!({ "audio": audio }));
                    }
                }
            }
        }
    }

    // 1.5 内置多平台合规适配器音频流解析：若原平台仅有 30s 试听片段或无访客流，自动合规匹配其他已启用平台的完整公开音频
    let primary_builtin =
        builtin_media::resolve_builtin_audio(&st, source_id, &body.song, &requested).await;
    if let Some(mut builtin_audio) = primary_builtin.clone() {
        if !builtin_media::is_trial_audio(&builtin_audio) {
            attach_proxy_ticket(&st, &mut builtin_audio);
            return ok(json!({ "audio": builtin_audio }));
        }
        if let Some(mut full_audio) = builtin_media::resolve_builtin_cross_platform(
            &st,
            source_id,
            &body.song,
            &requested,
            true,
        )
        .await
        {
            attach_proxy_ticket(&st, &mut full_audio);
            return ok(json!({ "audio": full_audio }));
        }
        attach_proxy_ticket(&st, &mut builtin_audio);
        return ok(json!({ "audio": builtin_audio }));
    }
    if let Some(mut fallback_audio) = builtin_media::resolve_builtin_cross_platform(
        &st,
        source_id,
        &body.song,
        &requested,
        false,
    )
    .await
    {
        attach_proxy_ticket(&st, &mut fallback_audio);
        return ok(json!({ "audio": fallback_audio }));
    }

    // 2. 支持 foreignSongs 的跨源换源插件
    for src in st.plugin_manager.list_foreign_playback_sources(source_id) {
        let artists_vec: Vec<Value> = extract_artist_text(&body.song)
            .split(" / ")
            .map(|s| Value::String(s.to_string()))
            .collect();
        let album_str = body
            .song
            .get("album")
            .and_then(|a| a.as_str().or_else(|| a.get("name").and_then(|n| n.as_str())))
            .unwrap_or("");
        let foreign_song = json!({
            "source": source_id,
            "id": body.song.get("id").cloned().unwrap_or(Value::Null),
            "data": body.song.get("data").cloned().unwrap_or(Value::Null),
            "title": body.song.get("title").cloned().unwrap_or(Value::String(String::new())),
            "artists": artists_vec,
            "album": album_str,
            "durationMs": body.song.get("durationMs").cloned().unwrap_or(Value::from(0)),
        });
        if let Ok(mut audio) = st
            .plugin_manager
            .invoke_capability(
                &src.source_id,
                "playback.audio@1",
                "getAudioSource",
                &[foreign_song, Value::String(requested.clone())],
            )
            .await
        {
            if audio.get("url").and_then(|v| v.as_str()).map(|u| !u.is_empty()).unwrap_or(false) {
                if let Some(obj) = audio.as_object_mut() {
                    obj.insert("resolvedBy".to_string(), Value::String(src.name));
                }
                attach_proxy_ticket(&st, &mut audio);
                return ok(json!({ "audio": audio }));
            }
        }
    }

    // 3. 洛雪自定义音源脚本回退
    if let Some(mut lx_audio) = st.lx_manager.resolve_url(&body.song, &requested).await {
        attach_proxy_ticket(&st, &mut lx_audio);
        return ok(json!({ "audio": lx_audio }));
    }

    err_resp(StatusCode::NOT_FOUND, "未能从已启用的插件或自定义音源解析到可用音频流")
}

#[derive(Deserialize)]
pub(crate) struct LyricsBody {
    song: Value,
    #[serde(rename = "allowCommunityFallback")]
    allow_community_fallback: Option<bool>,
}

pub(crate) async fn resolve_lyrics(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<LyricsBody>,
) -> Response {
    let source_id = body.song.get("sourceId").and_then(|v| v.as_str()).unwrap_or("");
    if let Some(rt) = st.plugin_manager.get_source_runtime(source_id) {
        if rt.capabilities.iter().any(|c| c == "lyrics@1") {
            if let Ok(mut payload) = st
                .plugin_manager
                .invoke_capability(source_id, "lyrics@1", "getLyrics", &[body.song.clone()])
                .await
            {
                let has_content = payload.get("instrumental").and_then(|v| v.as_bool()).unwrap_or(false)
                    || payload.get("lrc").and_then(|v| v.as_str()).map(|s| !s.is_empty()).unwrap_or(false)
                    || payload
                        .get("main")
                        .and_then(|m| m.get("text"))
                        .and_then(|v| v.as_str())
                        .map(|s| !s.is_empty())
                        .unwrap_or(false);
                if has_content {
                    if let Some(obj) = payload.as_object_mut() {
                        obj.insert("provider".to_string(), Value::String(rt.name));
                    }
                    return ok(json!({ "lyrics": payload }));
                }
            }
        }
    }

    if body.allow_community_fallback.unwrap_or(true) {
        if let Some(ttml) = builtin_media::fetch_amll_ttml_lyrics(&st.http_client, source_id, &body.song).await {
            return ok(json!({ "lyrics": ttml }));
        }
    }

    if let Some(builtin_lyrics) = builtin_media::resolve_builtin_lyrics(&st, source_id, &body.song).await {
        return ok(json!({ "lyrics": builtin_lyrics }));
    }

    if body.allow_community_fallback.unwrap_or(true) {
        if let Some(fallback) = builtin_media::fetch_community_lyrics(&st.http_client, &body.song).await {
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

/// 获取指定平台或聚合多平台的实时热门搜索词（每次随机洗牌返回）。
pub(crate) async fn hot_search_keywords(
    State(st): State<Arc<BridgeState>>,
    Query(q): Query<HotSearchQuery>,
) -> Response {
    let source_id = q.source_id.unwrap_or_else(|| "aggregate".to_string());
    let keywords = if st.builtin_enabled {
        st.providers
            .hot_search_keywords(&st.http_client, &source_id)
            .await
    } else {
        Vec::new()
    };
    ok(json!({
        "sourceId": source_id,
        "keywords": keywords,
    }))
}
