// 跨平台搜索相关性分层与平台优先级排序：精确匹配优先于模糊匹配，同层严格按 manifest.order 排序。
use super::{Online, Plugin, Shelf, Song};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[cfg(test)]
mod tests;

const ARTIST_CAP: usize = 28;
const ALBUM_CAP: usize = 30;
const UNKNOWN_PLATFORM_ORDER: i32 = 10_000;

/// 按来源保存当前搜索会话的原始分桶，避免先到达平台占满前排或过早截断迟到的高优声源。
#[derive(Default)]
pub(super) struct SearchBuckets {
    songs: HashMap<String, Vec<Song>>,
    shelves: HashMap<String, Vec<Shelf>>,
}

impl SearchBuckets {
    pub(super) fn clear(&mut self) {
        self.songs.clear();
        self.shelves.clear();
    }

    pub(super) fn remove_source(&mut self, source: &str) {
        let key = source.trim().to_ascii_lowercase();
        if key.is_empty() {
            return;
        }
        self.songs.remove(&key);
        self.shelves.remove(&key);
    }

    fn push_songs(&mut self, tracks: Vec<Song>) {
        for track in tracks {
            let src = track.source.trim().to_ascii_lowercase();
            let id = track.id.to_ascii_lowercase();
            let bucket = self.songs.entry(src).or_default();
            if !bucket.iter().any(|s| s.id.to_ascii_lowercase() == id) {
                bucket.push(track);
            }
        }
    }

    fn push_shelves(&mut self, shelves: Vec<Shelf>) {
        for shelf in shelves {
            if !matches!(shelf.kind.as_str(), "artist" | "album" | "playlist") {
                continue;
            }
            let src = shelf.source.trim().to_ascii_lowercase();
            let k = shelf_dedup_key(&shelf);
            let bucket = self.shelves.entry(src).or_default();
            if !bucket.iter().any(|s| shelf_dedup_key(s) == k) {
                bucket.push(shelf);
            }
        }
    }
}

/// 解析插件 manifest.order 权重，缺省时沿用对应格式的默认优先级。
pub(super) fn parse_order(val: &Value, fallback: i32) -> i32 {
    val.as_i64()
        .and_then(|v| i32::try_from(v).ok())
        .unwrap_or(fallback)
}

/// 按与 Bridge 一致的平台优先级稳定排序：普通声源在前，升序 order，再按名称与 ID 消歧。
#[cfg(test)]
pub(super) fn sort_plugins(items: &mut [Plugin]) {
    items.sort_by(|a, b| {
        a.lx.cmp(&b.lx)
            .then_with(|| a.order.cmp(&b.order))
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.id.cmp(&b.id))
    });
}

/// 将远端目录中的最新平台权重同步到已安装声源列表，返回排序或权重是否发生变化。
pub(super) fn sync_catalog_orders(plugins: &mut [Plugin], catalog: &[Plugin]) -> bool {
    let mut changed = false;
    for plugin in plugins.iter_mut().filter(|p| !p.lx) {
        let Some(entry) = catalog
            .iter()
            .find(|c| plugin.belongs_to(c) || c.id.eq_ignore_ascii_case(&plugin.id))
        else {
            continue;
        };
        if plugin.order != entry.order {
            plugin.order = entry.order;
            changed = true;
        }
    }
    changed
}

fn shelf_dedup_key(s: &Shelf) -> (String, String, String, String) {
    (
        s.kind.clone(),
        s.source.trim().to_ascii_lowercase(),
        s.id.to_ascii_lowercase(),
        if s.kind == "artist" {
            s.name.to_lowercase()
        } else {
            String::new()
        },
    )
}

fn normalize_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        if ch.is_whitespace() || ch == '\u{3000}' {
            if !prev_space && !out.is_empty() {
                out.push(' ');
                prev_space = true;
            }
        } else {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

fn is_delimiter(ch: char) -> bool {
    ch.is_whitespace()
        || matches!(
            ch,
            '(' | ')'
                | '（'
                | '）'
                | '['
                | ']'
                | '【'
                | '】'
                | '/'
                | '·'
                | '-'
                | '—'
                | '&'
                | ','
                | '，'
                | '、'
                | ':'
                | '：'
                | '|'
                | '~'
        )
}

/// 计算单字段与查询词的匹配层级：0 精确匹配，1 分隔前缀，2 前缀，3 子串，4 模糊/其他。
fn text_tier(field: &str, q: &str) -> u8 {
    if q.is_empty() {
        return 0;
    }
    let norm = normalize_text(field);
    if norm.is_empty() {
        return 4;
    }
    if norm == q {
        return 0;
    }
    if let Some(rest) = norm.strip_prefix(q) {
        return if rest.chars().next().is_some_and(is_delimiter) {
            1
        } else {
            2
        };
    }
    if norm.contains(q) {
        return 3;
    }
    4
}

fn artist_list_tier(artists: &str, q: &str) -> u8 {
    if q.is_empty() {
        return 0;
    }
    artists
        .split(['/', '、', ',', '，', '&'])
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| text_tier(part, q))
        .min()
        .unwrap_or(4)
}

fn artist_shelf_tier(shelf: &Shelf, q: &str) -> u8 {
    let base = text_tier(&shelf.name, q);
    if base == 0 || q.is_empty() {
        return base;
    }
    if let Some(alias_part) = shelf
        .bio
        .split(" · ")
        .next()
        .and_then(|head| head.strip_prefix("别名 "))
    {
        if alias_part.split(" / ").any(|a| normalize_text(a) == q) {
            return base.min(1);
        }
    }
    base
}

fn song_tier(song: &Song, q: &str, tokens: &[&str]) -> u8 {
    if q.is_empty() {
        return 0;
    }
    let title_t = text_tier(&song.title, q);
    let artist_t = artist_list_tier(&song.artist, q);
    if title_t == 0 || artist_t == 0 {
        return 0;
    }
    if tokens.len() > 1 {
        let all_exact = tokens.iter().all(|tok| {
            text_tier(&song.title, tok) == 0
                || artist_list_tier(&song.artist, tok) == 0
                || text_tier(&song.album, tok) == 0
        });
        if all_exact {
            return 0;
        }
        let combined = format!(
            "{} {} {}",
            normalize_text(&song.title),
            normalize_text(&song.artist),
            normalize_text(&song.album)
        );
        if tokens.iter().all(|tok| combined.contains(tok)) {
            return 1;
        }
    }
    let album_t = text_tier(&song.album, q);
    if title_t == 1 || artist_t == 1 || album_t == 0 {
        1
    } else if title_t == 2 || artist_t == 2 || album_t == 1 {
        2
    } else if title_t == 3 || artist_t == 3 || album_t <= 3 {
        3
    } else {
        4
    }
}

fn album_shelf_tier(shelf: &Shelf, q: &str, tokens: &[&str]) -> u8 {
    if q.is_empty() {
        return 0;
    }
    let name_t = text_tier(&shelf.name, q);
    let artist_t = artist_list_tier(&shelf.artist, q);
    if name_t == 0 || artist_t == 0 {
        return 0;
    }
    if tokens.len() > 1 {
        let all_exact = tokens
            .iter()
            .all(|tok| text_tier(&shelf.name, tok) == 0 || artist_list_tier(&shelf.artist, tok) == 0);
        if all_exact {
            return 0;
        }
        let combined = format!(
            "{} {}",
            normalize_text(&shelf.name),
            normalize_text(&shelf.artist)
        );
        if tokens.iter().all(|tok| combined.contains(tok)) {
            return 1;
        }
    }
    name_t.min(artist_t)
}

fn playlist_shelf_tier(shelf: &Shelf, q: &str) -> u8 {
    if q.is_empty() {
        return 0;
    }
    text_tier(&shelf.name, q).min(text_tier(&shelf.artist, q))
}

type PlatformRank = (bool, usize, i32, String, String);

fn platform_ranks(
    plugins: &[Plugin],
    primary_source: &str,
    source_order: &[String],
) -> HashMap<String, PlatformRank> {
    let primary = primary_source.trim();
    let mut map = HashMap::new();
    for p in plugins {
        if !p.lx {
            let user_tier = if !primary.is_empty() && p.enabled && p.id.eq_ignore_ascii_case(primary)
            {
                0
            } else if let Some(pos) = source_order
                .iter()
                .position(|id| id.eq_ignore_ascii_case(&p.id))
            {
                pos + 1
            } else {
                usize::MAX
            };
            map.entry(p.id.trim().to_ascii_lowercase())
                .or_insert((!p.enabled, user_tier, p.order, p.name.clone(), p.id.clone()));
        }
    }
    map
}

fn merge_ranked<T, K, FKey, FTier>(
    buckets: &HashMap<String, Vec<T>>,
    ranks: &HashMap<String, PlatformRank>,
    mut key_fn: FKey,
    mut tier_fn: FTier,
    cap: Option<usize>,
) -> Vec<T>
where
    T: Clone,
    K: Eq + std::hash::Hash,
    FKey: FnMut(&T) -> K,
    FTier: FnMut(&T) -> u8,
{
    let mut sources: Vec<(&String, PlatformRank)> = buckets
        .keys()
        .map(|src| {
            let rank = ranks.get(src).cloned().unwrap_or_else(|| {
                (true, usize::MAX, UNKNOWN_PLATFORM_ORDER, String::new(), src.clone())
            });
            (src, rank)
        })
        .collect();
    sources.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));

    let mut seen = HashSet::new();
    let mut entries: Vec<(u8, usize, PlatformRank, String, usize, T)> = Vec::new();
    for (src, rank) in sources {
        let Some(items) = buckets.get(src) else {
            continue;
        };
        let mut tier_slots = [0usize; 5];
        for (orig_idx, item) in items.iter().enumerate() {
            if !seen.insert(key_fn(item)) {
                continue;
            }
            let tier = tier_fn(item).min(4);
            let slot = tier_slots[tier as usize];
            tier_slots[tier as usize] += 1;
            entries.push((tier, slot, rank.clone(), src.clone(), orig_idx, item.clone()));
        }
    }
    entries.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(&b.2))
            .then_with(|| a.3.cmp(&b.3))
            .then_with(|| a.4.cmp(&b.4))
    });
    if let Some(limit) = cap {
        entries.truncate(limit);
    }
    entries.into_iter().map(|e| e.5).collect()
}

fn rank_shelves_by_kind(
    buckets: &HashMap<String, Vec<Shelf>>,
    ranks: &HashMap<String, PlatformRank>,
    q: &str,
    tokens: &[&str],
) -> Vec<Shelf> {
    let mut artists_map: HashMap<String, Vec<Shelf>> = HashMap::new();
    let mut albums_map: HashMap<String, Vec<Shelf>> = HashMap::new();
    let mut playlists_map: HashMap<String, Vec<Shelf>> = HashMap::new();
    for (src, rows) in buckets {
        for row in rows {
            match row.kind.as_str() {
                "artist" => artists_map.entry(src.clone()).or_default().push(row.clone()),
                "album" => albums_map.entry(src.clone()).or_default().push(row.clone()),
                "playlist" => playlists_map
                    .entry(src.clone())
                    .or_default()
                    .push(row.clone()),
                _ => {}
            }
        }
    }
    let mut merged = merge_ranked(
        &artists_map,
        ranks,
        shelf_dedup_key,
        |s| artist_shelf_tier(s, q),
        Some(ARTIST_CAP),
    );
    merged.extend(merge_ranked(
        &albums_map,
        ranks,
        shelf_dedup_key,
        |s| album_shelf_tier(s, q, tokens),
        Some(ALBUM_CAP),
    ));
    merged.extend(merge_ranked(
        &playlists_map,
        ranks,
        shelf_dedup_key,
        |s| playlist_shelf_tier(s, q),
        None,
    ));
    merged
}

impl Online {
    /// 对单个平台切片按相关性分层排序，用于写入单平台缓存。
    pub(super) fn rank_source_slice(
        &self,
        keyword: &str,
        tracks: &[Song],
        results: &[Shelf],
    ) -> (Vec<Song>, Vec<Shelf>) {
        let mut buckets = SearchBuckets::default();
        buckets.push_songs(tracks.to_vec());
        buckets.push_shelves(results.to_vec());
        let ranks = platform_ranks(&self.plugins, &self.primary_source, &self.source_order);
        let q = normalize_text(keyword);
        let tokens: Vec<&str> = q.split_whitespace().collect();
        let songs = merge_ranked(
            &buckets.songs,
            &ranks,
            |s| (s.source.trim().to_ascii_lowercase(), s.id.to_ascii_lowercase()),
            |s| song_tier(s, &q, &tokens),
            None,
        );
        let shelves = rank_shelves_by_kind(&buckets.shelves, &ranks, &q, &tokens);
        (songs, shelves)
    }

    /// 按来源合桶后重建全局搜索结果：精确匹配跨平台前置，同层严格遵循 manifest.order 权重。
    pub(super) fn append_results(&mut self, initial: bool, tracks: Vec<Song>, results: Vec<Shelf>) {
        if initial {
            self.search_buckets.clear();
        }
        self.search_buckets.push_songs(tracks);
        self.search_buckets.push_shelves(results);
        let ranks = platform_ranks(&self.plugins, &self.primary_source, &self.source_order);
        let q = normalize_text(&self.keyword);
        let tokens: Vec<&str> = q.split_whitespace().collect();
        self.songs = merge_ranked(
            &self.search_buckets.songs,
            &ranks,
            |s| (s.source.trim().to_ascii_lowercase(), s.id.to_ascii_lowercase()),
            |s| song_tier(s, &q, &tokens),
            None,
        );
        self.results = rank_shelves_by_kind(&self.search_buckets.shelves, &ranks, &q, &tokens);
    }
}
