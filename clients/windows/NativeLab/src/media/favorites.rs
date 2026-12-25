// 喜欢曲目的时间戳解析、元信息记录与跨平台稳定排序，无时间戳时按平台原生喜欢顺序交错排布。

use super::Media;
use crate::online::{Plugin, Song};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

const LIKED_AT_KEYS: &[&str] = &[
    "likedAt",
    "liked_at",
    "addedAt",
    "added_at",
    "addTime",
    "add_time",
    "addtime",
    "favTime",
    "fav_time",
    "dateAdded",
    "date_added",
    "at",
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FavoriteSort {
    /// 添加时间 新→旧：优先按精确时间戳降序，无时间戳条目按各平台原生喜欢顺序交错排布。
    #[default]
    AddedDesc,
    /// 添加时间 旧→新：优先按精确时间戳升序，无时间戳条目按各平台原生喜欢逆序交错排布。
    AddedAsc,
    /// 按歌名升序。
    TitleAsc,
    /// 按歌手升序。
    ArtistAsc,
    /// 平台默认顺序：本地收藏在前，其余按平台分组并保留各平台喜欢列表原序。
    PlatformDefault,
}

impl<'de> Deserialize<'de> for FavoriteSort {
    /// 宽容反序列化 FavoriteSort：未知枚举或异常类型均回退 AddedDesc，避免降级配置清空全部偏好。
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let value = Option::<Value>::deserialize(deserializer).unwrap_or(None);
        Ok(match value.as_ref().and_then(Value::as_str) {
            Some("addedAsc") => Self::AddedAsc,
            Some("titleAsc") => Self::TitleAsc,
            Some("artistAsc") => Self::ArtistAsc,
            Some("platformDefault") => Self::PlatformDefault,
            _ => Self::AddedDesc,
        })
    }
}

impl FavoriteSort {
    pub const ALL: [Self; 5] = [
        Self::AddedDesc,
        Self::AddedAsc,
        Self::TitleAsc,
        Self::ArtistAsc,
        Self::PlatformDefault,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::AddedDesc => "最新添加",
            Self::AddedAsc => "最早添加",
            Self::TitleAsc => "歌名",
            Self::ArtistAsc => "歌手",
            Self::PlatformDefault => "按平台",
        }
    }

    pub const fn query_param(self) -> &'static str {
        match self {
            Self::AddedDesc => "addedDesc",
            Self::AddedAsc => "addedAsc",
            Self::TitleAsc => "titleAsc",
            Self::ArtistAsc => "artistAsc",
            Self::PlatformDefault => "platform",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FavoriteMeta {
    pub liked_at: Option<u64>,
    pub source_rank: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FavoritesCacheKey {
    pub len: usize,
    pub first: Option<usize>,
    pub last: Option<usize>,
    pub revision: u64,
    pub favorites_revision: u64,
    pub sort: FavoriteSort,
    pub streams: usize,
    pub plugins: usize,
}

pub(crate) fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn normalize_epoch_ms(raw: f64) -> Option<u64> {
    if !raw.is_finite() || raw <= 0.0 {
        return None;
    }
    let val = raw.trunc() as u64;
    if (100_000_000_000..=9_999_999_999_999).contains(&val) {
        Some(val)
    } else if (100_000_000..=9_999_999_999).contains(&val) {
        val.checked_mul(1000)
    } else {
        None
    }
}

fn parse_ascii_digits(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<i64>().ok()
}

fn days_from_civil(year: i64, month: u32, day: u32) -> Option<i64> {
    if !(1970..=2999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let is_leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let max_day = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap => 29,
        2 => 28,
        _ => return None,
    };
    if day == 0 || day > max_day {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let d = u64::from(day);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe as i64 - 719_468)
}

fn parse_iso_timestamp_ms(s: &str) -> Option<u64> {
    let text = s.trim();
    if text.len() < 10 {
        return None;
    }
    let b = text.as_bytes();
    if b[4] != b'-' || b[7] != b'-' {
        return None;
    }
    let year = parse_ascii_digits(text.get(0..4)?)?;
    let month = u32::try_from(parse_ascii_digits(text.get(5..7)?)?).ok()?;
    let day = u32::try_from(parse_ascii_digits(text.get(8..10)?)?).ok()?;
    let days = days_from_civil(year, month, day)?;
    let mut secs = days.checked_mul(86_400)?;
    let mut millis: i64 = 0;
    if text.len() > 10 {
        let sep = b[10];
        if sep != b'T' && sep != b't' && sep != b' ' {
            return None;
        }
        let rest = text.get(11..)?;
        if rest.len() < 8 || rest.as_bytes()[2] != b':' || rest.as_bytes()[5] != b':' {
            return None;
        }
        let hour = parse_ascii_digits(rest.get(0..2)?)?;
        let min = parse_ascii_digits(rest.get(3..5)?)?;
        let sec = parse_ascii_digits(rest.get(6..8)?)?;
        if !(0..24).contains(&hour) || !(0..60).contains(&min) || !(0..=60).contains(&sec) {
            return None;
        }
        secs = secs.checked_add(hour * 3600 + min * 60 + sec)?;
        let mut tail = rest.get(8..).unwrap_or("");
        if let Some(frac_rest) = tail.strip_prefix('.') {
            let frac_len = frac_rest.bytes().take_while(u8::is_ascii_digit).count();
            if frac_len == 0 || frac_len > 9 {
                return None;
            }
            let mut ms_val = 0_i64;
            for i in 0..3 {
                let d = frac_rest
                    .as_bytes()
                    .get(i)
                    .filter(|&&ch| i < frac_len && ch.is_ascii_digit())
                    .map_or(0, |&ch| i64::from(ch - b'0'));
                ms_val = ms_val * 10 + d;
            }
            millis = ms_val;
            tail = &frac_rest[frac_len..];
        }
        if !tail.is_empty() && !tail.eq_ignore_ascii_case("Z") {
            let sign = match tail.as_bytes()[0] {
                b'+' => 1_i64,
                b'-' => -1_i64,
                _ => return None,
            };
            let tz = &tail[1..];
            let (tzh, tzm) = if let Some((h, m)) = tz.split_once(':') {
                if !(1..=2).contains(&h.len()) || m.len() != 2 {
                    return None;
                }
                (parse_ascii_digits(h)?, parse_ascii_digits(m)?)
            } else if tz.len() == 4 && tz.is_ascii() && tz.bytes().all(|b| b.is_ascii_digit()) {
                (
                    parse_ascii_digits(tz.get(0..2)?)?,
                    parse_ascii_digits(tz.get(2..4)?)?,
                )
            } else {
                return None;
            };
            if !(0..=23).contains(&tzh) || !(0..60).contains(&tzm) {
                return None;
            }
            secs = secs.checked_sub(sign * (tzh * 3600 + tzm * 60))?;
        }
    }
    let total = secs.checked_mul(1000)?.checked_add(millis)?;
    u64::try_from(total)
        .ok()
        .filter(|&v| (100_000_000_000..=9_999_999_999_999).contains(&v))
}

pub fn parse_timestamp_value(val: &Value) -> Option<u64> {
    match val {
        Value::Number(n) => n.as_f64().and_then(normalize_epoch_ms),
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return None;
            }
            trimmed
                .parse::<f64>()
                .ok()
                .and_then(normalize_epoch_ms)
                .or_else(|| parse_iso_timestamp_ms(trimmed))
        }
        _ => None,
    }
}

pub fn parse_liked_at(item: &Value) -> Option<u64> {
    let obj = item.as_object()?;
    LIKED_AT_KEYS
        .iter()
        .find_map(|k| obj.get(*k).and_then(parse_timestamp_value))
        .or_else(|| {
            obj.get("data")
                .and_then(Value::as_object)
                .and_then(|d| LIKED_AT_KEYS.iter().find_map(|k| d.get(*k).and_then(parse_timestamp_value)))
        })
}

fn cmp_text_nonempty_first(a: &str, b: &str) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => a.cmp(b),
    }
}

impl Media {
    pub fn record_favorite_meta(
        &mut self,
        i: usize,
        liked_at: Option<u64>,
        source_rank: Option<usize>,
        is_new_cloud: bool,
    ) {
        let valid_ts = liked_at.filter(|&t| t > 0);
        let is_cloud = is_new_cloud || self.cloud_likes.contains(&i);
        let entry = self.favorite_meta.entry(i).or_default();
        if is_cloud {
            if let Some(ts) = valid_ts {
                entry.liked_at = Some(ts);
            }
            if let Some(rank) = source_rank {
                entry.source_rank = Some(rank);
            }
        } else {
            if entry.liked_at.is_none() {
                entry.liked_at = valid_ts;
            }
            if entry.source_rank.is_none() {
                entry.source_rank = source_rank;
            }
        }
        self.favorites_revision = self.favorites_revision.wrapping_add(1);
    }

    pub fn prune_favorite_meta(&mut self) {
        let active: HashSet<usize> = self.favorites.iter().copied().collect();
        self.favorite_meta.retain(|i, _| active.contains(i));
        self.favorites_revision = self.favorites_revision.wrapping_add(1);
    }

    /// 切换云端排序重载第一页前仅清空云端同步项，完整保留本地手动收藏。
    pub fn clear_cloud_favorites(&mut self) {
        if self.cloud_likes.is_empty() {
            return;
        }
        let cloud = std::mem::take(&mut self.cloud_likes);
        self.favorites.retain(|id| !cloud.contains(id));
        self.favorite_meta.retain(|id, _| !cloud.contains(id));
        self.favorites_revision = self.favorites_revision.wrapping_add(1);
    }

    pub fn favorites_timestamp_stats(&self) -> (usize, usize) {
        let total = self.favorites.len();
        let with_ts = self
            .favorites
            .iter()
            .filter(|i| {
                self.favorite_meta
                    .get(i)
                    .and_then(|m| m.liked_at)
                    .is_some_and(|t| t > 0)
            })
            .count();
        (with_ts, total)
    }

    pub fn sorted_favorites(
        &self,
        sort: FavoriteSort,
        streams: &HashMap<usize, Song>,
        plugins: &[Plugin],
    ) -> Vec<usize> {
        if self.favorites.len() <= 1 {
            return self.favorites.clone();
        }
        let plugin_order: HashMap<&str, usize> = plugins
            .iter()
            .enumerate()
            .map(|(idx, p)| (p.id.as_str(), idx + 1))
            .collect();

        struct Row<'a> {
            id: usize,
            fav_pos: usize,
            liked_at: Option<u64>,
            source_key: &'a str,
            bucket: &'a str,
            group_order: usize,
            local_owned: bool,
            source_rank: usize,
            title_key: String,
            artist_key: String,
        }

        let mut fallback_counts: HashMap<&str, usize> = HashMap::new();
        let mut rows = Vec::with_capacity(self.favorites.len());
        let need_text = matches!(sort, FavoriteSort::TitleAsc | FavoriteSort::ArtistAsc);

        for (fav_pos, &id) in self.favorites.iter().enumerate() {
            let meta = self.favorite_meta.get(&id).copied().unwrap_or_default();
            let liked_at = meta.liked_at.filter(|&t| t > 0);
            let source_key = streams.get(&id).map_or("", |s| s.source.as_str());
            let local_owned = !self.cloud_likes.contains(&id);
            let bucket = if local_owned { "" } else { source_key };
            let group_order = if source_key.is_empty() {
                0
            } else {
                plugin_order
                    .get(source_key)
                    .copied()
                    .unwrap_or(usize::MAX)
            };
            let next_rank = fallback_counts.entry(bucket).or_insert(0);
            let source_rank = meta.source_rank.unwrap_or(*next_rank);
            *next_rank = (*next_rank).max(source_rank.saturating_add(1));

            let (title_key, artist_key) = if need_text {
                let track = self.tracks.get(id);
                let title = track.map_or("", |t| t.title.trim()).to_lowercase();
                let artist = track
                    .map_or("", |t| {
                        let a = t.artist.trim();
                        if a.is_empty() {
                            t.album.trim()
                        } else {
                            a
                        }
                    })
                    .to_lowercase();
                (title, artist)
            } else {
                (String::new(), String::new())
            };

            rows.push(Row {
                id,
                fav_pos,
                liked_at,
                source_key,
                bucket,
                group_order,
                local_owned,
                source_rank,
                title_key,
                artist_key,
            });
        }

        // 旧→新无精确时间戳时，按各平台内倒序名次交错排列，使每个平台最早喜欢的曲目均位于前排。
        let mut max_untimestamped_rank: HashMap<&str, usize> = HashMap::new();
        if sort == FavoriteSort::AddedAsc {
            for r in &rows {
                if r.liked_at.is_none() {
                    let max_r = max_untimestamped_rank.entry(r.bucket).or_insert(0);
                    *max_r = (*max_r).max(r.source_rank);
                }
            }
        }

        rows.sort_by(|a, b| match sort {
            FavoriteSort::AddedDesc => match (a.liked_at, b.liked_at) {
                (Some(ta), Some(tb)) => tb.cmp(&ta).then_with(|| a.fav_pos.cmp(&b.fav_pos)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => a
                    .source_rank
                    .cmp(&b.source_rank)
                    .then_with(|| a.group_order.cmp(&b.group_order))
                    .then_with(|| a.source_key.cmp(b.source_key))
                    .then_with(|| a.fav_pos.cmp(&b.fav_pos)),
            },
            FavoriteSort::AddedAsc => match (a.liked_at, b.liked_at) {
                (Some(ta), Some(tb)) => ta.cmp(&tb).then_with(|| a.fav_pos.cmp(&b.fav_pos)),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => {
                    let rev_a = max_untimestamped_rank
                        .get(a.bucket)
                        .copied()
                        .unwrap_or(a.source_rank)
                        .saturating_sub(a.source_rank);
                    let rev_b = max_untimestamped_rank
                        .get(b.bucket)
                        .copied()
                        .unwrap_or(b.source_rank)
                        .saturating_sub(b.source_rank);
                    rev_a
                        .cmp(&rev_b)
                        .then_with(|| a.group_order.cmp(&b.group_order))
                        .then_with(|| a.source_key.cmp(b.source_key))
                        .then_with(|| b.fav_pos.cmp(&a.fav_pos))
                }
            },
            FavoriteSort::TitleAsc => cmp_text_nonempty_first(&a.title_key, &b.title_key)
                .then_with(|| cmp_text_nonempty_first(&a.artist_key, &b.artist_key))
                .then_with(|| a.fav_pos.cmp(&b.fav_pos)),
            FavoriteSort::ArtistAsc => cmp_text_nonempty_first(&a.artist_key, &b.artist_key)
                .then_with(|| cmp_text_nonempty_first(&a.title_key, &b.title_key))
                .then_with(|| a.fav_pos.cmp(&b.fav_pos)),
            FavoriteSort::PlatformDefault => a
                .group_order
                .cmp(&b.group_order)
                .then_with(|| a.source_key.cmp(b.source_key))
                .then_with(|| b.local_owned.cmp(&a.local_owned))
                .then_with(|| a.source_rank.cmp(&b.source_rank))
                .then_with(|| a.fav_pos.cmp(&b.fav_pos)),
        });

        rows.into_iter().map(|r| r.id).collect()
    }
}
