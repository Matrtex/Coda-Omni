// 对齐分页曲库与详情协议，在兼容桥接上仅按需拉取完整喜欢列表。
use super::{
    array,
    content::{shelves, songs},
    engine::Group,
    string,
    transport::{escape, Client},
    Online, Result, Shelf,
};
use serde_json::{json, Value};

#[derive(Clone)]
pub struct Cursor {
    shelf: Shelf,
    offset: usize,
    albums: Option<usize>,
}

impl Online {
    pub(super) fn reset_search(&mut self) {
        self.cancel(Group::Search);
        self.has_more = false;
        self.paging_paused = false;
        self.cursor = None;
    }

    pub(super) fn start_pages(&mut self, shelf: Shelf) {
        let albums = (shelf.kind == "artist").then_some(0);
        self.cursor = Some(Cursor {
            shelf,
            offset: 0,
            albums,
        });
        self.has_more = true;
        self.more();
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

    fn commit_page(&mut self, cursor: Cursor, tracks: Vec<super::Song>, albums: Vec<Shelf>) {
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
            .map(|s| (s.source.to_lowercase(), s.id.to_lowercase()))
            .collect();
        self.results.extend(
            albums
                .into_iter()
                .filter(|s| seen.insert((s.source.to_lowercase(), s.id.to_lowercase()))),
        );
        self.has_more = cursor.offset != usize::MAX || cursor.albums.is_some();
        self.cursor = self.has_more.then_some(cursor);
        self.paging_paused = false;
    }
}

fn fetch(task: &super::engine::Task, mut cursor: Cursor, paged: bool) -> Result<()> {
    let source = &cursor.shelf.source;
    let mut tracks = Vec::new();
    if !paged && cursor.shelf.kind == "liked" {
        let root = task
            .http
            .get(&format!("/api/sources/{}/library", escape(source)))?;
        if !root["likedSongs"].is_array() || !string(&root["error"]).is_empty() {
            return Err("喜欢列表暂不可用");
        }
        tracks = songs(&root["likedSongs"], source);
        cursor.offset = usize::MAX;
    } else if cursor.offset != usize::MAX {
        let kind = if cursor.shelf.kind == "artist" {
            "artist_songs"
        } else {
            &cursor.shelf.kind
        };
        let row = request(&task.http, &cursor.shelf, kind, cursor.offset)?;
        tracks = songs(&row["items"], source);
        if tracks.is_empty() && array(&row["items"]).next().is_some() {
            return Err("曲目数据无效");
        }
        cursor.offset = next(&row, cursor.offset)?.unwrap_or(usize::MAX);
    }
    if let Some(offset) = cursor.albums.filter(|_| task.active()) {
        // 歌曲到达即可展示。专辑失败时只重试专辑，避免再请求成功的歌曲页。
        let applied = cursor.clone();
        task.deliver(move |o| {
            o.commit_page(applied, tracks, vec![]);
            o.has_more = false;
        })?;
        let row = request(&task.http, &cursor.shelf, "artist_albums", offset)?;
        let albums = shelves(&json!({"albums":row["items"]}), source, false);
        cursor.albums = next(&row, offset)?;
        task.deliver(move |o| o.commit_page(cursor, vec![], albums))
    } else {
        task.deliver(move |o| o.commit_page(cursor, tracks, vec![]))
    }
}

fn request(client: &Client, shelf: &Shelf, kind: &str, offset: usize) -> Result<Value> {
    let row = if kind == "liked" {
        client.get(&format!(
            "/api/sources/{}/liked-songs?offset={offset}&limit=50",
            escape(&shelf.source)
        ))?
    } else {
        client.post(
            "/api/detail/page",
            &json!({
                "sourceId":shelf.source,"kind":kind,"id":shelf.id,"name":shelf.name,
                "offset":offset,"limit":if kind=="artist_albums" {30}else{50},"refresh":false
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

fn next(row: &Value, offset: usize) -> Result<Option<usize>> {
    let count = array(&row["items"]).count();
    let next = row["nextOffset"]
        .as_u64()
        .map(|n| n as usize)
        .unwrap_or(offset.saturating_add(count));
    let more = row["hasMore"]
        .as_bool()
        .unwrap_or_else(|| row["total"].as_u64().is_some_and(|n| n > next as u64));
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
    fn only_forward_pages_are_accepted() {
        assert_eq!(
            next(&json!({"items":[1],"hasMore":true,"nextOffset":8}), 7),
            Ok(Some(8))
        );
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
        let cursor = |offset| Cursor {
            shelf: Default::default(),
            offset,
            albums: None,
        };
        o.commit_page(cursor(2), vec![song("a"), song("B")], vec![]);
        assert!(o.can_prefetch());
        o.more();
        assert_eq!(o.cursor.as_ref().unwrap().offset, 2);
        assert!(o.has_more && !o.can_prefetch());
        o.commit_page(cursor(4), vec![song("b"), song("c")], vec![]);
        assert_eq!(
            o.songs.iter().map(|s| &s.id).collect::<Vec<_>>(),
            ["a", "B", "c"]
        );
        assert!(o.can_prefetch());
        o.page_error("超时");
        assert!(o.has_more && !o.can_prefetch());
        assert_eq!(o.cursor.as_ref().unwrap().offset, 4);
        o.reset_search();
        assert!(!o.has_more);
    }
}
