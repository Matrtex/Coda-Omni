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

fn find_str_in<'a>(containers: &[Option<&'a Value>], keys: &[&str]) -> &'a str {
    for container in containers.iter().flatten() {
        for key in keys {
            if let Some(val) = container.get(*key).and_then(Value::as_str) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return trimmed;
                }
            }
        }
        if let Some(artwork_url) = container
            .get("artwork")
            .and_then(|a| a.get("url"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if keys.contains(&"coverUrl") {
                return artwork_url;
            }
        }
    }
    ""
}

fn find_u64_in(containers: &[Option<&Value>], keys: &[&str]) -> u64 {
    for container in containers.iter().flatten() {
        for key in keys {
            if let Some(n) = container.get(*key).and_then(Value::as_u64) {
                if n > 0 {
                    return n;
                }
            }
        }
    }
    0
}

fn extract_meta(raw: &Value, kind: &str) -> Value {
    if !matches!(kind, "playlist" | "artist_songs" | "artist_albums" | "album") {
        return json!({});
    }
    let meta_obj = raw.get("meta");
    let artist = raw.get("artist");
    let playlist = raw.get("playlist");
    let album = raw.get("album");
    let info = raw.get("info");
    let containers = match kind {
        "artist_songs" | "artist_albums" => [meta_obj, artist, Some(raw), info, playlist, album],
        "album" => [meta_obj, album, Some(raw), info, artist, playlist],
        _ => [meta_obj, playlist, Some(raw), info, album, artist],
    };

    let raw_cover = find_str_in(
        &containers,
        &[
            "avatarUrl",
            "coverUrl",
            "coverImgUrl",
            "artworkUrl",
            "picUrl",
            "imgUrl",
            "img",
            "pic",
            "logo",
            "avatar",
            "face",
            "sizable_avatar",
            "sizable_cover",
        ],
    );
    let referer = find_str_in(&containers, &["coverReferer", "avatarReferer"]);
    let normalized_cover = media::normalize_image_url(raw_cover);
    let cover = if !referer.is_empty()
        && (normalized_cover.starts_with("http://") || normalized_cover.starts_with("https://"))
    {
        format!(
            "/api/proxy/image?url={}&referer={}",
            urlencoding::encode(&normalized_cover),
            urlencoding::encode(referer)
        )
    } else {
        normalized_cover
    };
    let name = find_str_in(&containers, &["name", "title"]);
    let description = find_str_in(
        &containers,
        &["briefDesc", "description", "bio", "intro", "desc", "summary", "profile"],
    );
    let total = find_u64_in(
        &containers,
        &["total", "trackCount", "musicSize", "songCount", "size", "albumSize"],
    );
    json!({
        "name": name,
        "coverUrl": cover,
        "description": description,
        "bio": description,
        "trackCount": total,
        "total": total,
    })
}

fn finalize_meta(meta: &mut Value, total: usize, items: &[Value], kind: &str) {
    let Some(obj) = meta.as_object_mut() else {
        return;
    };
    let cur_total = obj
        .get("total")
        .or_else(|| obj.get("trackCount"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let effective_total = cur_total.max(total as u64);
    obj.insert("total".to_string(), json!(effective_total));
    obj.insert("trackCount".to_string(), json!(effective_total));

    let desc = first_non_empty(&[
        obj.get("description").and_then(Value::as_str),
        obj.get("bio").and_then(Value::as_str),
    ])
    .to_string();
    obj.insert("description".to_string(), Value::String(desc.clone()));
    obj.insert("bio".to_string(), Value::String(desc));

    let cover_missing = obj
        .get("coverUrl")
        .and_then(Value::as_str)
        .is_none_or(|s| s.trim().is_empty());
    if cover_missing && matches!(kind, "album" | "playlist") {
        if let Some(first_cover) = items.iter().find_map(|item| {
            item.get("coverUrl")
                .or_else(|| item.get("picUrl"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        }) {
            obj.insert("coverUrl".to_string(), Value::String(first_cover.to_string()));
        }
    }
}

fn merge_missing_meta(primary: &mut Value, fallback: &Value) {
    let (Some(dst), Some(src)) = (primary.as_object_mut(), fallback.as_object()) else {
        return;
    };
    for key in ["name", "coverUrl", "description", "bio"] {
        let missing = dst
            .get(key)
            .and_then(Value::as_str)
            .is_none_or(|s| s.trim().is_empty());
        if missing {
            if let Some(val) = src
                .get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                dst.insert(key.to_string(), Value::String(val.to_string()));
            }
        }
    }
    for key in ["total", "trackCount"] {
        let zero = dst.get(key).and_then(Value::as_u64).unwrap_or(0) == 0;
        if zero {
            if let Some(n) = src.get(key).and_then(Value::as_u64).filter(|&n| n > 0) {
                dst.insert(key.to_string(), json!(n));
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
                        let need_artist_meta = matches!(body.kind.as_str(), "artist_songs" | "artist_albums")
                            && offset == 0
                            && (meta
                                .get("coverUrl")
                                .and_then(Value::as_str)
                                .is_none_or(|s| s.trim().is_empty())
                                || meta
                                    .get("description")
                                    .and_then(Value::as_str)
                                    .is_none_or(|s| s.trim().is_empty()));
                        if need_artist_meta {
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
                                let fallback = extract_meta(&detail, &body.kind);
                                merge_missing_meta(&mut meta, &fallback);
                            }
                        }
                        finalize_meta(&mut meta, total, &items, &body.kind);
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
        let mut fetched = media::invoke_detail_on_source(
            &st,
            &source_id,
            detail_kind,
            body.id.trim(),
            body.name.as_deref(),
            body.artist.as_deref(),
        )
        .await;
        if detail_kind == "album"
            && offset == 0
            && fetched.as_ref().is_none_or(|d| !super::album_fallback::detail_has_tracks(d))
        {
            if let Some(alt) = super::album_fallback::resolve_album_by_same_source_search(
                &st,
                &source_id,
                body.id.trim(),
                body.name.as_deref(),
                body.artist.as_deref(),
            )
            .await
            {
                fetched = Some(alt);
            }
        }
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
    finalize_meta(&mut meta, total, &slice, &body.kind);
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
        assert_eq!(meta["bio"], "简介文本");
        assert_eq!(meta["trackCount"], 120);
        assert_eq!(meta["total"], 120);

        let mut sparse = extract_meta(&json!({"items": []}), "artist_songs");
        assert_eq!(sparse["coverUrl"], "");
        merge_missing_meta(&mut sparse, &meta);
        assert_eq!(sparse["coverUrl"], "http://img.example.test/softhead/400/p.jpg");
        assert_eq!(sparse["description"], "简介文本");
        assert_eq!(sparse["bio"], "简介文本");
        assert_eq!(sparse["total"], 120);
    }

    #[test]
    fn extract_meta_normalizes_all_platform_shapes_and_placeholders() {
        // Apple Music 风格嵌套 album + artwork.{w}x{h} + protocol-relative
        let apple_album = json!({
            "album": {
                "title": "Midnights",
                "artwork": { "url": "//is1-ssl.mzstatic.com/image/thumb/a/{w}x{h}bb.jpg" },
                "summary": "Studio album",
                "size": 13
            }
        });
        let m1 = extract_meta(&apple_album, "album");
        assert_eq!(m1["name"], "Midnights");
        assert_eq!(
            m1["coverUrl"],
            "https://is1-ssl.mzstatic.com/image/thumb/a/1000x1000bb.jpg"
        );
        assert_eq!(m1["description"], "Studio album");
        assert_eq!(m1["bio"], "Studio album");
        assert_eq!(m1["total"], 13);

        // 歌单防盗链 Referer + 协议相对封面 + bio 同步
        let bili_pl = json!({
            "playlist": {
                "name": "收藏夹",
                "coverImgUrl": "//i0.hdslb.com/bfs/archive/x.jpg",
                "coverReferer": "https://www.bilibili.com/",
                "intro": "二次元精选"
            }
        });
        let mut m2 = extract_meta(&bili_pl, "playlist");
        finalize_meta(&mut m2, 42, &[], "playlist");
        let cover = m2["coverUrl"].as_str().unwrap();
        assert!(cover.starts_with("/api/proxy/image?url=https%3A%2F%2Fi0.hdslb.com"));
        assert!(cover.contains("referer="));
        assert_eq!(m2["bio"], "二次元精选");
        assert_eq!(m2["total"], 42);

        // 专辑无独立封面时回退至首曲封面
        let mut no_cover = extract_meta(&json!({"name": "单曲集"}), "album");
        finalize_meta(
            &mut no_cover,
            2,
            &[json!({"coverUrl": "https://img.example.test/t1.jpg"})],
            "album",
        );
        assert_eq!(no_cover["coverUrl"], "https://img.example.test/t1.jpg");
        assert_eq!(no_cover["total"], 2);
    }
}
