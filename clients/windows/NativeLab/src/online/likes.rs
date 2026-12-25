// 进入页面时按需读取账号喜欢列表，手动同步可主动补全，按页交给曲库，拒收切号前的迟到响应。
use super::{
    content::songs,
    engine::{Group, Task},
    pages, Online, Result, Shelf, Song,
};
use std::collections::VecDeque;

#[derive(Default)]
pub struct Likes {
    pub message: String,
    pub pending: usize,
    pages: VecDeque<Vec<Song>>,
    failed: usize,
    totals: std::collections::HashMap<String, (usize, usize)>,
    pub extend_queue: bool,
    count: usize,
    previous: Option<usize>,
    next: Vec<(String, String, String, usize)>,
}

fn read(
    task: &Task,
    shelf: &Shelf,
    owner: &str,
    epoch: &str,
    paged: bool,
    mut offset: usize,
    all: bool,
) -> Result<()> {
    for _ in 0..5000 {
        if !task.active() {
            return Err("同步已取消");
        }
        let source = &shelf.source;
        let batch = if paged {
            let row = pages::request(&task.http, shelf, "liked", offset, offset == 0);
            match row {
                Ok(row) => {
                    let found = songs(&row["items"], source);
                    let next = pages::next(&row, offset)?;
                    if found.is_empty() && row["items"].as_array().is_some_and(|v| !v.is_empty()) {
                        return Err("喜欢列表格式无效");
                    }
                    let total = row["total"]
                        .as_u64()
                        .or_else(|| row["meta"]["trackCount"].as_u64())
                        .and_then(|n| usize::try_from(n).ok());
                    (found, next, total)
                }
                Err("当前音乐源不支持此操作") if offset == 0 => {
                    (pages::fetch_legacy_likes(&task.http, source)?.0, None, None)
                }
                Err(e) => return Err(e),
            }
        } else {
            (pages::fetch_legacy_likes(&task.http, source)?.0, None, None)
        };
        let (rows, next, total) = batch;
        for chunk in rows.chunks(200) {
            let source = source.clone();
            let (owner, epoch) = (owner.to_owned(), epoch.to_owned());
            let chunk = chunk.to_vec();
            task.deliver(move |o| o.accept_likes(&source, &owner, &epoch, chunk, total))?;
        }
        match next {
            Some(n) if !all => {
                let next = (source.clone(), owner.to_owned(), epoch.to_owned(), n);
                return task.deliver(move |o| {
                    if o.session_matches(&next.0, &next.1, &next.2) {
                        o.likes.next.push(next);
                    }
                });
            }
            Some(n) => offset = n,
            None => return Ok(()),
        }
    }
    Err("已达到本次分页上限")
}

impl Online {
    fn accept_likes(
        &mut self,
        id: &str,
        owner: &str,
        epoch: &str,
        mut rows: Vec<Song>,
        total: Option<usize>,
    ) {
        if !self.session_matches(id, owner, epoch)
            || !self
                .plugins
                .iter()
                .any(|p| p.id == id && p.logged_in && p.has_library)
        {
            return;
        }
        rows.retain(|s| s.source == id && !s.id.is_empty());
        let stats = self.likes.totals.entry(id.to_owned()).or_default();
        stats.0 = stats.0.max(total.unwrap_or_default());
        let base_rank = stats.1;
        for (offset, song) in rows.iter_mut().enumerate() {
            song.liked_rank.get_or_insert(base_rank + offset);
        }
        stats.1 += rows.len();
        self.likes.count += rows.len();
        self.likes.message = format!("已读取 {} 首", self.likes.count);
        self.likes.pages.push_back(rows);
    }
    pub fn likes_count(&self, loaded: usize) -> usize {
        // 全量同步会从第一页再读一次，保留上次总数，避免先把旧行和未读总数相加。
        if let Some(previous) = self.likes.previous {
            return previous.max(loaded);
        }
        self.likes.totals.values().fold(loaded, |n, (total, seen)| {
            n.saturating_add(total.saturating_sub(*seen))
        })
    }
    #[cfg(test)]
    pub(crate) fn fixture_likes(&mut self) {
        self.plugins[0].has_library = true;
        self.likes
            .totals
            .insert(self.plugins[0].id.clone(), (1288, 50));
        self.likes.message = "已读取 50 首".into();
    }
    pub fn can_sync_likes(&self) -> bool {
        self.plugins
            .iter()
            .any(|p| p.enabled && p.logged_in && p.has_library && !p.lx)
    }
    pub fn complete_favorites_queue(&mut self) {
        if self.likes.extend_queue && self.likes.pending == 0 && self.likes.pages.is_empty() {
            if self.likes.next.is_empty() {
                self.likes.extend_queue = false;
            } else {
                self.more_likes();
            }
        }
    }
    pub fn has_pending_likes_pages(&self) -> bool {
        !self.likes.pages.is_empty()
    }
    pub fn take_likes(&mut self) -> Option<Vec<Song>> {
        let page = self.likes.pages.pop_front();
        if self.likes.pending == 0 && self.likes.pages.is_empty() {
            self.likes.previous = None;
        }
        page
    }
    fn source_finished(&mut self, failed: bool) {
        self.likes.pending = self.likes.pending.saturating_sub(1);
        self.likes.failed += usize::from(failed);
        if self.likes.pending == 0 {
            self.likes.message = if !self.likes.next.is_empty() {
                format!("已读取 {} 首", self.likes.count)
            } else if self.likes.failed == 0 {
                format!("已同步 {} 首", self.likes.count)
            } else {
                format!("{} 个声源未完成，可重新同步", self.likes.failed)
            };
        }
    }
    pub fn load_first_likes(&mut self) {
        if self
            .plugins
            .iter()
            .any(|p| p.enabled && p.logged_in && p.has_library && !p.lx)
        {
            self.begin_likes(false);
        }
    }
    pub fn has_more_likes(&self) -> bool {
        !self.likes.next.is_empty()
    }
    pub fn likes_failed(&self) -> bool {
        self.likes.failed > 0 && self.likes.pending == 0
    }
    pub fn more_likes(&mut self) {
        if self.likes.pending > 0 || !self.likes.pages.is_empty() || self.likes.next.is_empty() {
            return;
        }
        let pages = std::mem::take(&mut self.likes.next);
        self.likes.pending = pages.len();
        self.request_likes(pages, false);
    }
    pub fn sync_likes(&mut self) {
        self.begin_likes(true);
    }
    fn begin_likes(&mut self, all: bool) {
        if self.likes.pending > 0 || !self.likes.pages.is_empty() {
            return;
        }
        let sources: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| p.enabled && p.logged_in && p.has_library && !p.lx)
            .map(|p| (p.id.clone(), p.owner.clone(), p.epoch.clone(), 0))
            .collect();
        let previous = (all && !self.likes.totals.is_empty()).then(|| {
            self.likes
                .totals
                .values()
                .map(|(total, seen)| (*total).max(*seen))
                .sum()
        });
        self.likes = Likes {
            previous,
            pending: sources.len(),
            ..Default::default()
        };
        if sources.is_empty() {
            self.likes.message = "请先登录支持资料库的声源".into();
            return;
        }
        self.likes.message = "正在同步喜欢…".into();
        self.request_likes(sources, all);
    }
    fn request_likes(&mut self, sources: Vec<(String, String, String, usize)>, all: bool) {
        let paged = self.paged;
        for (source, owner, epoch, offset) in sources {
            if !self.submit(Group::Likes, move |task| {
                let shelf = Shelf {
                    source,
                    kind: "liked".into(),
                    account: true,
                    ..Default::default()
                };
                let failed = read(task, &shelf, &owner, &epoch, paged, offset, all).is_err();
                task.deliver(move |o| o.source_finished(failed))
            }) {
                self.source_finished(true);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cloud_likes_enrich_restored_favorites_without_changing_ownership() {
        let mut m = crate::model::Model::new();
        let mut song = Song {
            source: "scope".into(),
            id: "42".into(),
            title: "曲目".into(),
            ..Default::default()
        };
        m.online.songs.push(song.clone());
        let id = m.prepare_remote(0, false).unwrap();
        m.media.favorites.push(id);
        song.artist = "歌手".into();
        song.artist_id = "a".into();
        song.album = "专辑".into();
        song.album_id = "b".into();
        song.cover = "https://example.invalid/cover".into();
        song.data = serde_json::json!({"ref":42});
        m.online.likes.pages.push_back(vec![song.clone()]);
        m.update_online();
        m.online
            .likes
            .pages
            .push_back(vec![m.online.songs[0].clone()]);
        m.update_online();
        assert_eq!(m.media.favorites, [id]);
        assert!(!m.media.cloud_likes.contains(&id));
        assert_eq!(m.shell.covers[&id], song.cover);
        let restored = &m.shell.streams[&id];
        assert_eq!(restored.artist_shelf().unwrap().id, "a");
        assert_eq!(restored.album_shelf().unwrap().id, "b");
        assert_eq!(restored.request()["data"]["ref"], 42);
    }
    #[test]
    fn account_change_and_mismatched_sources_cannot_append_likes() {
        let mut o = Online::default();
        o.plugins.push(super::super::Plugin {
            id: "scope".into(),
            logged_in: true,
            enabled: true,
            has_library: true,
            owner: "new".into(),
            epoch: "2".into(),
            ..Default::default()
        });
        let song = Song {
            source: "scope".into(),
            id: "1".into(),
            ..Default::default()
        };
        o.accept_likes("scope", "old", "1", vec![song.clone()], Some(999));
        assert_eq!(o.likes_count(2), 2);
        assert!(o.take_likes().is_none());
        o.accept_likes(
            "scope",
            "new",
            "2",
            vec![
                song,
                Song {
                    source: "unrelated".into(),
                    id: "2".into(),
                    ..Default::default()
                },
            ],
            Some(1288),
        );
        assert_eq!(o.likes_count(3), 1290);
        assert_eq!(o.take_likes().unwrap().len(), 1);
        o.likes.pending = 2;
        o.source_finished(true);
        o.source_finished(false);
        assert!(o.likes.message.contains("1 个声源"));
    }

    #[test]
    fn cross_platform_accept_likes_stamps_ranks_and_interleaves_without_burying() {
        let mut m = crate::model::Model::new();
        for id in ["alpha", "beta"] {
            m.online.plugins.push(super::super::Plugin {
                id: id.into(),
                name: id.into(),
                enabled: true,
                logged_in: true,
                has_library: true,
                owner: "u".into(),
                epoch: "1".into(),
                ..Default::default()
            });
        }
        let make = |source: &str, id: &str, liked_at: Option<u64>| Song {
            source: source.into(),
            id: id.into(),
            title: format!("{source}-{id}"),
            liked_at,
            ..Default::default()
        };
        // alpha 先整批到达 3 首，beta 后到达 2 首（均无精确时间戳）。
        m.online.accept_likes(
            "alpha",
            "u",
            "1",
            vec![
                make("alpha", "a0", None),
                make("alpha", "a1", None),
                make("alpha", "a2", None),
            ],
            Some(3),
        );
        m.online.accept_likes(
            "beta",
            "u",
            "1",
            vec![make("beta", "b0", None), make("beta", "b1", None)],
            Some(2),
        );
        while m.update_online() {}
        let ordered: Vec<&str> = m
            .media
            .sorted_favorites(
                crate::media::FavoriteSort::AddedDesc,
                &m.shell.streams,
                &m.online.plugins,
            )
            .into_iter()
            .map(|i| m.media.tracks[i].title.as_str())
            .collect();
        assert_eq!(
            ordered,
            ["alpha-a0", "beta-b0", "alpha-a1", "beta-b1", "alpha-a2"]
        );
    }
}
