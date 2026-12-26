// 独立拉取卡片播放队列。逐页交给播放端，不覆盖搜索或正在浏览的详情。
use super::{
    content,
    engine::{Group, Task},
    pages, Online, Result, Shelf, Song,
};

pub(super) struct Request {
    item: Shelf,
    session: (String, String),
    started: bool,
    next: Option<usize>,
    page: Option<(Vec<Song>, Option<usize>)>,
}
fn read(
    task: &Task,
    item: &Shelf,
    paged: bool,
    offset: usize,
) -> Result<(Vec<Song>, Option<usize>)> {
    if !paged && item.kind != "liked" {
        return Ok((content::legacy_detail(&task.http, item)?.0, None));
    }
    if paged {
        match pages::request(&task.http, item, &item.kind, offset, false) {
            Ok(row) => {
                let next = pages::next(&row, offset)?;
                let songs = content::songs(&row["items"], &item.source);
                if songs.is_empty() && next.is_some() {
                    return Err("无法读取歌单曲目");
                }
                return Ok((songs, next));
            }
            Err("当前音乐源不支持此操作") if item.kind == "liked" && offset == 0 => {}
            Err(error) => return Err(error),
        }
    }
    Ok((pages::fetch_legacy_likes(&task.http, &item.source)?.0, None))
}
impl Online {
    pub fn card_loading(&self, item: &Shelf) -> bool {
        self.direct.as_ref().is_some_and(|q| {
            !q.started
                && q.item.id == item.id
                && q.item.source == item.source
                && q.item.kind == item.kind
        })
    }
    // 首批先开播，余量不足十首时最多预取一页，不用整个歌单拖住 Bridge。
    pub fn refill_card_queue(&mut self, queue: &[usize], current: usize) {
        let Some(q) = &mut self.direct else {
            return;
        };
        let Some(offset) = q.next else {
            return;
        };
        if !queue.iter().rev().take(10).any(|&id| id == current) {
            return;
        }
        q.next = None;
        self.request_card_page(offset);
    }
    pub fn card_is_playing(&self, item: &Shelf) -> bool {
        self.playing_card.as_ref().is_some_and(|s| {
            (s.source.as_str(), s.kind.as_str(), s.id.as_str())
                == (item.source.as_str(), item.kind.as_str(), item.id.as_str())
        })
    }
    pub fn remember_card(&mut self, item: Option<Shelf>) {
        self.playing_card = item;
    }
    pub fn stop_card_queue(&mut self) {
        self.cancel(Group::CardQueue);
        self.direct = None;
        self.playing_card = None;
    }
    pub fn cancel_pending_card(&mut self) {
        if self.direct.as_ref().is_some_and(|q| !q.started) {
            self.stop_card_queue();
        }
    }
    pub(super) fn release_card_source(&mut self, source: &str) {
        if self
            .direct
            .as_ref()
            .is_some_and(|q| q.item.source == source)
            || self
                .playing_card
                .as_ref()
                .is_some_and(|s| s.source == source)
        {
            self.stop_card_queue();
        }
    }
    pub fn play_card(&mut self, item: Shelf) {
        self.stop_card_queue();
        let Some(session) = self.session_token(&item.source) else {
            self.status = "该声源尚未启用".into();
            return;
        };
        if !self.session_matches(&item.source, &session.0, &session.1)
            || !matches!(item.kind.as_str(), "liked" | "playlist" | "album")
        {
            self.status = "当前卡片不可播放".into();
            return;
        }
        self.direct = Some(Request {
            item,
            session,
            started: false,
            next: None,
            page: None,
        });
        self.request_card_page(0);
    }
    fn request_card_page(&mut self, offset: usize) {
        let Some(q) = self.direct.as_ref() else {
            return;
        };
        let item = q.item.clone();
        let paged = self.paged;
        if !self.submit(Group::CardQueue, move |task| {
            let page = read(task, &item, paged, offset);
            task.deliver(move |o| match page {
                Ok(page) => {
                    if let Some(q) = o.direct.as_mut() {
                        q.page = Some(page);
                    }
                }
                Err(e) => {
                    o.direct = None;
                    o.status = e.into();
                }
            })
        }) {
            self.direct = None;
            self.status = "暂时无法加载歌单，请稍后重试".into();
        }
    }
    pub fn take_card_page(&mut self) -> Option<(bool, Vec<Song>)> {
        let q = self.direct.as_ref()?;
        q.page.as_ref()?;
        if !self.session_matches(&q.item.source, &q.session.0, &q.session.1) {
            self.stop_card_queue();
            return None;
        }
        let q = self.direct.as_mut()?;
        let (songs, next) = q.page.take()?;
        let first = !q.started;
        if first && songs.is_empty() {
            self.status = "暂无可播放的歌曲".into();
            self.direct = None;
            return None;
        }
        if first {
            self.playing_card = Some(q.item.clone());
            q.started = true;
        }
        q.next = next;
        if next.is_none() {
            self.direct = None;
        }
        Some((first, songs))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Model, Page},
        online::Plugin,
        shell::Cmd,
    };
    fn queued() -> Model {
        let mut m = Model::new();
        let p = Plugin {
            id: "test".into(),
            enabled: true,
            epoch: "a".into(),
            ..Default::default()
        };
        m.online.plugins.push(p);
        let s = Shelf {
            kind: "playlist".into(),
            source: "test".into(),
            id: "list".into(),
            ..Default::default()
        };
        m.online.shelves.push(s.clone());
        m.online.direct = Some(Request {
            item: s,
            session: ("".into(), "a".into()),
            started: false,
            next: None,
            page: Some((
                (0..3)
                    .map(|i| Song {
                        source: "test".into(),
                        id: i.to_string(),
                        title: format!("第{i}首"),
                        ..Default::default()
                    })
                    .collect(),
                None,
            )),
        });
        m
    }
    #[test]
    fn card_queue_does_not_replace_visible_results() {
        let mut m = queued();
        m.online.songs.push(Song {
            id: "search".into(),
            ..Default::default()
        });
        m.update_online();
        assert_eq!(m.page, Page::Home);
        assert_eq!(m.online.songs[0].id, "search");
        assert_eq!(m.media.queue.len(), 3);
        assert!(m.online.card_is_playing(&m.online.shelves[0]));
        m.command(Cmd::Clear);
        assert!(!m.online.card_is_playing(&m.online.shelves[0]));
    }
    #[test]
    fn large_list_refill_waits_for_near_end() {
        let mut m = queued();
        let q = m.online.direct.as_mut().unwrap();
        q.page.as_mut().unwrap().1 = Some(50);
        let shelf = q.item.clone();
        assert!(m.online.card_loading(&shelf));
        m.online.take_card_page().unwrap();
        assert!(!m.online.card_loading(&shelf));
        let ids = (0..50).collect::<Vec<_>>();
        m.online.refill_card_queue(&ids, 23);
        assert_eq!(m.online.direct.as_ref().unwrap().next, Some(50));
        m.online.refill_card_queue(&ids, 44);
        assert!(
            m.online.direct.is_none(),
            "离线测试没有 Bridge，请求已经消费并终止"
        );
    }
    #[test]
    fn cancelled_or_replaced_session_never_restarts_queue() {
        for replaced in [false, true] {
            let mut m = queued();
            if replaced {
                m.online.plugins[0].epoch = "b".into();
            } else {
                m.command(Cmd::Clear);
            }
            m.update_online();
            assert!(m.media.queue.is_empty());
        }
    }
}
