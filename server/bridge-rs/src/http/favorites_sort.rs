// 跨平台「我喜欢的音乐」全量内存排序、单源全量加载与稳定分页切片，支持多端复用一致排序契约。

use super::{
    err_resp, liked_time::parse_liked_timestamp_ms, ok, sources::tag_song_list, BridgeState,
};
use crate::domain::models::{extract_artist_text, PluginEnableMode};
use crate::domain::session_scope::Scope;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use serde::Deserialize;
use serde_json::{json, Value};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

pub(crate) const LIKED_CACHE_TTL_SECS: u64 = 180;

#[derive(Deserialize)]
pub(crate) struct UnifiedFavoritesQuery {
    #[serde(default)]
    offset: usize,
    limit: Option<usize>,
    #[serde(default, deserialize_with = "super::deserialize_flexible_bool")]
    refresh: bool,
    #[serde(default)]
    sort: Option<String>,
    #[serde(default)]
    sources: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LikedSort {
    AddedDesc,
    AddedAsc,
    TitleAsc,
    ArtistAsc,
    Platform,
}

impl LikedSort {
    /// 解析查询参数中的排序模式；未传入返回 None，未知非空值回退 AddedDesc。
    pub(crate) fn parse(raw: Option<&str>) -> Option<Self> {
        let s = raw?.trim();
        if s.is_empty() {
            return None;
        }
        Some(match s.to_ascii_lowercase().as_str() {
            "addedasc" | "added_asc" => Self::AddedAsc,
            "titleasc" | "title_asc" => Self::TitleAsc,
            "artistasc" | "artist_asc" => Self::ArtistAsc,
            "platform" | "platformdefault" | "platform_default" => Self::Platform,
            _ => Self::AddedDesc,
        })
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::AddedDesc => "addedDesc",
            Self::AddedAsc => "addedAsc",
            Self::TitleAsc => "titleAsc",
            Self::ArtistAsc => "artistAsc",
            Self::Platform => "platform",
        }
    }
}

fn cmp_text_nonempty_first(a: &str, b: &str) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.cmp(b),
    }
}

fn normalize_sort_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = true;
    for ch in raw.chars() {
        let mapped = match ch {
            '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(ch as u32 - 0xFEE0).unwrap_or(ch),
            _ => ch,
        };
        if mapped.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            for low in mapped.to_lowercase() {
                out.push(low);
            }
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn extract_title_lower(item: &Value) -> String {
    normalize_sort_text(
        item.get("title")
            .or_else(|| item.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(""),
    )
}

fn extract_artist_lower(item: &Value) -> String {
    let artist = extract_artist_text(item);
    let normalized = normalize_sort_text(&artist);
    if matches!(normalized.as_str(), "" | "未知歌手" | "unknown" | "unknown artist") {
        String::new()
    } else {
        normalized
    }
}

/// 对跨平台合并后的完整喜欢列表在内存中一次性稳定排序，确保后续任意 offset/limit 分页严格单调不乱序。
pub(crate) fn sort_liked_songs(
    items: Vec<Value>,
    sort: LikedSort,
    source_order: &[String],
) -> Vec<Value> {
    if items.len() <= 1 {
        return items;
    }
    let order_map: HashMap<&str, usize> = source_order
        .iter()
        .enumerate()
        .map(|(i, id)| (id.as_str(), i))
        .collect();

    struct Row {
        item: Value,
        orig_pos: usize,
        liked_at: Option<u64>,
        source_id: String,
        track_id: String,
        group_order: usize,
        source_rank: usize,
        title_key: String,
        artist_key: String,
    }

    let need_text = matches!(sort, LikedSort::TitleAsc | LikedSort::ArtistAsc);
    let mut per_source_rank: HashMap<String, usize> = HashMap::new();
    let mut rows = Vec::with_capacity(items.len());

    for (orig_pos, item) in items.into_iter().enumerate() {
        let source_id = item
            .get("sourceId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let track_id = item
            .get("id")
            .and_then(|v| v.as_str().map(str::to_owned).or_else(|| v.as_i64().map(|n| n.to_string())))
            .unwrap_or_default();
        let group_order = order_map
            .get(source_id.as_str())
            .copied()
            .unwrap_or(usize::MAX);
        let rank_slot = per_source_rank.entry(source_id.clone()).or_insert(0);
        let source_rank = *rank_slot;
        *rank_slot += 1;
        let liked_at = item
            .get("likedAt")
            .and_then(parse_liked_timestamp_ms)
            .filter(|&t| t > 0);
        let (title_key, artist_key) = if need_text {
            (extract_title_lower(&item), extract_artist_lower(&item))
        } else {
            (String::new(), String::new())
        };
        rows.push(Row {
            item,
            orig_pos,
            liked_at,
            source_id,
            track_id,
            group_order,
            source_rank,
            title_key,
            artist_key,
        });
    }

    let mut max_untimestamped: HashMap<String, usize> = HashMap::new();
    if sort == LikedSort::AddedAsc {
        for r in &rows {
            if r.liked_at.is_none() {
                let entry = max_untimestamped.entry(r.source_id.clone()).or_insert(0);
                *entry = (*entry).max(r.source_rank);
            }
        }
    }

    rows.sort_by(|a, b| match sort {
        LikedSort::AddedDesc => match (a.liked_at, b.liked_at) {
            (Some(ta), Some(tb)) => tb
                .cmp(&ta)
                .then_with(|| a.group_order.cmp(&b.group_order))
                .then_with(|| a.source_id.cmp(&b.source_id))
                .then_with(|| a.orig_pos.cmp(&b.orig_pos))
                .then_with(|| a.track_id.cmp(&b.track_id)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => a
                .source_rank
                .cmp(&b.source_rank)
                .then_with(|| a.group_order.cmp(&b.group_order))
                .then_with(|| a.source_id.cmp(&b.source_id))
                .then_with(|| a.orig_pos.cmp(&b.orig_pos)),
        },
        LikedSort::AddedAsc => match (a.liked_at, b.liked_at) {
            (Some(ta), Some(tb)) => ta
                .cmp(&tb)
                .then_with(|| a.group_order.cmp(&b.group_order))
                .then_with(|| a.source_id.cmp(&b.source_id))
                .then_with(|| a.orig_pos.cmp(&b.orig_pos))
                .then_with(|| a.track_id.cmp(&b.track_id)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => {
                let rev_a = max_untimestamped
                    .get(&a.source_id)
                    .copied()
                    .unwrap_or(a.source_rank)
                    .saturating_sub(a.source_rank);
                let rev_b = max_untimestamped
                    .get(&b.source_id)
                    .copied()
                    .unwrap_or(b.source_rank)
                    .saturating_sub(b.source_rank);
                rev_a
                    .cmp(&rev_b)
                    .then_with(|| a.group_order.cmp(&b.group_order))
                    .then_with(|| a.source_id.cmp(&b.source_id))
                    .then_with(|| b.orig_pos.cmp(&a.orig_pos))
            }
        },
        LikedSort::TitleAsc => cmp_text_nonempty_first(&a.title_key, &b.title_key)
            .then_with(|| cmp_text_nonempty_first(&a.artist_key, &b.artist_key))
            .then_with(|| a.group_order.cmp(&b.group_order))
            .then_with(|| a.source_id.cmp(&b.source_id))
            .then_with(|| a.orig_pos.cmp(&b.orig_pos)),
        LikedSort::ArtistAsc => cmp_text_nonempty_first(&a.artist_key, &b.artist_key)
            .then_with(|| cmp_text_nonempty_first(&a.title_key, &b.title_key))
            .then_with(|| a.group_order.cmp(&b.group_order))
            .then_with(|| a.source_id.cmp(&b.source_id))
            .then_with(|| a.orig_pos.cmp(&b.orig_pos)),
        LikedSort::Platform => a
            .group_order
            .cmp(&b.group_order)
            .then_with(|| a.source_id.cmp(&b.source_id))
            .then_with(|| a.source_rank.cmp(&b.source_rank))
            .then_with(|| a.orig_pos.cmp(&b.orig_pos)),
    });

    rows.into_iter().map(|r| r.item).collect()
}

pub(crate) fn slice_sorted_page(
    items: &[Value],
    offset: usize,
    limit: usize,
) -> (Vec<Value>, usize, usize, usize, bool) {
    let total = items.len();
    let start = offset.min(total);
    let end = start.saturating_add(limit).min(total);
    (items[start..end].to_vec(), total, start, end, end < total)
}

/// 加载并 180 秒缓存单个平台的完整喜欢列表（自动兼容 getLikedSongs / getUserLibrary / getLikedSongsPage）。
pub(crate) async fn load_full_source_liked_songs(
    st: &Arc<BridgeState>,
    id: &str,
    src_name: &str,
    epoch: i64,
    scope: &Scope,
) -> Result<Vec<Value>, String> {
    let full_key = format!("liked:{id}:{epoch}:full");
    if let Some(Value::Array(cached_all)) = st.media_cache.get(&full_key) {
        return Ok(cached_all);
    }
    let valid_page = |val: &Value| {
        val.is_array() || ["items", "songs", "tracks"].iter().any(|k| val[*k].is_array())
    };
    let mut fetched = if let Ok(raw_liked) = st
        .plugin_manager
        .invoke_capability(id, "library@1", "getLikedSongs", &[])
        .await
    {
        valid_page(&raw_liked).then(|| tag_song_list(raw_liked, id, src_name))
    } else {
        None
    };
    if fetched.is_none() {
        if let Ok(full) = st
            .plugin_manager
            .invoke_capability(id, "library@1", "getUserLibrary", &[])
            .await
        {
            fetched = match full.get("likedSongs") {
                Some(v) if valid_page(v) => Some(tag_song_list(v.clone(), id, src_name)),
                _ if full.as_object().is_some_and(|o| o.contains_key("playlists")) => {
                    Some(Vec::new())
                }
                _ => None,
            };
        }
    }
    if fetched.is_none() {
        let mut combined = Vec::new();
        let mut off = 0usize;
        let mut ok_any = false;
        for _ in 0..100 {
            let Ok(raw) = st
                .plugin_manager
                .invoke_capability(
                    id,
                    "library@1",
                    "getLikedSongsPage",
                    &[json!(off), json!(200), json!(false)],
                )
                .await
            else {
                break;
            };
            let Some(arr) = raw
                .get("items")
                .or_else(|| raw.get("songs"))
                .or_else(|| raw.get("tracks"))
                .and_then(Value::as_array)
            else {
                break;
            };
            ok_any = true;
            let page_items = tag_song_list(Value::Array(arr.clone()), id, src_name);
            let count = page_items.len();
            combined.extend(page_items);
            let next_off = raw
                .get("nextOffset")
                .and_then(Value::as_u64)
                .map(|v| v as usize)
                .unwrap_or(off.saturating_add(count));
            let has_more = raw.get("hasMore").and_then(Value::as_bool).unwrap_or(
                count > 0
                    && raw
                        .get("total")
                        .and_then(Value::as_u64)
                        .is_some_and(|t| (next_off as u64) < t),
            );
            if !has_more || count == 0 || next_off <= off {
                break;
            }
            off = next_off;
        }
        if ok_any {
            fetched = Some(combined);
        }
    }
    let Some(mut all) = fetched else {
        return Err("暂时无法获取喜欢的歌曲".to_owned());
    };
    // 插件可能返回重叠页。按原始游标拉完后再在单源内去重，保留首次出现的顺序与跨源同号曲目。
    let mut seen = std::collections::HashSet::new();
    all.retain(|song| {
        let key = match &song["id"] {
            Value::String(s) => s.trim().to_owned(),
            Value::Number(n) => n.to_string(),
            _ => return false,
        };
        !key.is_empty() && seen.insert(key)
    });
    st.media_cache.insert_scoped(
        full_key,
        Value::Array(all.clone()),
        Duration::from_secs(LIKED_CACHE_TTL_SECS),
        scope.clone(),
    );
    Ok(all)
}

/// 跨平台聚合「我喜欢的音乐」排序分页接口：全平台缓存汇总后在内存一次性排好序再按页切片，杜绝增量加载乱序。
pub(crate) async fn get_favorites_liked_songs_page(
    State(st): State<Arc<BridgeState>>,
    Query(query): Query<UnifiedFavoritesQuery>,
) -> Response {
    let offset = query.offset;
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let sort_mode = LikedSort::parse(query.sort.as_deref()).unwrap_or(LikedSort::AddedDesc);

    let mut seen_req = std::collections::HashSet::new();
    let requested_ids: Vec<String> =
        if let Some(raw) = query.sources.as_deref().filter(|s| !s.trim().is_empty()) {
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty() && seen_req.insert((*s).to_owned()))
                .map(str::to_owned)
                .collect()
        } else {
            st.plugin_manager
                .list_sources()
                .into_iter()
                .filter(|s| {
                    s.mode == PluginEnableMode::Enabled
                        && s.capabilities.iter().any(|c| c == "library@1")
                        && st.auth_store.get(&s.id).is_some()
                })
                .map(|s| s.id)
                .collect()
        };

    let mut targets = Vec::new();
    let mut merged_scope = Scope::default();
    let mut cache_sig = String::new();
    for id in &requested_ids {
        if let Some(rt) = st.plugin_manager.get_source_runtime(id) {
            let epoch = st.auth_store.get(id).map(|s| s.updated_at).unwrap_or(0);
            let scope = st.auth_store.scope(id);
            merged_scope.include(&scope);
            if query.refresh {
                st.media_cache.remove_prefix(&format!("liked:{id}:"));
            }
            if !cache_sig.is_empty() {
                cache_sig.push(',');
            }
            cache_sig.push_str(&format!("{id}@{epoch}"));
            targets.push((id.clone(), rt.name.clone(), epoch, scope));
        }
    }
    if query.refresh {
        st.media_cache.remove_prefix("fav_sorted:");
    }
    if targets.is_empty() {
        return ok(json!({
            "items": [], "total": 0, "offset": 0, "limit": limit, "nextOffset": 0,
            "hasMore": false, "sort": sort_mode.as_str(), "sorted": true,
            "sources": [], "failedSources": [],
        }));
    }

    let sorted_key = format!("fav_sorted:{cache_sig}:{}", sort_mode.as_str());
    let (sorted_all, ok_sources, failed_sources) =
        if let Some((cached, cached_scope)) = st.media_cache.get_scoped(&sorted_key) {
            if !merged_scope.current() || !cached_scope.current() {
                return err_resp(StatusCode::CONFLICT, "账号已变化，请重新载入");
            }
            let items = cached["items"].as_array().cloned().unwrap_or_default();
            let srcs: Vec<String> = cached["sources"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
            let fails: Vec<String> = cached["failedSources"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
                .unwrap_or_default();
            (items, srcs, fails)
        } else {
            let mut join_set = tokio::task::JoinSet::new();
            for (idx, (id, name, epoch, scope)) in targets.iter().cloned().enumerate() {
                let st_cl = st.clone();
                join_set.spawn(async move {
                    let res = load_full_source_liked_songs(&st_cl, &id, &name, epoch, &scope).await;
                    (idx, id, res)
                });
            }
            let mut results: Vec<(usize, String, Result<Vec<Value>, String>)> = Vec::new();
            while let Some(joined) = join_set.join_next().await {
                if let Ok(item) = joined {
                    results.push(item);
                }
            }
            if !merged_scope.current() {
                return err_resp(StatusCode::CONFLICT, "账号已变化，请重新载入");
            }
            results.sort_by_key(|(idx, _, _)| *idx);
            let mut merged = Vec::new();
            let mut ok_srcs = Vec::new();
            let mut fail_srcs = Vec::new();
            for (_, id, res) in results {
                match res {
                    Ok(list) => {
                        ok_srcs.push(id);
                        merged.extend(list);
                    }
                    Err(_) => fail_srcs.push(id),
                }
            }
            if ok_srcs.is_empty() && !fail_srcs.is_empty() {
                return err_resp(StatusCode::BAD_GATEWAY, "暂时无法获取喜欢的歌曲");
            }
            let ordered_ids: Vec<String> = targets.iter().map(|(id, _, _, _)| id.clone()).collect();
            let sorted = sort_liked_songs(merged, sort_mode, &ordered_ids);
            if fail_srcs.is_empty() {
                st.media_cache.insert_scoped(
                    sorted_key,
                    json!({ "items": sorted, "sources": ok_srcs, "failedSources": fail_srcs }),
                    Duration::from_secs(LIKED_CACHE_TTL_SECS),
                    merged_scope.clone(),
                );
            }
            (sorted, ok_srcs, fail_srcs)
        };

    let (slice, total, start, end, has_more) = slice_sorted_page(&sorted_all, offset, limit);
    super::scoped_response(
        &merged_scope,
        json!({
            "items": slice, "total": total, "offset": start, "limit": limit, "nextOffset": end,
            "hasMore": has_more, "sort": sort_mode.as_str(), "sorted": true,
            "sources": ok_sources, "failedSources": failed_sources,
        }),
    )
}

#[cfg(test)]
#[path = "favorites_sort_tests.rs"]
mod tests;
