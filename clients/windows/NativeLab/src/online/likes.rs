// 仅在点击同步时按账号分页读取喜欢列表，按页交给曲库，拒收切号前的迟到响应。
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
    count: usize,
}

fn read(task: &Task, shelf: &Shelf, owner: &str, epoch: &str, paged: bool) -> Result<()> {
    let mut offset = 0;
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
                    (found, next)
                }
                Err("当前音乐源不支持此操作") if offset == 0 => {
                    (pages::fetch_legacy_likes(&task.http, source)?.0, None)
                }
                Err(e) => return Err(e),
            }
        } else {
            (pages::fetch_legacy_likes(&task.http, source)?.0, None)
        };
        let (rows, next) = batch;
        for chunk in rows.chunks(200) {
            let source = source.clone();
            let (owner, epoch) = (owner.to_owned(), epoch.to_owned());
            let chunk = chunk.to_vec();
            task.deliver(move |o| o.accept_likes(&source, &owner, &epoch, chunk))?;
        }
        match next {
            Some(n) => offset = n,
            None => return Ok(()),
        }
    }
    Err("已达到本次分页上限")
}

impl Online {
    fn accept_likes(&mut self, id: &str, owner: &str, epoch: &str, mut rows: Vec<Song>) {
        if !self.session_matches(id, owner, epoch)
            || !self
                .plugins
                .iter()
                .any(|p| p.id == id && p.logged_in && p.has_library)
        {
            return;
        }
        rows.retain(|s| s.source == id && !s.id.is_empty());
        self.likes.count += rows.len();
        self.likes.message = format!("已读取 {} 首", self.likes.count);
        self.likes.pages.push_back(rows);
    }
    pub fn take_likes(&mut self) -> Option<Vec<Song>> {
        self.likes.pages.pop_front()
    }
    fn source_finished(&mut self, failed: bool) {
        self.likes.pending = self.likes.pending.saturating_sub(1);
        self.likes.failed += usize::from(failed);
        if self.likes.pending == 0 {
            self.likes.message = if self.likes.failed == 0 {
                format!("已同步 {} 首", self.likes.count)
            } else {
                format!("{} 个声源未完成，可重新同步", self.likes.failed)
            };
        }
    }
    pub fn sync_likes(&mut self) {
        if self.likes.pending > 0 || !self.likes.pages.is_empty() {
            return;
        }
        let sources: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| p.enabled && p.logged_in && p.has_library && !p.lx)
            .map(|p| (p.id.clone(), p.owner.clone(), p.epoch.clone()))
            .collect();
        self.likes = Likes {
            pending: sources.len(),
            ..Default::default()
        };
        if sources.is_empty() {
            self.likes.message = "请先登录支持资料库的声源".into();
            return;
        }
        self.likes.message = "正在同步喜欢…".into();
        let paged = self.paged;
        for (source, owner, epoch) in sources {
            if !self.submit(Group::Likes, move |task| {
                let shelf = Shelf {
                    source,
                    kind: "liked".into(),
                    account: true,
                    ..Default::default()
                };
                let failed = read(task, &shelf, &owner, &epoch, paged).is_err();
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
        o.accept_likes("scope", "old", "1", vec![song.clone()]);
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
        );
        assert_eq!(o.take_likes().unwrap().len(), 1);
        o.likes.pending = 2;
        o.source_finished(true);
        o.source_finished(false);
        assert!(o.likes.message.contains("1 个声源"));
    }
}
