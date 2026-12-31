// 曲目评论解析与增量分页加载（支持最热/最新双标签去重追加与到底自动翻页）。
use super::{array, engine::Group, normalize_image_url, quality::song_key, string, CommentItem, Online, Song};
use serde_json::{json, Value};
use std::collections::HashSet;

const COMMENTS_PAGE_SIZE: usize = 25;

#[derive(Clone)]
pub(super) struct CommentCursor {
    song: Song,
    latest: bool,
    offset: usize,
    active_key: String,
}

fn parse_u64(v: &Value) -> Option<u64> {
    v.as_u64()
        .or_else(|| v.as_i64().filter(|&n| n >= 0).map(|n| n as u64))
        .or_else(|| v.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
}

fn format_epoch_date(raw: u64) -> String {
    // 兼容毫秒与秒级时间戳，转换到东八区 YYYY-MM-DD。
    let secs = if raw >= 100_000_000_000 {
        raw / 1000
    } else if raw >= 1_000_000_000 {
        raw
    } else {
        return String::new();
    };
    let days = ((secs + 8 * 3600) / 86_400) as i64;
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + i64::from(m <= 2);
    format!("{year}-{m:02}-{d:02}")
}

pub(super) fn parse_comments(root: &Value) -> Vec<CommentItem> {
    let pick = |vals: &[&Value]| vals.iter().map(|v| string(v)).find(|s| !s.is_empty());
    array(&root["items"])
        .filter_map(|row| {
            let body = pick(&[&row["content"], &row["text"]])?;
            let author = pick(&[
                &row["user"]["nickname"],
                &row["user"]["name"],
                &row["author"],
                &row["nickname"],
            ])
            .unwrap_or_else(|| "听友".into());
            let avatar = [
                &row["user"]["avatarUrl"],
                &row["user"]["avatar"],
                &row["user"]["avatar_url"],
                &row["user"]["picUrl"],
                &row["avatarUrl"],
                &row["avatar"],
                &row["userPic"],
                &row["picUrl"],
            ]
            .into_iter()
            .map(|v| normalize_image_url(&string(v)))
            .find(|s| !s.is_empty())
            .unwrap_or_default();
            let likes = [
                &row["likedCount"],
                &row["likeCount"],
                &row["praiseCount"],
                &row["likes"],
            ]
            .into_iter()
            .find_map(parse_u64)
            .unwrap_or(0);
            let time = pick(&[
                &row["timeStr"],
                &row["timeText"],
                &row["date"],
                &row["createdAt"],
            ])
            .unwrap_or_else(|| {
                [&row["time"], &row["timestamp"]]
                    .into_iter()
                    .find_map(parse_u64)
                    .map(format_epoch_date)
                    .unwrap_or_default()
            });
            Some(CommentItem {
                author,
                avatar,
                body,
                likes,
                time,
            })
        })
        .take(100)
        .collect()
}

fn append_dedup(existing: &mut Vec<CommentItem>, incoming: Vec<CommentItem>) -> usize {
    let mut seen: HashSet<(String, String)> = existing
        .iter()
        .map(|c| (c.author.clone(), c.body.clone()))
        .collect();
    let before = existing.len();
    for item in incoming {
        if seen.insert((item.author.clone(), item.body.clone())) {
            existing.push(item);
        }
    }
    existing.len() - before
}

fn parse_comment_total(root: &Value) -> usize {
    for key in ["total", "totalCount", "total_count", "commentCount", "comment_count"] {
        if let Some(n) = parse_u64(&root[key]).and_then(|v| usize::try_from(v).ok()) {
            return n;
        }
    }
    parse_comments(root).len()
}

pub(super) fn prefetch_count_path(song: &Song) -> String {
    let mut path = format!(
        "/api/tracks/{}/{}/comments?limit=1&countOnly=1&allowCrossSourceFallback=1",
        super::transport::escape(&song.source),
        super::transport::escape(&song.id),
    );
    if !song.title.trim().is_empty() {
        path.push_str("&title=");
        path.push_str(&super::transport::escape(song.title.trim()));
    }
    if !song.artist.trim().is_empty() {
        path.push_str("&artist=");
        path.push_str(&super::transport::escape(song.artist.trim()));
    }
    if !song.album.trim().is_empty() {
        path.push_str("&album=");
        path.push_str(&super::transport::escape(song.album.trim()));
    }
    path
}

impl Online {
    #[cfg(test)]
    pub(crate) fn comment_count_requested_key(&self) -> Option<&str> {
        self.comment_count_requested.as_deref()
    }

    pub(super) fn record_comment_count(&mut self, key: &str, count: usize) {
        if count == 0 {
            return;
        }
        if self.comment_count_cache.len() >= 128 && !self.comment_count_cache.contains_key(key) {
            self.comment_count_cache.clear();
        }
        self.comment_count_cache.insert(key.to_owned(), count);
    }

    /// 舞台态按曲目静默预取评论总数（走标准化 GET /api/tracks/{source}/{id}/comments?limit=1&countOnly=1，含跨源与平台扩展字段兜底）。
    pub fn prefetch_comment_count(&mut self, song: Song) {
        if song.source.is_empty() || song.id.is_empty() {
            return;
        }
        let active_key = song_key(&song);
        if let Some(&cached) = self.comment_count_cache.get(&active_key) {
            self.comment_total = self.comment_total.max(cached);
            self.comment_count_requested = Some(active_key);
            return;
        }
        if !self.ready
            || self.loading_comments()
            || self.comment_count_requested.as_deref() == Some(active_key.as_str())
        {
            return;
        }
        self.comment_count_requested = Some(active_key.clone());
        let path = prefetch_count_path(&song);
        let fallback_payload = song.has_extra().then(|| song.request());
        self.submit(Group::Comments, move |task| {
            let Ok(root) = task.http.get(&path) else {
                // 静默预取失败不污染全局状态栏，仅清掉请求标记留待下次或打开面板时重试。
                let _ = task.deliver(move |o| {
                    if o.comment_count_requested.as_deref() == Some(active_key.as_str()) {
                        o.comment_count_requested = None;
                    }
                });
                return Ok(());
            };
            let mut total = parse_comment_total(&root);
            // 某些平台（如酷狗/QQ）依赖 song.extra（hash/mid 等）获取评论，GET 返回 0 时自动以 countOnly POST 补查一次。
            if total == 0 {
                if let Some(song_payload) = fallback_payload {
                    if let Ok(post_root) = task.http.post(
                        "/api/comments",
                        &json!({
                            "song": song_payload,
                            "sort": "hot",
                            "limit": 1,
                            "offset": 0,
                            "countOnly": true
                        }),
                    ) {
                        total = parse_comment_total(&post_root);
                    }
                }
            }
            task.deliver(move |o| {
                o.record_comment_count(&active_key, total);
                if o.comment_count_requested.as_deref() == Some(active_key.as_str())
                    || o.quality_state.matches_or_empty(&active_key)
                {
                    o.comment_total = o.comment_total.max(total);
                }
            })
        });
    }

    pub fn comments(&mut self, song: Song, latest: bool) {
        if self.composer.sending { return; }
        self.cancel(Group::Comments);
        self.comments.clear();
        self.composer.writable = false;
        self.comments_latest = latest;
        self.comments_has_more = false;
        self.comments_loading_more = false;
        self.comment_cursor = None;
        let active_key = song_key(&song);
        let song_for_cursor = song.clone();
        self.submit(Group::Comments, move |task| {
            let root = task.http.post(
                "/api/comments",
                &json!({
                    "song": song.request(),
                    "sort": if latest { "latest" } else { "hot" },
                    "limit": COMMENTS_PAGE_SIZE,
                    "offset": 0
                }),
            )?;
            let total = parse_comment_total(&root);
            let items = parse_comments(&root);
            let raw_count = items.len();
            let explicit_more = root["hasMore"].as_bool();
            task.deliver(move |o| {
                if !o.quality_state.matches_or_empty(&active_key) {
                    return;
                }
                o.composer.writable = root["canPostComment"] == true && root["matchedSourceId"].is_null();
                let mut list = Vec::new();
                append_dedup(&mut list, items);
                let effective_total = total.max(list.len());
                let has_more = raw_count > 0
                    && explicit_more.unwrap_or(effective_total > list.len());
                o.comment_total = effective_total;
                o.record_comment_count(&active_key, effective_total);
                o.comments = list;
                o.comments_has_more = has_more;
                o.comments_loading_more = false;
                o.comment_cursor = has_more.then_some(CommentCursor {
                    song: song_for_cursor,
                    latest,
                    offset: raw_count,
                    active_key,
                });
            })
        });
    }

    /// 评论列表滚到底部附近时自动请求并去重追加下一页。
    pub fn more_comments(&mut self) {
        if !self.comments_has_more || self.comments_loading_more {
            return;
        }
        let Some(cursor) = self.comment_cursor.clone() else {
            self.comments_has_more = false;
            return;
        };
        self.comments_loading_more = true;
        let active_key = cursor.active_key.clone();
        let sort = if cursor.latest { "latest" } else { "hot" };
        let offset = cursor.offset;
        if !self.submit(Group::Comments, move |task| {
            let res = task.http.post(
                "/api/comments",
                &json!({
                    "song": cursor.song.request(),
                    "sort": sort,
                    "limit": COMMENTS_PAGE_SIZE,
                    "offset": offset
                }),
            );
            match res {
                Ok(root) => {
                    let total = parse_comment_total(&root);
                    let items = parse_comments(&root);
                    let raw_count = items.len();
                    let explicit_more = root["hasMore"].as_bool();
                    task.deliver(move |o| {
                        o.comments_loading_more = false;
                        if !o.quality_state.matches_or_empty(&active_key)
                            || o.comments_latest != cursor.latest
                        {
                            return;
                        }
                        let added = append_dedup(&mut o.comments, items);
                        let effective_total = o.comment_total.max(total).max(o.comments.len());
                        o.comment_total = effective_total;
                        let next_offset = offset.saturating_add(raw_count);
                        let has_more = raw_count > 0
                            && added > 0
                            && explicit_more.unwrap_or(effective_total > o.comments.len());
                        o.comments_has_more = has_more;
                        o.comment_cursor = has_more.then_some(CommentCursor {
                            song: cursor.song,
                            latest: cursor.latest,
                            offset: next_offset,
                            active_key,
                        });
                    })
                }
                Err(_) => task.deliver(|o| {
                    o.comments_loading_more = false;
                }),
            }
        }) {
            self.comments_loading_more = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_comments_preserves_user_avatars_likes_and_timestamps() {
        let root = json!({
            "items": [
                {
                    "user": { "nickname": "听友甲", "avatarUrl": "//img.example.test/a.jpg" },
                    "content": "前奏真绝",
                    "likedCount": 12480,
                    "timeStr": "2026年12月21日"
                },
                {
                    "author": "听友乙",
                    "userPic": "http://img.example.test/{size}/b.jpg",
                    "content": "单曲循环",
                    "likeCount": "66",
                    "time": 1704067200000u64
                }
            ]
        });
        let parsed = parse_comments(&root);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].author, "听友甲");
        assert_eq!(parsed[0].avatar, "https://img.example.test/a.jpg");
        assert_eq!(parsed[0].body, "前奏真绝");
        assert_eq!(parsed[0].likes, 12480);
        assert_eq!(parsed[0].time, "2026年12月21日");
        assert_eq!(parsed[1].author, "听友乙");
        assert_eq!(parsed[1].avatar, "http://img.example.test/400/b.jpg");
        assert_eq!(parsed[1].likes, 66);
        assert_eq!(parsed[1].time, "2024-01-01");
    }

    #[test]
    fn append_dedup_skips_duplicate_author_body_pairs() {
        let mut items = vec![CommentItem {
            author: "甲".into(),
            avatar: String::new(),
            body: "好听".into(),
            likes: 10,
            time: String::new(),
        }];
        let added = append_dedup(
            &mut items,
            vec![
                CommentItem {
                    author: "甲".into(),
                    avatar: "https://a.test/1.jpg".into(),
                    body: "好听".into(),
                    likes: 10,
                    time: String::new(),
                },
                CommentItem {
                    author: "乙".into(),
                    avatar: String::new(),
                    body: "循环一天".into(),
                    likes: 3,
                    time: "2026-12-25".into(),
                },
            ],
        );
        assert_eq!(added, 1);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].author, "乙");
        assert_eq!(items[1].likes, 3);
    }

    #[test]
    fn comment_count_prefetch_uses_cache_and_clears_request_on_track_switch() {
        let mut o = Online::default();
        let song = Song {
            source: "netease".into(),
            id: "1001".into(),
            ..Default::default()
        };
        let key = song_key(&song);
        o.record_comment_count(&key, 12_345);
        o.prefetch_comment_count(song.clone());
        assert_eq!(o.comment_total, 12_345);
        assert_eq!(o.comment_count_requested.as_deref(), Some(key.as_str()));
        // 切歌取消后重置当曲计数与请求态，但保留缓存以便回切秒显。
        o.cancel_playback();
        assert_eq!(o.comment_total, 0);
        assert!(o.comment_count_requested.is_none());
        o.prefetch_comment_count(song);
        assert_eq!(o.comment_total, 12_345);
    }

    #[test]
    fn prefetch_path_includes_cross_source_params_and_zero_does_not_poison_cache() {
        let song = Song {
            source: "kugou".into(),
            id: "kg-888".into(),
            title: "凄美地".into(),
            artist: "郭顶".into(),
            album: "飞行器的执行周期".into(),
            ..Default::default()
        };
        let path = prefetch_count_path(&song);
        assert!(path.starts_with("/api/tracks/kugou/kg-888/comments?limit=1&countOnly=1&allowCrossSourceFallback=1"));
        assert!(path.contains("&title="));
        assert!(path.contains("&artist="));
        assert!(path.contains("&album="));

        // 0 计数不应写入持久化缓存，避免瞬时失败或无元数据污染后续预取。
        let mut o = Online::default();
        let key = song_key(&song);
        o.record_comment_count(&key, 0);
        assert!(!o.comment_count_cache.contains_key(&key));
        assert_eq!(parse_comment_total(&json!({"total": "4321"})), 4321);
        assert_eq!(parse_comment_total(&json!({"totalCount": 99})), 99);
    }

    #[test]
    fn entering_stage_and_switching_tracks_prefetch_comment_count_and_badge_without_clicking() {
        let mut m = crate::model::Model::new();
        m.online.ready = true;
        let song_a = Song {
            source: "netease".into(),
            id: "441491828".into(),
            title: "水星记".into(),
            artist: "郭顶".into(),
            ..Default::default()
        };
        let song_b = Song {
            source: "kugou".into(),
            id: "kg-436346833".into(),
            title: "凄美地".into(),
            artist: "郭顶".into(),
            ..Default::default()
        };
        let id_a = m.media.prepare_stream("7:netease:441491828", crate::media::Track {
            path: Default::default(),
            title: song_a.title.clone(),
            artist: song_a.artist.clone(),
            album: String::new(),
            duration: 240.,
        });
        let id_b = m.media.prepare_stream("5:kugou:kg-436346833", crate::media::Track {
            path: Default::default(),
            title: song_b.title.clone(),
            artist: song_b.artist.clone(),
            album: String::new(),
            duration: 240.,
        });
        m.shell.streams.insert(id_a, song_a.clone());
        m.shell.streams.insert(id_b, song_b.clone());
        m.media.queue = vec![id_a, id_b];
        m.media.current = id_a;

        // 1. 进入舞台前不预取；进入舞台立即为当前曲目排队预取，未点击「评论」即可在 total 到达后显示徽章。
        assert!(m.online.comment_count_requested_key().is_none());
        m.click(crate::model::Action::Stage);
        assert!(m.stage.open);
        assert_eq!(
            m.online.comment_count_requested_key(),
            Some(song_key(&song_a).as_str())
        );
        m.online.comment_total = 15_600;
        assert_eq!(
            crate::stage::comment_badge_text_for_test(m.online.comment_total).as_deref(),
            Some("1.5万")
        );

        // 2. 舞台开启状态下切歌，立即重置旧计数并为新曲目排队预取（无需点击「评论」）。
        m.click(crate::model::Action::Step(1));
        assert_eq!(m.index(), id_b);
        assert_eq!(m.online.comment_total, 0);
        assert_eq!(
            m.online.comment_count_requested_key(),
            Some(song_key(&song_b).as_str())
        );
        m.online.comment_total = 328;
        assert_eq!(
            crate::stage::comment_badge_text_for_test(m.online.comment_total).as_deref(),
            Some("328")
        );
    }
}
