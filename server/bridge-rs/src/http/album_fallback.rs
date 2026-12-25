// 严格同源专辑详情检索回退：当插件按跨区或旧专辑 ID 查无曲目时，仅在同一音源内检索匹配专辑并重试详情。

use super::{media, BridgeState};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

const SAME_SOURCE_SEARCH_TIMEOUT_MS: u64 = 7_000;

const VARIANT_MARKERS: &[&str] = &[
    "- single",
    "(single)",
    "（single）",
    "单曲",
    "(live)",
    "（live）",
    "演唱会",
    "伴奏",
    "instrumental",
    "remix",
];

fn normalize_key(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// 计算两个标准化字符串的多重集字符重合率（兼容简繁汉字与轻微标点差异）。
fn char_overlap_ratio(a: &str, b: &str) -> f32 {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let max_len = a_chars.len().max(b_chars.len());
    if max_len == 0 || a_chars.is_empty() || b_chars.is_empty() {
        return 0.0;
    }
    let mut freq: HashMap<char, usize> = HashMap::with_capacity(a_chars.len());
    for ch in a_chars {
        *freq.entry(ch).or_default() += 1;
    }
    let mut matched = 0usize;
    for ch in b_chars {
        if let Some(count) = freq.get_mut(&ch) {
            if *count > 0 {
                *count -= 1;
                matched += 1;
            }
        }
    }
    matched as f32 / max_len as f32
}

fn value_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn candidate_artist(item: &Value) -> String {
    for key in ["artistName", "artist"] {
        let s = value_str(&item[key]);
        if !s.is_empty() {
            return s;
        }
        let nested = value_str(&item[key]["name"]);
        if !nested.is_empty() {
            return nested;
        }
    }
    if let Some(arr) = item.get("artists").and_then(Value::as_array) {
        let joined: Vec<String> = arr
            .iter()
            .map(|a| {
                let direct = value_str(a);
                if direct.is_empty() {
                    value_str(&a["name"])
                } else {
                    direct
                }
            })
            .filter(|s| !s.is_empty())
            .collect();
        if !joined.is_empty() {
            return joined.join(" / ");
        }
    }
    String::new()
}

fn score_candidate(
    item: &Value,
    original_id: &str,
    req_name: &str,
    req_artist: &str,
) -> Option<(i32, String)> {
    let id = value_str(&item["id"]);
    if id.is_empty() || id == original_id {
        return None;
    }
    let raw_title = {
        let n = value_str(&item["name"]);
        if n.is_empty() {
            value_str(&item["title"])
        } else {
            n
        }
    };
    let norm_req = normalize_key(req_name);
    let norm_cand = normalize_key(&raw_title);
    if norm_req.is_empty() || norm_cand.is_empty() {
        return None;
    }
    let title_overlap = char_overlap_ratio(&norm_req, &norm_cand);
    let mut score = if norm_cand == norm_req {
        100
    } else if norm_req.chars().count() >= 2
        && norm_cand.chars().count() >= 2
        && (norm_cand.contains(&norm_req) || norm_req.contains(&norm_cand))
    {
        70
    } else if title_overlap >= 0.50 {
        (title_overlap * 60.0).round() as i32
    } else {
        return None;
    };

    let req_lower = req_name.to_lowercase();
    let cand_lower = raw_title.to_lowercase();
    for marker in VARIANT_MARKERS {
        if cand_lower.contains(marker) && !req_lower.contains(marker) {
            score -= 35;
        }
    }

    let norm_req_artist = normalize_key(req_artist);
    if !norm_req_artist.is_empty() {
        let cand_artist = candidate_artist(item);
        let norm_cand_artist = normalize_key(&cand_artist);
        if norm_cand_artist.is_empty() {
            return None;
        }
        let artist_overlap = char_overlap_ratio(&norm_req_artist, &norm_cand_artist);
        if norm_cand_artist == norm_req_artist
            || norm_cand_artist.contains(&norm_req_artist)
            || norm_req_artist.contains(&norm_cand_artist)
        {
            score += 45;
        } else if artist_overlap >= 0.45 {
            score += (artist_overlap * 40.0).round() as i32;
        } else {
            return None;
        }
    }

    (score >= 45).then_some((score, id))
}

pub(crate) fn pick_best_album_candidate(
    items: &[Value],
    original_id: &str,
    req_name: &str,
    req_artist: &str,
) -> Option<String> {
    items
        .iter()
        .filter_map(|item| score_candidate(item, original_id, req_name, req_artist))
        .max_by_key(|(score, _)| *score)
        .map(|(_, id)| id)
}

pub(crate) fn detail_has_tracks(detail: &Value) -> bool {
    ["items", "songs", "tracks"]
        .iter()
        .any(|k| detail.get(*k).and_then(Value::as_array).is_some_and(|a| !a.is_empty()))
}

/// 严格在同一音源内通过 search@1.searchAlbums 解析同专辑可用 ID 并重试 getAlbumDetail。
pub(crate) async fn resolve_album_by_same_source_search(
    st: &BridgeState,
    source_id: &str,
    original_id: &str,
    name: Option<&str>,
    artist: Option<&str>,
) -> Option<Value> {
    let req_name = name.map(str::trim).unwrap_or("");
    if req_name.is_empty() {
        return None;
    }
    let rt = st.plugin_manager.get_source_runtime(source_id)?;
    if !rt.capabilities.iter().any(|c| c == "search@1") {
        return None;
    }
    let req_artist = artist.map(str::trim).unwrap_or("");
    let query = if req_artist.is_empty() {
        req_name.to_string()
    } else {
        format!("{req_name} {req_artist}")
    };
    let raw = tokio::time::timeout(
        Duration::from_millis(SAME_SOURCE_SEARCH_TIMEOUT_MS),
        st.plugin_manager.invoke_capability(
            source_id,
            "search@1",
            "searchAlbums",
            &[json!(query), json!(8)],
        ),
    )
    .await
    .ok()?
    .ok()?;
    let items = raw
        .get("items")
        .or_else(|| raw.get("albums"))
        .and_then(Value::as_array)
        .or_else(|| raw.as_array())?;
    let alt_id = pick_best_album_candidate(items, original_id, req_name, req_artist)?;
    let detail = media::invoke_detail_on_source(
        st,
        source_id,
        "album",
        &alt_id,
        Some(req_name),
        (!req_artist.is_empty()).then_some(req_artist),
    )
    .await?;
    detail_has_tracks(&detail).then_some(detail)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_matching_edition_across_cjk_variants_and_rejects_singles_or_wrong_artists() {
        // 简繁变体（八度空间 / 八度空間，周杰伦 / 周杰倫）命中且拒绝无关专辑。
        let items = vec![
            json!({ "id": "536161722", "name": "八度空间", "artistName": "周杰伦" }),
            json!({ "id": "1721459350", "name": "八度空間", "artistName": "周杰倫" }),
            json!({ "id": "537694762", "name": "Piano Recital", "artistName": "Sergei" }),
        ];
        assert_eq!(
            pick_best_album_candidate(&items, "536161722", "八度空间", "周杰伦").as_deref(),
            Some("1721459350")
        );

        // 同名正版专辑优先于 Single 与衍生续作。
        let fantasy = vec![
            json!({ "id": "1", "name": "范特西 - Single", "artistName": "周杰倫" }),
            json!({ "id": "2", "name": "依然范特西", "artistName": "周杰倫" }),
            json!({ "id": "3", "name": "范特西", "artistName": "周杰倫" }),
        ];
        assert_eq!(
            pick_best_album_candidate(&fantasy, "535739206", "范特西", "周杰伦").as_deref(),
            Some("3")
        );

        // 歌手完全不匹配时严格拒绝，避免错配同名专辑。
        let wrong_artist = vec![
            json!({ "id": "999", "name": "八度空间", "artistName": "其他歌手" }),
        ];
        assert_eq!(
            pick_best_album_candidate(&wrong_artist, "536161722", "八度空间", "周杰伦"),
            None
        );
    }
}
