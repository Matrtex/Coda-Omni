// 内置音乐平台并发媒体聚合辅助模块：并发拉取多平台推荐与搜索、轮询交错排布及音频/歌词/评论解析。

use super::{builtin_auth, BridgeState};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

static SHUFFLE_NONCE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

/// 基于系统纳秒熵的轻量 Fisher-Yates 洗牌，让主页推荐单曲、歌单与专辑每次进入或刷新都富有变化。
fn shuffle_values(items: &mut [Value]) {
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

/// 并发拉取所有已启用的内置平台推荐曲目，并按平台轮询交错合并以呈现丰富主页。
pub(crate) async fn collect_builtin_recommendations(
    st: &Arc<BridgeState>,
    filter_id: &str,
    skip_ids: &HashSet<String>,
) -> Vec<Value> {
    if !st.builtin_enabled {
        return Vec::new();
    }
    let targets: Vec<String> = st
        .providers
        .list_active_sources()
        .into_iter()
        .map(|s| s.id)
        .filter(|id| !skip_ids.contains(id))
        .filter(|id| filter_id.is_empty() || id == filter_id)
        .collect();

    let mut handles = Vec::with_capacity(targets.len());
    for id in targets {
        let st_cl = st.clone();
        let cookie = builtin_auth::saved_cookie(&st_cl, &id);
        handles.push(tokio::spawn(async move {
            st_cl
                .providers
                .recommend(&st_cl.http_client, &id, cookie.as_deref())
                .await
        }));
    }

    let mut buckets: Vec<Vec<Value>> = Vec::new();
    for h in handles {
        if let Ok(mut list) = h.await {
            if !list.is_empty() {
                shuffle_values(&mut list);
                buckets.push(list);
            }
        }
    }

    // 单平台筛选直接顺序返回；聚合模式轮询交错合并（让精选区覆盖多平台高清封面）
    if buckets.len() <= 1 {
        return buckets.into_iter().next().unwrap_or_default();
    }
    let max_len = buckets.iter().map(|b| b.len()).max().unwrap_or(0);
    let mut merged = Vec::new();
    for idx in 0..max_len {
        for bucket in &buckets {
            if let Some(item) = bucket.get(idx) {
                merged.push(item.clone());
            }
        }
    }
    merged
}

/// 并发拉取内置平台推荐歌单与新碟专辑，按平台轮询交错合并供水平轮播货架展示。
pub(crate) async fn collect_builtin_discover_shelves(
    st: &Arc<BridgeState>,
    filter_id: &str,
    skip_ids: &HashSet<String>,
) -> (Vec<Value>, Vec<Value>) {
    if !st.builtin_enabled {
        return (Vec::new(), Vec::new());
    }
    let targets: Vec<String> = st
        .providers
        .list_active_sources()
        .into_iter()
        .map(|s| s.id)
        .filter(|id| !skip_ids.contains(id))
        .filter(|id| filter_id.is_empty() || id == filter_id)
        .collect();

    let mut pl_handles = Vec::new();
    let mut al_handles = Vec::new();
    for id in targets {
        if matches!(id.as_str(), "netease" | "qqmusic" | "kuwo" | "qishui" | "itunes") {
            let st_cl = st.clone();
            let cookie = builtin_auth::saved_cookie(&st_cl, &id);
            let id_cl = id.clone();
            pl_handles.push(tokio::spawn(async move {
                st_cl
                    .providers
                    .recommend_playlists(&st_cl.http_client, &id_cl, cookie.as_deref())
                    .await
            }));
        }
        if matches!(id.as_str(), "netease" | "qqmusic" | "itunes") {
            let st_cl = st.clone();
            let cookie = builtin_auth::saved_cookie(&st_cl, &id);
            al_handles.push(tokio::spawn(async move {
                st_cl
                    .providers
                    .recommend_albums(&st_cl.http_client, &id, cookie.as_deref())
                    .await
            }));
        }
    }

    let mut pl_buckets: Vec<Vec<Value>> = Vec::new();
    for h in pl_handles {
        if let Ok(mut list) = h.await {
            if !list.is_empty() {
                // 保持登录态个人专属歌单（如每日歌曲推荐）优先置顶，仅对其余公开推荐歌单随机洗牌
                let mut personalized = Vec::new();
                let mut general = Vec::new();
                for item in list.drain(..) {
                    if item.get("isPersonalized").and_then(|v| v.as_bool()).unwrap_or(false) {
                        personalized.push(item);
                    } else {
                        general.push(item);
                    }
                }
                shuffle_values(&mut general);
                personalized.extend(general);
                pl_buckets.push(personalized);
            }
        }
    }
    let mut playlists = Vec::new();
    let max_pl = pl_buckets.iter().map(|b| b.len()).max().unwrap_or(0);
    for idx in 0..max_pl {
        for bucket in &pl_buckets {
            if let Some(item) = bucket.get(idx) {
                playlists.push(item.clone());
            }
        }
    }

    let mut album_buckets: Vec<Vec<Value>> = Vec::new();
    for h in al_handles {
        if let Ok(mut list) = h.await {
            if !list.is_empty() {
                shuffle_values(&mut list);
                album_buckets.push(list);
            }
        }
    }
    let mut albums = Vec::new();
    let max_al = album_buckets.iter().map(|b| b.len()).max().unwrap_or(0);
    for idx in 0..max_al {
        for bucket in &album_buckets {
            if let Some(item) = bucket.get(idx) {
                albums.push(item.clone());
            }
        }
    }
    (playlists, albums)
}

/// 并发在全部已启用内置音乐平台执行搜索（支持单曲、歌手、专辑、歌单），返回统一分桶结果。
pub(crate) async fn collect_builtin_search(
    st: &Arc<BridgeState>,
    keyword: &str,
    search_type: &str,
    limit: u64,
    offset: u64,
    filter_ids: &[String],
    skip_ids: &HashSet<String>,
) -> Vec<Value> {
    if !st.builtin_enabled {
        return Vec::new();
    }
    let targets: Vec<_> = st
        .providers
        .list_active_sources()
        .into_iter()
        .filter(|s| !skip_ids.contains(&s.id))
        .filter(|s| filter_ids.is_empty() || filter_ids.contains(&s.id))
        .collect();

    let mut handles = Vec::with_capacity(targets.len());
    for src in targets {
        let st_cl = st.clone();
        let kw = keyword.to_string();
        let stype = search_type.to_string();
        let cookie = builtin_auth::saved_cookie(&st_cl, &src.id);
        handles.push(tokio::spawn(async move {
            match st_cl
                .providers
                .search_catalog(&st_cl.http_client, &src.id, &kw, &stype, limit, offset, cookie.as_deref())
                .await
            {
                Ok(items) => json!({
                    "sourceId": src.id,
                    "sourceName": src.name,
                    "items": items,
                    "total": items.len(),
                    "hasMore": false,
                }),
                Err(err) => json!({
                    "sourceId": src.id,
                    "sourceName": src.name,
                    "items": [],
                    "error": err,
                }),
            }
        }));
    }

    let mut out = Vec::new();
    for h in handles {
        if let Ok(bucket) = h.await {
            out.push(bucket);
        }
    }
    out
}

pub(crate) async fn resolve_builtin_audio(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    quality: &str,
) -> Option<Value> {
    if !builtin_auth::is_builtin_source(st, source_id) {
        return None;
    }
    let cookie = builtin_auth::saved_cookie(st, source_id);
    st.providers
        .resolve_audio(&st.http_client, source_id, song, quality, cookie.as_deref())
        .await
}

/// 判断已解析音频是否为短试听片段（例如 Apple 30s 官方试听或访客 30~60s 试听片段）。
pub(crate) fn is_trial_audio(audio: &Value) -> bool {
    audio.get("isTrial").and_then(|v| v.as_bool()).unwrap_or(false)
}

/// 当原平台无公开音频或仅有 30s 试听片段时，合规在其余已启用公开平台匹配完整版同名曲目。
pub(crate) async fn resolve_builtin_cross_platform(
    st: &BridgeState,
    primary_source_id: &str,
    song: &Value,
    quality: &str,
    require_full_only: bool,
) -> Option<Value> {
    if !st.builtin_enabled {
        return None;
    }
    let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
    if title.is_empty() {
        return None;
    }
    let artist = crate::domain::models::extract_artist_text(song);
    let primary_artist = artist.split('/').next().unwrap_or("").trim();
    let keyword = if primary_artist.is_empty() || primary_artist == "未知歌手" {
        title.to_string()
    } else {
        format!("{title} {primary_artist}")
    };

    let enabled: HashSet<String> = st
        .providers
        .list_active_sources()
        .into_iter()
        .map(|s| s.id)
        .collect();
    let mut trial_fallback: Option<Value> = None;
    let order: &[&str] = if require_full_only {
        &["netease", "kuwo", "qishui", "kugou", "bilibili"]
    } else {
        &["netease", "kuwo", "qishui", "kugou", "bilibili", "itunes"]
    };

    for &candidate in order {
        if candidate == primary_source_id || !enabled.contains(candidate) {
            continue;
        }
        let cookie = builtin_auth::saved_cookie(st, candidate);
        let Ok(hits) = st
            .providers
            .search(&st.http_client, candidate, &keyword, 5, 0, cookie.as_deref())
            .await
        else {
            continue;
        };
        for hit in hits.iter().take(4) {
            let dur = hit.get("durationMs").and_then(|v| v.as_i64()).unwrap_or(0);
            // 完整版跨平台匹配时跳过 <75s 铃声/短视频与 >9min 合集
            if dur > 0 && dur < 75_000 {
                continue;
            }
            if candidate == "bilibili" && dur > 540_000 {
                continue;
            }
            if let Some(mut audio) = st
                .providers
                .resolve_audio(&st.http_client, candidate, hit, quality, cookie.as_deref())
                .await
            {
                if !is_trial_audio(&audio) {
                    if let Some(obj) = audio.as_object_mut() {
                        let base = obj
                            .get("resolvedBy")
                            .and_then(|v| v.as_str())
                            .unwrap_or(candidate)
                            .to_string();
                        obj.insert("resolvedBy".to_string(), Value::String(format!("{base} · 完整版")));
                    }
                    return Some(audio);
                }
                if !require_full_only && trial_fallback.is_none() {
                    trial_fallback = Some(audio);
                }
            }
        }
    }
    trial_fallback
}

pub(crate) async fn resolve_builtin_lyrics(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
) -> Option<Value> {
    if !builtin_auth::is_builtin_source(st, source_id) {
        return None;
    }
    let cookie = builtin_auth::saved_cookie(st, source_id);
    st.providers
        .resolve_lyrics(&st.http_client, source_id, song, cookie.as_deref())
        .await
}

pub(crate) async fn resolve_builtin_comments(
    st: &BridgeState,
    source_id: &str,
    song: &Value,
    sort: &str,
    limit: u64,
    offset: u64,
) -> Option<(Vec<Value>, u64)> {
    if !st.builtin_enabled {
        return None;
    }
    if builtin_auth::is_builtin_source(st, source_id) {
        let (primary, total) = st
            .providers
            .fetch_comments(&st.http_client, source_id, song, sort, limit, offset)
            .await;
        if !primary.is_empty() {
            return Some((primary, total));
        }
    }
    // 非网易云来源或原曲目无访客热评时，合规按「歌名 + 主唱」匹配公开网易云评论区
    if source_id != "netease" && st.providers.is_enabled("netease") {
        let title = song.get("title").and_then(|v| v.as_str()).unwrap_or("").trim();
        if !title.is_empty() {
            let artist = crate::domain::models::extract_artist_text(song);
            let primary_artist = artist.split('/').next().unwrap_or("").trim();
            let kw = if primary_artist.is_empty() || primary_artist == "未知歌手" {
                title.to_string()
            } else {
                format!("{title} {primary_artist}")
            };
            let cookie = builtin_auth::saved_cookie(st, "netease");
            if let Ok(hits) = st
                .providers
                .search(&st.http_client, "netease", &kw, 3, 0, cookie.as_deref())
                .await
            {
                if let Some(first) = hits.first() {
                    let (matched, total) = st
                        .providers
                        .fetch_comments(&st.http_client, "netease", first, sort, limit, offset)
                        .await;
                    if !matched.is_empty() {
                        return Some((matched, total));
                    }
                }
            }
        }
    }
    if builtin_auth::is_builtin_source(st, source_id) {
        return Some((Vec::new(), 0));
    }
    None
}

pub(crate) async fn resolve_builtin_detail(
    st: &BridgeState,
    source_id: &str,
    kind: &str,
    id: &str,
    name: Option<&str>,
    artist: Option<&str>,
) -> Option<Value> {
    if !st.builtin_enabled {
        return None;
    }
    let effective_src = if builtin_auth::is_builtin_source(st, source_id) {
        source_id
    } else if st.providers.is_enabled("netease") {
        "netease"
    } else {
        return None;
    };
    let cookie = builtin_auth::saved_cookie(st, effective_src);
    match kind {
        "playlist" => st.providers.get_playlist_detail(&st.http_client, effective_src, id, cookie.as_deref()).await,
        "artist" => st.providers.get_artist_detail(&st.http_client, effective_src, id, name, cookie.as_deref()).await,
        "album" => st.providers.get_album_detail(&st.http_client, effective_src, id, name, artist, cookie.as_deref()).await,
        _ => None,
    }
}

/// 接入 amll-dev/amll-ttml-db 开源逐字歌词库：运行时按平台曲目 ID 优先获取高精度 TTML 逐字/双语歌词。
pub(crate) async fn fetch_amll_ttml_lyrics(
    client: &reqwest::Client,
    source_id: &str,
    song: &Value,
) -> Option<Value> {
    let raw_id = song
        .get("id")
        .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_i64().map(|n| n.to_string())))?;
    let id = raw_id.trim();
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return None;
    }
    let dir = match source_id {
        "netease" => "ncm-lyrics",
        "qqmusic" => "qq-lyrics",
        "itunes" => "am-lyrics",
        _ => return None,
    };
    let url = format!("https://cdn.jsdelivr.net/gh/amll-dev/amll-ttml-db@main/{dir}/{id}.ttml");
    let resp = client
        .get(&url)
        .timeout(std::time::Duration::from_millis(2600))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let text = resp.text().await.ok()?;
    if !text.contains("<tt") || !text.contains("<p") {
        return None;
    }
    Some(json!({
        "main": { "format": "ttml", "text": text },
        "lrc": text,
        "provider": "AMLL TTML DB",
    }))
}

pub(crate) async fn fetch_community_lyrics(client: &reqwest::Client, song: &Value) -> Option<Value> {
    let title = song.get("title").and_then(|v| v.as_str())?;
    let artist = crate::domain::models::extract_artist_text(song);
    let primary_artist = artist.split('/').next().unwrap_or("").trim();
    let mut query = vec![
        ("track_name", title.to_string()),
        ("artist_name", primary_artist.to_string()),
    ];
    if let Some(dur) = song.get("durationMs").and_then(|v| v.as_f64()).filter(|&d| d > 0.0) {
        query.push(("duration", (dur / 1000.0).round().to_string()));
    }
    let res = client
        .get("https://lrclib.net/api/get")
        .query(&query)
        .timeout(std::time::Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let data: Value = res.json().await.ok()?;
    if data.get("instrumental").and_then(|v| v.as_bool()).unwrap_or(false) {
        return Some(json!({ "instrumental": true, "provider": "LRCLIB" }));
    }
    if let Some(s) = data.get("syncedLyrics").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        return Some(json!({ "lrc": s, "provider": "LRCLIB" }));
    }
    if let Some(p) = data.get("plainLyrics").and_then(|v| v.as_str()).filter(|s| !s.is_empty()) {
        return Some(json!({ "lrc": p, "provider": "LRCLIB" }));
    }
    None
}
