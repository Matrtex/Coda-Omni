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
            Some(CommentItem {
                author,
                avatar,
                body,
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

impl Online {
    pub fn comments(&mut self, song: Song, latest: bool) {
        self.cancel(Group::Comments);
        self.comments.clear();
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
            let total = root["total"]
                .as_u64()
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or_default();
            let items = parse_comments(&root);
            let raw_count = items.len();
            let explicit_more = root["hasMore"].as_bool();
            task.deliver(move |o| {
                if !o.quality_state.matches_or_empty(&active_key) {
                    return;
                }
                let mut list = Vec::new();
                append_dedup(&mut list, items);
                let effective_total = total.max(list.len());
                let has_more = raw_count > 0
                    && explicit_more.unwrap_or(effective_total > list.len());
                o.comment_total = effective_total;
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
                    let total = root["total"]
                        .as_u64()
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or_default();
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
    fn parse_comments_preserves_user_avatars_and_normalizes_urls() {
        let root = json!({
            "items": [
                {
                    "user": { "nickname": "听友甲", "avatarUrl": "//img.example.test/a.jpg" },
                    "content": "前奏真绝"
                },
                {
                    "author": "听友乙",
                    "userPic": "http://img.example.test/{size}/b.jpg",
                    "content": "单曲循环"
                }
            ]
        });
        let parsed = parse_comments(&root);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].author, "听友甲");
        assert_eq!(parsed[0].avatar, "https://img.example.test/a.jpg");
        assert_eq!(parsed[0].body, "前奏真绝");
        assert_eq!(parsed[1].author, "听友乙");
        assert_eq!(parsed[1].avatar, "http://img.example.test/400/b.jpg");
    }

    #[test]
    fn append_dedup_skips_duplicate_author_body_pairs() {
        let mut items = vec![CommentItem {
            author: "甲".into(),
            avatar: String::new(),
            body: "好听".into(),
        }];
        let added = append_dedup(
            &mut items,
            vec![
                CommentItem {
                    author: "甲".into(),
                    avatar: "https://a.test/1.jpg".into(),
                    body: "好听".into(),
                },
                CommentItem {
                    author: "乙".into(),
                    avatar: String::new(),
                    body: "循环一天".into(),
                },
            ],
        );
        assert_eq!(added, 1);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].author, "乙");
    }
}
