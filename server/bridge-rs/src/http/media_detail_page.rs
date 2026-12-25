// 歌单、专辑与歌手歌曲/专辑严格单源分页详情路由：优先调用插件分页方法，旧插件自动切片回退。

use super::{err_resp, media, ok, BridgeState};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;

const DETAIL_PAGE_TIMEOUT_MS: u64 = 10_000;
const ARTIST_META_ENRICH_TIMEOUT_MS: u64 = 2_500;
const DETAIL_PAGE_CACHE_TTL_SECS: u64 = 300;

#[derive(Deserialize)]
pub(crate) struct DetailPageBody {
    #[serde(rename = "sourceId")]
    source_id: String,
    kind: String,
    id: String,
    name: Option<String>,
    artist: Option<String>,
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
    #[serde(default)]
    refresh: bool,
}

fn page_spec(kind: &str) -> Option<(&'static str, &'static str, &'static [&'static str], usize)> {
    match kind {
        "playlist" => Some(("getPlaylistTracksPage", "playlist", &["items", "tracks", "songs"], 50)),
        "artist_songs" => Some(("getArtistSongs", "artist", &["items", "hotSongs", "songs", "tracks", "list"], 50)),
        "artist_albums" => Some(("getArtistAlbums", "artist", &["items", "albums"], 30)),
        "album" => Some(("getAlbumTracksPage", "album", &["items", "songs", "tracks"], 50)),
        _ => None,
    }
}

fn extract_items(raw: &Value, fields: &[&str]) -> Option<Vec<Value>> {
    fields.iter().find_map(|key| raw.get(*key).and_then(Value::as_array).cloned())
}

fn first_non_empty<'a>(values: &[Option<&'a str>]) -> &'a str {
    values
        .iter()
        .flatten()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .unwrap_or("")
}

fn extract_meta(raw: &Value, kind: &str) -> Value {
    let artist = raw.get("artist");
    let cover = media::normalize_image_url(first_non_empty(&[
        raw.get("avatarUrl").and_then(Value::as_str),
        artist.and_then(|a| a.get("avatarUrl")).and_then(Value::as_str),
        artist.and_then(|a| a.get("coverUrl")).and_then(Value::as_str),
        raw.get("coverUrl").and_then(Value::as_str),
        raw.get("picUrl").and_then(Value::as_str),
        raw.get("imgUrl").and_then(Value::as_str),
        raw.get("pic").and_then(Value::as_str),
    ]));
    let name = first_non_empty(&[
        artist.and_then(|a| a.get("name")).and_then(Value::as_str),
        raw.get("name").and_then(Value::as_str),
    ]);
    let description = first_non_empty(&[
        raw.get("briefDesc").and_then(Value::as_str),
        raw.get("description").and_then(Value::as_str),
        artist.and_then(|a| a.get("description")).and_then(Value::as_str),
        raw.get("bio").and_then(Value::as_str),
    ]);
    let track_count = raw
        .get("trackCount")
        .or_else(|| raw.get("musicSize"))
        .or_else(|| raw.get("total"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if matches!(kind, "playlist" | "artist_songs" | "artist_albums" | "album") {
        json!({
            "name": name,
            "coverUrl": cover,
            "description": description,
            "trackCount": track_count,
        })
    } else {
        json!({})
    }
}

fn merge_missing_meta(primary: &mut Value, fallback: &Value) {
    let (Some(dst), Some(src)) = (primary.as_object_mut(), fallback.as_object()) else {
        return;
    };
    for key in ["name", "coverUrl", "description"] {
        let missing = dst
            .get(key)
            .and_then(Value::as_str)
            .map_or(true, |s| s.trim().is_empty());
        if missing {
            if let Some(val) = src.get(key).and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                dst.insert(key.to_string(), Value::String(val.to_string()));
            }
        }
    }
}

/// 严格路由至指定平台 sourceId，绝不静默跨平台替代，保证歌手曲库与歌单分页身份一致。
pub(crate) async fn resolve_detail_page(
    State(st): State<Arc<BridgeState>>,
    Json(body): Json<DetailPageBody>,
) -> Response {
    let Some((paged_method, detail_kind, fields, default_limit)) = page_spec(&body.kind) else {
        return err_resp(StatusCode::BAD_REQUEST, "未知分页详情类型 kind");
    };
    let source_id = body.source_id.trim().to_string();
    let Some(rt) = st.plugin_manager.get_source_runtime(&source_id) else {
        return err_resp(StatusCode::NOT_FOUND, format!("音源未启用或不存在: {source_id}"));
    };
    let src_name = rt.name.clone();
    let limit = body.limit.unwrap_or(default_limit).clamp(1, 200);
    let offset = body.offset;
    let scope = st.auth_store.scope(&source_id);
    let epoch = if body.kind == "playlist" {
        st.auth_store.get(&source_id).map(|s| s.updated_at).unwrap_or(0)
    } else {
        0
    };
    let scope_prefix = format!(
        "detailpage:{}:{}:{}:{}:",
        body.kind,
        source_id.to_ascii_lowercase(),
        epoch,
        body.id.trim()
    );
    let cache_key = format!(
        "{scope_prefix}{}:{}:{}:{}",
        body.name.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
        body.artist.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
        offset,
        limit
    );
    if body.refresh {
        st.media_cache.remove_prefix(&scope_prefix);
    } else if let Some(cached) = st.media_cache.get(&cache_key) {
        return ok(cached);
    }

    let entity = json!({
        "id": body.id.trim(),
        "sourceId": source_id,
        "name": body.name.as_deref().unwrap_or(""),
        "artist": body.artist.as_deref().unwrap_or(""),
    });

    let mut primary_timed_out = false;
    let mut primary_empty_fallback: Option<Value> = None;

    // 1. 优先调用现代插件分页方法 catalog@1.{paged_method}(entity, offset, limit)
    if rt.capabilities.iter().any(|c| c == "catalog@1") {
        let called = tokio::time::timeout(
            Duration::from_millis(DETAIL_PAGE_TIMEOUT_MS),
            st.plugin_manager.invoke_capability(
                &source_id,
                "catalog@1",
                paged_method,
                &[entity, json!(offset), json!(limit), json!(body.refresh)],
            ),
        )
        .await;
        match called {
            Ok(Ok(raw)) => {
                if let Some(mut items) = extract_items(&raw, fields) {
                    let mut meta = extract_meta(&raw, &body.kind);
                    // 歌手歌曲首页若分页接口返回空列表，尝试回退 getArtistDetail 补齐热门曲目，避免酷狗等源空列表落库。
                    if body.kind == "artist_songs" && offset == 0 && items.is_empty() {
                        primary_empty_fallback = Some(meta);
                    } else {
                        for item in &mut items {
                            media::tag_and_rewrite_item(item, &source_id, &src_name);
                        }
                        let count = items.len();
                        let next_offset = raw
                            .get("nextOffset")
                            .and_then(Value::as_u64)
                            .map(|v| v as usize)
                            .unwrap_or(offset.saturating_add(count));
                        let total = raw
                            .get("total")
                            .or_else(|| raw.get("trackCount"))
                            .and_then(Value::as_u64)
                            .map(|v| v as usize)
                            .unwrap_or(next_offset)
                            .max(next_offset);
                        let has_more = raw
                            .get("hasMore")
                            .and_then(Value::as_bool)
                            .unwrap_or(count > 0 && next_offset < total);
                        let need_artist_cover = body.kind == "artist_songs"
                            && offset == 0
                            && meta
                                .get("coverUrl")
                                .and_then(Value::as_str)
                                .map_or(true, |s| s.trim().is_empty());
                        if need_artist_cover {
                            let full_key = format!(
                                "detail:artist:{}:0:{}:{}:{}",
                                source_id.to_ascii_lowercase(),
                                body.id.trim(),
                                body.name.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
                                body.artist.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
                            );
                            let detail_opt = if let Some(cached) =
                                (!body.refresh).then(|| st.media_cache.get(&full_key)).flatten()
                            {
                                Some(cached)
                            } else {
                                let fetched = tokio::time::timeout(
                                    Duration::from_millis(ARTIST_META_ENRICH_TIMEOUT_MS),
                                    media::invoke_detail_on_source(
                                        &st,
                                        &source_id,
                                        "artist",
                                        body.id.trim(),
                                        body.name.as_deref(),
                                        body.artist.as_deref(),
                                    ),
                                )
                                .await
                                .ok()
                                .flatten();
                                if let Some(ref d) = fetched {
                                    st.media_cache.insert_scoped(
                                        full_key,
                                        d.clone(),
                                        Duration::from_secs(DETAIL_PAGE_CACHE_TTL_SECS),
                                        scope.clone(),
                                    );
                                }
                                fetched
                            };
                            if let Some(detail) = detail_opt {
                                let fallback = extract_meta(&detail, "artist_songs");
                                merge_missing_meta(&mut meta, &fallback);
                            }
                        }
                        let payload = json!({
                            "sourceId": source_id,
                            "kind": body.kind,
                            "id": body.id.trim(),
                            "items": items,
                            "total": total,
                            "offset": offset,
                            "limit": limit,
                            "nextOffset": next_offset,
                            "hasMore": has_more,
                            "meta": meta,
                        });
                        if !items.is_empty() || offset > 0 {
                            st.media_cache.insert_scoped(
                                cache_key,
                                payload.clone(),
                                Duration::from_secs(DETAIL_PAGE_CACHE_TTL_SECS),
                                scope.clone(),
                            );
                        }
                        return super::scoped_response(&scope, payload);
                    }
                }
            }
            Ok(Err(_)) => {}
            Err(_) => {
                primary_timed_out = true;
            }
        }
    }

    // 2. 旧插件自动回退：复用同源完整详情缓存切片，保证接口行为完全一致
    let full_key = format!(
        "detail:{detail_kind}:{}:{}:{}:{}:{}",
        source_id.to_ascii_lowercase(),
        epoch,
        body.id.trim(),
        body.name.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
        body.artist.as_deref().unwrap_or("").trim().to_ascii_lowercase(),
    );
    let detail_opt = if let Some(cached) = (!body.refresh).then(|| st.media_cache.get(&full_key)).flatten() {
        Some(cached)
    } else {
        let fetched = media::invoke_detail_on_source(
            &st,
            &source_id,
            detail_kind,
            body.id.trim(),
            body.name.as_deref(),
            body.artist.as_deref(),
        )
        .await;
        if let Some(ref d) = fetched {
            if detail_kind != "playlist" || media::playlist_complete(d) {
                st.media_cache
                    .insert_scoped(full_key, d.clone(), Duration::from_secs(DETAIL_PAGE_CACHE_TTL_SECS), scope.clone());
            }
        }
        fetched
    };

    let Some(detail) = detail_opt else {
        if let Some(meta) = primary_empty_fallback {
            return super::scoped_response(
                &scope,
                json!({
                    "sourceId": source_id,
                    "kind": body.kind,
                    "id": body.id.trim(),
                    "items": [],
                    "total": 0,
                    "offset": offset,
                    "limit": limit,
                    "nextOffset": offset,
                    "hasMore": false,
                    "meta": meta,
                }),
            );
        }
        if primary_timed_out {
            return err_resp(
                StatusCode::GATEWAY_TIMEOUT,
                format!("{src_name} 详情加载超时，请稍后重试"),
            );
        }
        return err_resp(
            StatusCode::BAD_GATEWAY,
            format!("{src_name} 暂时无法加载详情内容，请稍后重试"),
        );
    };

    let mut all = extract_items(&detail, fields).unwrap_or_default();
    for item in &mut all {
        media::tag_and_rewrite_item(item, &source_id, &src_name);
    }
    let total = all.len();
    let start = offset.min(total);
    let end = start.saturating_add(limit).min(total);
    let slice = all[start..end].to_vec();
    let mut meta = extract_meta(&detail, &body.kind);
    if let Some(primary_meta) = primary_empty_fallback {
        merge_missing_meta(&mut meta, &primary_meta);
    }
    let payload = json!({
        "sourceId": source_id,
        "kind": body.kind,
        "id": body.id.trim(),
        "items": slice,
        "total": total,
        "offset": start,
        "limit": limit,
        "nextOffset": end,
        "hasMore": end < total,
        "meta": meta,
    });
    if !slice.is_empty() || offset > 0 {
        st.media_cache.insert_scoped(
            cache_key,
            payload.clone(),
            Duration::from_secs(DETAIL_PAGE_CACHE_TTL_SECS),
            scope.clone(),
        );
    }
    super::scoped_response(&scope, payload)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_meta_preserves_artist_portrait_and_description() {
        let raw = json!({
            "artist": {
                "name": "示例歌手",
                "avatarUrl": "http://img.example.test/softhead/{size}/p.jpg",
                "description": "简介文本"
            },
            "musicSize": 120
        });
        let meta = extract_meta(&raw, "artist_songs");
        assert_eq!(meta["name"], "示例歌手");
        assert_eq!(meta["coverUrl"], "http://img.example.test/softhead/400/p.jpg");
        assert_eq!(meta["description"], "简介文本");
        assert_eq!(meta["trackCount"], 120);

        let mut sparse = extract_meta(&json!({"items": []}), "artist_songs");
        assert_eq!(sparse["coverUrl"], "");
        merge_missing_meta(&mut sparse, &meta);
        assert_eq!(sparse["coverUrl"], "http://img.example.test/softhead/400/p.jpg");
        assert_eq!(sparse["description"], "简介文本");
    }
}
