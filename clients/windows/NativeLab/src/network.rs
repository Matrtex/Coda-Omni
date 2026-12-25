// 从插件运行时接收增量结果，保持播放、封面和异步歌词与当前曲目绑定。
mod card;
use crate::paint::Rect;
use crate::view::Scene;
use crate::{
    media::Track,
    model::{Model, Page},
    shell::{Cmd, Panel},
};
use std::path::PathBuf;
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
    pub fn clear_aggregate_saved_search(&mut self) {
        if self
            .shell
            .saved_search
            .as_ref()
            .is_some_and(|s| s.source.is_empty() || s.source.eq_ignore_ascii_case("aggregate"))
        {
            self.shell.saved_search = None;
        }
    }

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
                self.shell.search_section = 0;
                let before = self.online.selected.clone();
                self.online.select(id);
                if before != self.online.selected
                    && matches!(self.page, Page::Remote | Page::Browse(_))
                {
                    self.navigate(Page::Home);
                    self.clear_detail_history();
                }
                self.shell.carousels = Default::default();
                self.hide_panel();
                if self.page == Page::Search
                    && !self.mosaic.library_only
                    && !self.shell.query.is_empty()
                {
                    self.online.search(&self.shell.query);
                }
            }
            More => {
                self.online.more();
            }
            Refresh if self.page == Page::Discover && self.online.ready => {
                self.online.explore(true);
                self.shell.search_section = 0;
                self.target = 0.;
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
                if self.shell.panel == Some(Panel::PlatformActions) {
                    self.hide_panel();
                }
                self.online.toggle(i);
            }
            Auth(i) => {
                if self.online.plugins.get(i).is_some_and(|p| p.logged_in) {
                    self.online.logout(i);
                } else {
                    self.online.login(i, self.light);
                    if self.online.sign_in.is_some() {
                        self.show_panel(Panel::Qr);
                    }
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
                    if !recommend && self.page == Page::Remote {
                        self.online.remember_card(self.shell.detail.clone());
                    }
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
        if self.page == Page::Search {
            self.shell.saved_search = Some(SearchState {
                query: self.shell.query.clone(),
                source: self.online.selected.clone(),
                scroll: self.scroll,
                results: std::mem::take(&mut self.online.results),
                songs: std::mem::take(&mut self.online.songs),
            });
        }
        self.navigate(Page::Remote);
        self.shell.heading = item.name.clone();
        self.shell.detail = Some(item.clone());
        self.online.open(item);
    }
    pub fn prepare_remote(&mut self, i: usize, recommend: bool) -> Option<usize> {
        let song = if recommend {
            self.online.recommend.get(i)
        } else {
            self.online.songs.get(i)
        }?
        .clone();
        let id = self.media.prepare_stream(&key(&song), track(&song));
        self.shell.covers.insert(id, song.cover.clone());
        self.shell.streams.insert(id, song);
        Some(id)
    }
    pub fn remote_liked(&self, i: usize, recommend: bool) -> bool {
        let song = if recommend {
            self.online.recommend.get(i)
        } else {
            self.online.songs.get(i)
        };
        song.is_some_and(|s| {
            self.media
                .stream_index(&key(s))
                .is_some_and(|id| self.media.favorites.contains(&id))
        })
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
    fn prepare_catalog_song(&mut self, mut song: Song) -> usize {
        let identity = key(&song);
        if let Some(previous) = self
            .media
            .stream_index(&identity)
            .and_then(|id| self.shell.streams.get(&id))
        {
            song.fill_missing(previous);
        }
        let id = self.media.prepare_stream(&identity, track(&song));
        if !song.cover.is_empty() {
            self.shell.covers.insert(id, song.cover.clone());
        }
        self.shell.streams.insert(id, song);
        id
    }
    pub fn sync_favorites(&mut self, push: bool) {
        let songs = self
            .media
            .favorites
            .iter()
            .filter(|i| !self.media.cloud_likes.contains(i))
            .filter_map(|i| {
                let mut s = self.shell.streams.get(i).cloned()?;
                s.liked_at = self.media.favorite_meta.get(i).and_then(|m| m.liked_at);
                Some(s)
            })
            .collect();
        self.online.sync(push, songs);
    }
    pub fn update_online(&mut self) -> bool {
        for (i, source, id) in self.media.take_restored_streams() {
            if let Some(t) = self.media.tracks.get(i) {
                self.shell
                    .streams
                    .entry(i)
                    .or_insert_with(|| Song::restored(source, id, t));
            }
        }
        if let Some(i) = self.media.take_pending_stream() {
            if let Some(song) = self.shell.streams.get(&i) {
                self.shell.resolve = Some((i, None));
                let preferred = self
                    .shell
                    .prefs
                    .platform_qualities
                    .get(&song.source)
                    .map_or("", String::as_str);
                self.online.play(song.clone(), preferred);
            }
        }
        self.online
            .refill_card_queue(&self.media.queue, self.media.current);
        let mut dirty = self.online.poll();
        if let Some(songs) = self.online.take_likes() {
            let mut known = self
                .media
                .favorites
                .iter()
                .copied()
                .collect::<std::collections::HashSet<_>>();
            for s in songs {
                let (liked_at, liked_rank) = (s.liked_at, s.liked_rank);
                // 先补齐重启后缺失的信息，保留用户手动收藏的本地归属。
                let i = self.prepare_catalog_song(s);
                let added = known.insert(i);
                if added {
                    self.media.favorites.push(i);
                    self.media.cloud_likes.insert(i);
                    if self.online.likes.extend_queue {
                        self.media.enqueue(i);
                    }
                }
                self.media.record_favorite_meta(i, liked_at, liked_rank, added);
            }
            dirty = true;
        }
        self.online.complete_favorites_queue();
        if let Some(songs) = self.online.snapshot.take() {
            for s in songs.into_iter().rev() {
                let liked_at = s.liked_at;
                let i = self.prepare_catalog_song(s);
                if !self.media.favorites.contains(&i) {
                    self.media.toggle_favorite(i);
                }
                if let Some(ts) = liked_at {
                    self.media.record_favorite_meta(i, Some(ts), None, false);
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
            self.clear_detail_history();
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
            self.media.prune_favorite_meta();
            self.shell.favorites_cache = None;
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
            if matches!(self.page, Page::Remote | Page::Browse(_)) {
                self.navigate(Page::Home);
                self.clear_detail_history();
            }
            self.hide_panel();
            dirty = true;
        }
        dirty |= self.consume_card_page();
        if dirty {
            self.grow_queue();
        }
        if self.shell.panel == Some(Panel::Qr)
            && !self.shell.leaving
            && !self.online.sign_in.as_ref().is_some_and(|s| {
                self.online.ready && self.online.plugins.iter().any(|p| s.matches(p))
            })
        {
            self.hide_panel();
            dirty = true;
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
                    if self.shell.panel == Some(Panel::Comments) && !self.shell.leaving {
                        self.request_comments(self.online.comments_latest);
                    }
                }
            }
            dirty = true;
        }
        if let Some(quality) = self.media.take_quality() {
            self.online.current_quality_id.clone_from(&quality);
            // 舞台切换只影响当前曲目，平台偏好由插件中心维护。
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
        let id = self.p.queue_remote(&mut m.online, url);
        self.p.image(id, r, radius, false, 1.)
    }
}
