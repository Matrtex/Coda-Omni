// 对齐分页曲库与详情协议，支持账号隔离、非整页对齐游标、进度汇报与旧桥接 404 回退。
use super::{
    array,
    content::{detail_image, shelves, songs},
    engine::Group,
    string,
    transport::{escape, Client},
    DetailMeta, Online, Result, Shelf,
};
use serde_json::{json, Value};

#[derive(Clone)]
pub struct Cursor {
    shelf: Shelf,
    offset: usize,
    albums: Option<usize>,
    total: Option<usize>,
    session: Option<(String, String)>,
    refresh: bool,
}

pub struct DetailSnapshot {
    songs: Vec<super::Song>,
    results: Vec<Shelf>,
    cursor: Option<Cursor>,
    total: Option<usize>,
    paused: bool,
}

impl Online {
    pub fn detail_snapshot(&self) -> Option<DetailSnapshot> {
        // 超长列表回退时重新请求，避免历史栈长期保留大批歌曲和封面地址。
        let size = self.songs.len() + self.results.len();
        if size == 0 || size > 500 {
            return None;
        }
        Some(DetailSnapshot {
            songs: self.songs.clone(),
            results: self.results.clone(),
            cursor: self.cursor.clone(),
            total: self.page_total,
            paused: self.paging_paused,
        })
    }
    pub fn restore_detail(&mut self, data: DetailSnapshot) {
        self.restore_results(String::new(), data.songs, data.results);
        self.has_more = data.cursor.is_some();
        self.cursor = data.cursor;
        self.page_total = data.total;
        self.paging_paused = data.paused;
    }
    pub(super) fn session_token(&self, source: &str) -> Option<(String, String)> {
        self.plugins
            .iter()
            .find(|p| p.id == source && !p.lx)
            .map(|p| (p.owner.clone(), p.epoch.clone()))
    }

    pub(super) fn session_matches(&self, source: &str, owner: &str, epoch: &str) -> bool {
        self.plugins
            .iter()
            .any(|p| p.id == source && p.enabled && !p.lx && p.owner == owner && p.epoch == epoch)
    }

    pub(super) fn reset_search(&mut self) {
        self.cancel(Group::Search);
        self.search_buckets.clear();
        self.has_more = false;
        self.paging_paused = false;
        self.cursor = None;
        self.page_total = None;
        self.detail_meta = None;
    }

    pub fn page_progress(&self) -> Option<(usize, usize)> {
        let total = self.page_total?;
        if total == 0 {
            return None;
        }
        Some((self.songs.len(), total.max(self.songs.len())))
    }

    pub(super) fn start_pages(&mut self, shelf: Shelf) {
        let albums = (shelf.kind == "artist").then_some(0);
        let session = (shelf.account || shelf.kind == "liked" || shelf.kind == "playlist")
            .then(|| self.session_token(&shelf.source))
            .flatten();
        let total = shelf.track_count.and_then(|n| usize::try_from(n).ok());
        self.page_total = total;
        self.cursor = Some(Cursor {
            shelf,
            offset: 0,
            albums,
            total,
            session,
            refresh: false,
        });
        self.has_more = true;
        self.more();
    }

    pub fn has_album_cursor(&self) -> bool {
        self.cursor.as_ref().is_some_and(|c| c.albums.is_some())
    }
    pub fn paging(&self) -> bool {
        self.cursor.is_some() && !self.has_more
    }
    pub fn can_prefetch(&self) -> bool {
        self.has_more && !self.paging_paused
    }

    pub fn more(&mut self) {
        if !self.has_more {
            return;
        }
        let Some(cursor) = self.cursor.clone() else {
            return;
        };
        self.has_more = false;
        self.paging_paused = false;
        let paged = self.paged;
        // 提交或网络请求失败时仍保留原游标，等待显式重试。
        if !self.submit(Group::Search, move |task| {
            if let Err(error) = fetch(task, cursor, paged) {
                task.deliver(move |o| o.page_error(error))?;
            }
            Ok(())
        }) {
            self.page_error("分页请求未能提交，请点击加载更多重试");
        }
    }

    fn page_error(&mut self, error: &'static str) {
        self.status = error.into();
        self.has_more = self.cursor.is_some();
        self.paging_paused = true;
    }

    fn commit_page(
        &mut self,
        cursor: Cursor,
        tracks: Vec<super::Song>,
        albums: Vec<Shelf>,
        meta: Option<DetailMeta>,
    ) {
        if let Some((owner, epoch)) = &cursor.session {
            if !self.session_matches(&cursor.shelf.source, owner, epoch) {
                self.reset_search();
                return;
            }
        }
        if let Some(meta) = meta {
            self.detail_meta = Some(meta);
        }
        let mut seen: std::collections::HashSet<_> = self
            .songs
            .iter()
            .map(|s| (s.source.to_lowercase(), s.id.to_lowercase()))
            .collect();
        self.songs.extend(
            tracks
                .into_iter()
                .filter(|s| seen.insert((s.source.to_lowercase(), s.id.to_lowercase()))),
        );
        let mut seen: std::collections::HashSet<_> = self
            .results
            .iter()
            .map(|s| (s.kind.clone(), s.source.to_lowercase(), s.id.to_lowercase()))
            .collect();
        self.results.extend(albums.into_iter().filter(|s| {
            seen.insert((s.kind.clone(), s.source.to_lowercase(), s.id.to_lowercase()))
        }));
        if let Some(total) = cursor.total {
            self.page_total = Some(
                self.page_total
                    .unwrap_or(0)
                    .max(total)
                    .max(self.songs.len()),
            );
        }
        self.has_more = cursor.offset != usize::MAX || cursor.albums.is_some();
        self.cursor = self.has_more.then_some(cursor);
        self.paging_paused = false;
    }

    /// 为封面流缺少或封面失效的云端卡片按需后台轻量探测封面（每张卡仅探测一次，不抢占翻卡曲目状态）。
    pub fn prefetch_flow_cover(&mut self, card_key: String, shelf: Shelf) -> bool {
        if !self.ready
            || !matches!(shelf.kind.as_str(), "playlist" | "album" | "liked")
            || !self.available(&shelf.source)
            || !self.flow_cover_probed.insert(card_key.clone())
        {
            return false;
        }
        let paged = self.paged;
        self.submit(Group::Image, move |task| {
            let mut urls = Vec::new();
            let mut push = |u: String| {
                let t = u.trim();
                if !t.is_empty() && !urls.iter().any(|e| e == t) && urls.len() < 4 {
                    urls.push(t.to_owned());
                }
            };
            if paged || shelf.kind == "liked" {
                let kind = if shelf.kind == "artist" {
                    "artist_songs"
                } else {
                    shelf.kind.as_str()
                };
                let row = if kind == "liked" {
                    task.http.get(&format!(
                        "/api/sources/{}/liked-songs?offset=0&limit=4",
                        escape(&shelf.source)
                    ))
                } else {
                    task.http.post(
                        "/api/detail/page",
                        &json!({
                            "sourceId": shelf.source,
                            "kind": kind,
                            "id": shelf.id,
                            "name": shelf.name,
                            "artist": shelf.artist,
                            "offset": 0,
                            "limit": 4,
                            "refresh": false
                        }),
                    )
                };
                if let Ok(v) = row {
                    push(detail_image(&v["meta"]));
                    for s in songs(&v["items"], &shelf.source).into_iter().take(4) {
                        push(s.cover);
                    }
                }
            } else if let Ok((tracks, _, meta)) = super::content::legacy_detail(&task.http, &shelf)
            {
                if let Some(m) = meta {
                    push(m.cover);
                }
                for s in tracks.into_iter().take(4) {
                    push(s.cover);
                }
            }
            if !urls.is_empty() {
                let _ = task.deliver(move |o| {
                    o.flow_cover_resolved.push((card_key, urls));
                    o.content_rev = o.content_rev.wrapping_add(1);
                });
            }
            Ok(())
        })
    }

    pub fn take_flow_covers(&mut self) -> Vec<(String, Vec<String>)> {
        std::mem::take(&mut self.flow_cover_resolved)
    }

    #[cfg(test)]
    pub(crate) fn inject_flow_cover_for_test(&mut self, card_key: String, urls: Vec<String>) {
        self.flow_cover_resolved.push((card_key, urls));
    }
}

pub(super) fn fetch_legacy_likes(
    client: &Client,
    source: &str,
) -> Result<(Vec<super::Song>, Option<usize>)> {
    let root = client.get(&format!("/api/sources/{}/library", escape(source)))?;
    if !root["likedSongs"].is_array() || !string(&root["error"]).is_empty() {
        return Err("喜欢列表暂不可用");
    }
    let tracks = songs(&root["likedSongs"], source);
    let total = Some(tracks.len());
    Ok((tracks, total))
}

fn fetch(task: &super::engine::Task, mut cursor: Cursor, paged: bool) -> Result<()> {
    let source = &cursor.shelf.source;
    let mut tracks = Vec::new();
    let mut meta: Option<DetailMeta> = None;
    if !paged && cursor.shelf.kind == "liked" {
        let (list, total) = fetch_legacy_likes(&task.http, source)?;
        tracks = list;
        cursor.total = total;
        cursor.offset = usize::MAX;
    } else if cursor.offset != usize::MAX {
        let kind = if cursor.shelf.kind == "artist" {
            "artist_songs"
        } else {
            &cursor.shelf.kind
        };
        let row = match request(
            &task.http,
            &cursor.shelf,
            kind,
            cursor.offset,
            cursor.refresh,
        ) {
            Ok(v) => v,
            // 兼容旧版 Bridge 未提供 liked-songs 分页接口（404）时回退至完整 /library。
            Err("当前音乐源不支持此操作") if kind == "liked" && cursor.offset == 0 => {
                let (list, total) = fetch_legacy_likes(&task.http, source)?;
                cursor.total = total;
                cursor.offset = usize::MAX;
                cursor.refresh = false;
                return task.deliver(move |o| o.commit_page(cursor, list, vec![], None));
            }
            Err(e) => return Err(e),
        };
        tracks = songs(&row["items"], source);
        if tracks.is_empty() && array(&row["items"]).next().is_some() {
            return Err("曲目数据无效");
        }
        let cover = detail_image(&row["meta"]);
        let bio = string(&row["meta"]["description"]);
        let evidence = crate::poster::ArtistEvidence::for_shelf(&cursor.shelf.kind, &row["meta"]);
        if !cover.is_empty() || !bio.is_empty() || !evidence.genres.is_empty() {
            meta = Some(DetailMeta {
                evidence,
                source: cursor.shelf.source.clone(),
                id: cursor.shelf.id.clone(),
                cover,
                bio,
            });
        }
        if let Some(total) = row["total"]
            .as_u64()
            .or_else(|| row["meta"]["trackCount"].as_u64())
            .and_then(|n| usize::try_from(n).ok())
        {
            cursor.total = Some(cursor.total.unwrap_or(0).max(total));
        }
        cursor.offset = next(&row, cursor.offset)?.unwrap_or(usize::MAX);
        cursor.refresh = false;
    }
    if let Some(offset) = cursor.albums.filter(|_| task.active()) {
        // 歌曲到达即可展示。专辑失败时只重试专辑，避免再请求成功的歌曲页。
        let applied = cursor.clone();
        let page_meta = meta.take();
        task.deliver(move |o| {
            o.commit_page(applied, tracks, vec![], page_meta);
            o.has_more = false;
        })?;
        let row = request(&task.http, &cursor.shelf, "artist_albums", offset, false)?;
        let albums = shelves(&json!({"albums": row["items"]}), source, false);
        cursor.albums = next(&row, offset)?;
        task.deliver(move |o| o.commit_page(cursor, vec![], albums, None))
    } else {
        task.deliver(move |o| o.commit_page(cursor, tracks, vec![], meta))
    }
}

pub(super) fn request(
    client: &Client,
    shelf: &Shelf,
    kind: &str,
    offset: usize,
    refresh: bool,
) -> Result<Value> {
    let row = if kind == "liked" {
        let suffix = if refresh { "&refresh=true" } else { "" };
        client.get(&format!(
            "/api/sources/{}/liked-songs?offset={offset}&limit=50{suffix}",
            escape(&shelf.source)
        ))?
    } else {
        client.post(
            "/api/detail/page",
            &json!({
                "sourceId": shelf.source,
                "kind": kind,
                "id": shelf.id,
                "name": shelf.name,
                "artist": shelf.artist,
                "offset": offset,
                "limit": if kind == "artist_albums" { 30 } else { 50 },
                "refresh": refresh
            }),
        )?
    };
    if row["sourceId"] != shelf.source
        || !row["items"].is_array()
        || !string(&row["error"]).is_empty()
    {
        return Err("详情页返回了错误的来源或格式");
    }
    Ok(row)
}

pub(super) fn next(row: &Value, offset: usize) -> Result<Option<usize>> {
    let count = array(&row["items"]).count();
    let next = match row.get("nextOffset").and_then(Value::as_u64) {
        Some(n) => usize::try_from(n).map_err(|_| "无效的分页游标")?,
        None => offset.saturating_add(count),
    };
    let explicit_more = row["hasMore"].as_bool();
    let more = match explicit_more {
        Some(flag) => flag,
        None => count > 0 && row["total"].as_u64().is_some_and(|n| n > next as u64),
    };
    if !more {
        return Ok(None);
    }
    if next <= offset || count == 0 || next > i32::MAX as usize {
        return Err("无效的分页游标");
    }
    Ok(Some(next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_forward_and_non_aligned_pages_are_accepted() {
        assert_eq!(
            next(&json!({"items":[1],"hasMore":true,"nextOffset":8}), 7),
            Ok(Some(8))
        );
        // 非整页对齐：limit=50 实际返回 36 条且 nextOffset=36 时继续从 36 拉取。
        assert_eq!(
            next(
                &json!({"items":vec![1;36],"total":120,"nextOffset":36,"hasMore":true}),
                0
            ),
            Ok(Some(36))
        );
        // 省略 hasMore 且为空页时不误报错误游标，而是平稳结束。
        assert_eq!(next(&json!({"items":[],"total":100}), 0), Ok(None));
        assert!(next(&json!({"items":[1],"hasMore":true,"nextOffset":7}), 7).is_err());
        assert!(next(&json!({"items":[],"hasMore":true,"nextOffset":9}), 7).is_err());
        assert_eq!(next(&json!({"items":[1],"hasMore":false}), 7), Ok(None));
    }

    #[test]
    fn overlapping_pages_and_failed_submit_keep_cursor() {
        use crate::online::Song;
        let mut o = Online::default();
        let song = |id: &str| Song {
            source: "test".into(),
            id: id.into(),
            ..Default::default()
        };
        let cursor = |offset, total| Cursor {
            shelf: Default::default(),
            offset,
            albums: None,
            total,
            session: None,
            refresh: false,
        };
        o.commit_page(cursor(2, Some(10)), vec![song("a"), song("B")], vec![], None);
        assert_eq!(o.page_progress(), Some((2, 10)));
        assert!(o.can_prefetch());
        o.more();
        assert_eq!(o.cursor.as_ref().unwrap().offset, 2);
        assert!(o.has_more && !o.can_prefetch());
        o.commit_page(cursor(4, Some(10)), vec![song("b"), song("c")], vec![], None);
        assert_eq!(
            o.songs.iter().map(|s| &s.id).collect::<Vec<_>>(),
            ["a", "B", "c"]
        );
        assert_eq!(o.page_progress(), Some((3, 10)));
        assert!(o.can_prefetch());
        o.page_error("超时");
        assert!(o.has_more && !o.can_prefetch());
        assert_eq!(o.cursor.as_ref().unwrap().offset, 4);
        o.reset_search();
        assert!(!o.has_more);
        assert_eq!(o.page_progress(), None);
    }

    #[test]
    fn account_switch_drops_late_page_result() {
        use crate::online::{Plugin, Song};
        let mut o = Online::default();
        o.plugins.push(Plugin {
            id: "mock".into(),
            enabled: true,
            owner: "user-2".into(),
            epoch: "2".into(),
            ..Default::default()
        });
        let stale_cursor = Cursor {
            shelf: Shelf {
                source: "mock".into(),
                kind: "liked".into(),
                account: true,
                ..Default::default()
            },
            offset: 50,
            albums: None,
            total: Some(100),
            session: Some(("user-1".into(), "1".into())),
            refresh: false,
        };
        o.commit_page(
            stale_cursor,
            vec![Song {
                source: "mock".into(),
                id: "old".into(),
                ..Default::default()
            }],
            vec![],
            None,
        );
        assert!(o.songs.is_empty());
        assert!(!o.has_more);
        assert_eq!(o.page_progress(), None);
    }
}
