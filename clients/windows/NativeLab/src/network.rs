// 从插件运行时接收增量结果，保持播放、封面和异步歌词与当前曲目绑定。
use crate::paint::Rect;
use crate::view::Scene;
use crate::{
    media::Track,
    model::{Model, Page},
    shell::{Cmd, Panel},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
};
use windows::core::Result;

use crate::online::{Shelf, Song};
pub struct SearchState {
    query: String,
    source: String,
    scroll: f32,
    results: Vec<Shelf>,
    songs: Vec<Song>,
}
pub struct Fetch {
    first: (String, String),
    seen: usize,
    rounds: u8,
}

fn track(song: &Song) -> Track {
    Track {
        path: PathBuf::new(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        album: song.album.clone(),
        duration: song.duration,
    }
}
fn key(song: &Song) -> String {
    format!("{}:{}:{}", song.source.len(), song.source, song.id)
}
impl Model {
    pub fn restore_search(&mut self) {
        self.shell.fetch = None;
        if let Some(v) = self
            .shell
            .saved_search
            .take()
            .filter(|s| s.query == self.shell.query && s.source == self.online.selected)
        {
            self.online.restore_results(v.query, v.songs, v.results);
            self.scroll = v.scroll;
            self.target = v.scroll;
        } else if !self.mosaic.library_only {
            self.online.search(&self.shell.query);
        }
    }
    fn grow_queue(&mut self) {
        let Some(f) = &mut self.shell.fetch else {
            return;
        };
        if self
            .online
            .songs
            .first()
            .is_none_or(|s| s.source != f.first.0 || s.id != f.first.1)
            || f.seen > self.online.songs.len()
        {
            self.shell.fetch = None;
            return;
        }
        for song in &self.online.songs[f.seen..] {
            let i = self.media.prepare_stream(&key(song), track(song));
            self.shell.streams.insert(i, song.clone());
            self.shell.covers.insert(i, song.cover.clone());
            self.media.enqueue(i);
        }
        f.seen = self.online.songs.len();
        if self.online.can_prefetch() && f.rounds > 0 {
            f.rounds -= 1;
            self.online.more();
        }
    }
    pub fn cancel_resolution(&mut self) {
        self.shell.resolve = None;
        self.media.cancel_quality();
        self.online.cancel_playback();
    }
    pub fn network_command(&mut self, c: Cmd) {
        use Cmd::*;
        match c {
            Choose(id) => {
                self.shell.saved_search = None;
                self.online.select(id);
                self.hide_panel();
                if self.page == Page::Search && !self.shell.query.is_empty() {
                    self.online.search(&self.shell.query);
                }
            }
            More => {
                self.online.more();
            }
            Refresh => self.online.refresh(),
            Install(i) => {
                if self.online.accepted {
                    self.online.install(i);
                } else {
                    self.shell.pending_install = self.online.catalog.get(i).map(|p| p.id.clone());
                    self.show_panel(Panel::Disclaimer);
                }
            }
            Uninstall(i) => {
                self.online.uninstall(i);
                self.hide_panel();
            }
            Enable(i) => {
                self.online.toggle(i);
            }
            Auth(i) => {
                if self.online.plugins.get(i).is_some_and(|p| p.logged_in) {
                    self.online.logout(i);
                } else {
                    self.online.login(i);
                }
            }
            Accept => {
                if self.online.ready {
                    self.online.accept();
                } else {
                    self.shell.notice("插件服务尚未就绪，已保留待导入文件");
                    if !self.online.busy() {
                        self.online.refresh();
                    }
                }
            }
            Remote(i, recommend) => {
                let source = if recommend {
                    &self.online.recommend
                } else {
                    &self.online.songs
                };
                if i >= source.len() {
                    return;
                }
                // 从封面流的回退专辑点播时，排除其他专辑的推荐曲目。
                let subset = if recommend && self.page == Page::Flow {
                    let Some(indices) = self.shell.flow.recommendation() else {
                        return;
                    };
                    if indices.binary_search(&i).is_err() {
                        return;
                    }
                    Some(indices)
                } else {
                    None
                };
                let count = subset.map_or(source.len(), <[usize]>::len);
                let mut ids = Vec::with_capacity(count);
                let mut selected = None;
                for slot in 0..count {
                    let n = subset.map_or(slot, |indices| indices[slot]);
                    let Some(song) = source.get(n) else {
                        continue;
                    };
                    let id = self.media.prepare_stream(&key(song), track(song));
                    self.shell.streams.insert(id, song.clone());
                    self.shell.covers.insert(id, song.cover.clone());
                    if n == i {
                        selected = Some(id);
                    }
                    ids.push(id);
                }
                if !recommend && matches!(self.page, Page::Remote | Page::Flow) {
                    self.shell.fetch = Some(Fetch {
                        first: (source[0].source.clone(), source[0].id.clone()),
                        seen: source.len(),
                        rounds: 30,
                    });
                }
                if let Some(id) = selected {
                    self.cancel_resolution();
                    self.media.play_list(&ids, id);
                }
            }
            Shelf(i, result) => {
                let list = if result {
                    &self.online.results
                } else {
                    &self.online.shelves
                };
                self.open_remote_detail(list.get(i).cloned());
            }
            SongDetail(i, recommend, artist) => {
                let rows = if recommend {
                    &self.online.recommend
                } else {
                    &self.online.songs
                };
                let item = rows.get(i).and_then(|s| {
                    if artist {
                        s.artist_shelf()
                    } else {
                        s.album_shelf()
                    }
                });
                self.open_remote_detail(item);
            }
            ShelfArtist(i, result) => {
                let rows = if result {
                    &self.online.results
                } else {
                    &self.online.shelves
                };
                self.open_remote_detail(rows.get(i).and_then(crate::online::Shelf::artist_shelf));
            }
            Quality(i) => {
                let requested = self.online.qualities.get(i).cloned().unwrap_or_default();
                if let Some((id, song)) = self
                    .shell
                    .current
                    .as_ref()
                    .filter(|(id, _)| *id == self.index() && self.media.queue.contains(id))
                {
                    if requested.is_empty() {
                        return;
                    }
                    self.media.cancel_quality();
                    self.shell.resolve = Some((*id, Some(requested.clone())));
                    self.online.resolve_song(song.clone(), &requested, true);
                }
                self.hide_panel();
            }
            Comments(latest) => self.request_comments(latest),
            _ => {}
        }
    }
    pub fn open_remote_detail(&mut self, target: Option<Shelf>) {
        let Some(item) = target else {
            self.shell.notice("缺少精确的歌手或专辑标识");
            return;
        };
        self.shell.fetch = None;
        self.shell.shelf_start = 0;
        if self.page == Page::Search {
            self.shell.saved_search = Some(SearchState {
                query: self.shell.query.clone(),
                source: self.online.selected.clone(),
                scroll: self.scroll,
                results: std::mem::take(&mut self.online.results),
                songs: std::mem::take(&mut self.online.songs),
            });
        }
        self.shell.heading = item.name.clone();
        self.online.open(item);
        self.navigate(Page::Remote);
    }
    pub fn request_qualities(&mut self) {
        if let Some((_, song)) = self
            .shell
            .current
            .as_ref()
            .filter(|(id, _)| *id == self.index())
        {
            self.online.refresh_qualities(song.clone());
        }
    }
    pub fn request_comments(&mut self, latest: bool) {
        self.online.comments_latest = latest;
        self.online.comment_total = 0;
        self.shell.scroll_to = 0.;
        if let Some((_, song)) = self
            .shell
            .current
            .as_ref()
            .filter(|(id, _)| *id == self.index())
        {
            self.online.comments(song.clone(), latest);
        } else {
            self.online.comments.clear();
        }
    }
    pub fn sync_favorites(&mut self, push: bool) {
        let songs = self
            .media
            .favorites
            .iter()
            .filter(|i| !self.media.cloud_likes.contains(i))
            .filter_map(|i| self.shell.streams.get(i).cloned())
            .collect();
        self.online.sync(push, songs);
    }
    pub fn update_online(&mut self) -> bool {
        for (i, source, id) in self.media.take_restored_streams() {
            if let Some(t) = self.media.tracks.get(i) {
                self.shell.streams.insert(i, Song::restored(source, id, t));
            }
        }
        if let Some(i) = self.media.take_pending_stream() {
            if let Some(song) = self.shell.streams.get(&i) {
                self.shell.resolve = Some((i, None));
                self.online.play(song.clone(), &self.shell.prefs.quality);
            }
        }
        let mut dirty = self.online.poll();
        if let Some(songs) = self.online.take_likes() {
            let mut known = self
                .media
                .favorites
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>();
            for s in songs {
                let i = self.media.prepare_stream(&key(&s), track(&s));
                if known.insert(i) {
                    self.shell.covers.insert(i, s.cover.clone());
                    self.shell.streams.insert(i, s);
                    self.media.favorites.push(i);
                    self.media.cloud_likes.insert(i);
                }
            }
            dirty = true;
        }
        if let Some(songs) = self.online.snapshot.take() {
            for s in songs.into_iter().rev() {
                let i = self.media.prepare_stream(&key(&s), track(&s));
                self.shell.streams.insert(i, s);
                if !self.media.favorites.contains(&i) {
                    self.media.toggle_favorite(i);
                }
            }
        }
        while let Some((source, revoked)) = self
            .online
            .take_invalidated_source()
            .map(|s| (s, true))
            .or_else(|| self.online.take_suspended_source().map(|s| (s, false)))
        {
            self.shell.saved_search = None;
            self.shell.fetch = None;
            self.shell.cached = None;
            let ids: Vec<_> = self
                .shell
                .streams
                .iter()
                .filter(|(_, s)| s.source == source)
                .map(|(&i, _)| i)
                .collect();
            if self
                .shell
                .current
                .as_ref()
                .is_some_and(|(_, s)| s.source == source)
            {
                self.shell.current = None;
            }
            for id in &ids {
                self.shell.covers.remove(id);
            }
            if self
                .shell
                .resolve
                .as_ref()
                .is_some_and(|(i, _)| ids.contains(i))
            {
                self.cancel_resolution();
            }
            let affected = ids
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>();
            self.media
                .favorites
                .retain(|i| !affected.contains(i) || !self.media.cloud_likes.contains(i));
            self.media.cloud_likes.retain(|i| !affected.contains(i));
            if revoked {
                self.shell.streams.retain(|_, song| song.source != source);
                self.media.invalidate_source(&source);
            } else {
                self.media.suspend_streams(&ids);
                for i in &ids {
                    if let (Some(t), Some(s)) =
                        (self.media.tracks.get(*i), self.shell.streams.get_mut(i))
                    {
                        *s = Song::restored(source.clone(), s.id.clone(), t);
                    }
                }
            }
            self.shell.flow.cancel_play();
            if self.page == Page::Flow {
                self.reset_flow();
            }
            if self.page == Page::Remote {
                self.navigate(Page::Home);
            }
            self.hide_panel();
            dirty = true;
        }
        if dirty {
            self.grow_queue();
        }
        if self.online.qr.is_some() && self.shell.panel != Some(Panel::Qr) {
            self.show_panel(Panel::Qr);
            dirty = true;
        } else if self.online.qr.is_none() && self.shell.panel == Some(Panel::Qr) {
            self.hide_panel();
        }
        if self.online.accepted && self.online.ready {
            if self.shell.panel == Some(Panel::Disclaimer) {
                self.hide_panel();
            }
            if let Some(path) = self.shell.pending_files.front() {
                if self.online.import(path.clone()) {
                    self.shell.pending_files.pop_front();
                    dirty = true;
                }
            }
            if let Some(id) = self.shell.pending_install.take() {
                if let Some(i) = self.online.catalog.iter().position(|p| p.id == id) {
                    self.online.install(i);
                }
            }
        }
        if let Some(error) = self.online.take_quality_error() {
            if self
                .shell
                .resolve
                .as_ref()
                .is_some_and(|(_, q)| q.is_some())
            {
                self.shell.resolve = None;
            }
            self.shell.notice(error);
            dirty = true;
        }
        if let Some(p) = self.online.take_playback() {
            let song = p.song;
            if let Some((i, quality)) = self.shell.resolve.take().filter(|(i, _)| {
                *i == self.index()
                    && self.media.queue.contains(i)
                    && self
                        .shell
                        .streams
                        .get(i)
                        .is_some_and(|s| s.id == song.id && s.source == song.source)
            }) {
                if let Some(requested) = quality {
                    self.media.switch_quality(&p.url, requested);
                } else if self
                    .media
                    .play_stream(&key(&song), track(&song), &p.url, &p.lrc)
                    == Some(i)
                {
                    self.shell.covers.insert(i, song.cover.clone());
                    self.shell.current = Some((i, song));
                    if self.stage.open {
                        self.request_qualities();
                    }
                }
            }
            dirty = true;
        }
        if let Some(quality) = self.media.take_quality() {
            self.online.current_quality_id.clone_from(&quality);
            self.shell.prefs.quality = quality;
            self.save();
            dirty = true;
        }
        if let Some(lrc) = self.online.take_lyrics() {
            if self
                .shell
                .current
                .as_ref()
                .is_some_and(|(id, _)| *id == self.index())
            {
                self.media.apply_lyrics(&lrc);
                dirty = true;
            }
        }
        let busy = self.online.loading_content();
        if busy != self.shell.busy {
            self.shell.busy = busy;
            dirty = true;
        }
        if self.shell.last_status != self.online.status {
            self.shell.last_status.clone_from(&self.online.status);
            if !busy && !self.online.status.is_empty() && self.page != Page::Sources {
                self.shell.notice(self.online.status.clone());
            }
            dirty = true;
        }
        dirty
    }
}
impl Scene {
    pub fn remote_image(&self, m: &mut Model, url: &str, r: Rect, radius: f32) -> Result<()> {
        let mut hash = DefaultHasher::new();
        url.hash(&mut hash);
        let id = hash.finish() as usize | (1usize << (usize::BITS - 1));
        if !url.is_empty() {
            if let Some(path) = m.online.cover(url) {
                self.p.queue_path(id, &path);
            }
        }
        self.p.image(id, r, radius, false, 1.)
    }
}
