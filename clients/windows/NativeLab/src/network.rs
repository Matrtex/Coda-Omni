// 从插件运行时接收增量结果，保持播放、封面和异步歌词与当前曲目绑定。
mod card;
mod playback_cache;
mod sync;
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
            self.media.set_stream_cover(i, &song.cover);
            self.shell.streams.insert(i, song.clone());
            if self.shell.covers.get(&i).is_none_or(|cur| cur != &song.cover) {
                self.shell.covers.insert(i, song.cover.clone());
                self.shell.ui_rev = self.shell.ui_rev.wrapping_add(1);
            }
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
        self.shell.pending_cache = None;
        if let Some(cache) = &self.shell.audio_cache { cache.cancel_download(); }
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
            Refresh if self.page == Page::Sources => self.online.check_updates_manual(),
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
                    self.media.set_stream_cover(id, &song.cover);
                    self.shell.streams.insert(id, song.clone());
                    if self.shell.covers.get(&id).is_none_or(|cur| cur != &song.cover) {
                        self.shell.covers.insert(id, song.cover.clone());
                        self.shell.ui_rev = self.shell.ui_rev.wrapping_add(1);
                    }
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
                if requested.is_empty() {
                    self.hide_panel();
                    return;
                }
                let active_id = self.index();
                let current_song = self
                    .shell
                    .current
                    .as_ref()
                    .filter(|(id, _)| *id == active_id && self.media.queue.contains(id))
                    .map(|(id, song)| (*id, song.clone()))
                    .or_else(|| {
                        self.media
                            .queue
                            .contains(&active_id)
                            .then(|| self.shell.streams.get(&active_id).cloned())
                            .flatten()
                            .map(|song| (active_id, song))
                    });
                if let Some((id, song)) = current_song {
                    if self.online.current_quality_id.eq_ignore_ascii_case(&requested) {
                        self.shell.notice("已是当前音质");
                    } else {
                        self.media.cancel_quality();
                        self.shell.resolve = Some((id, Some(requested.clone())));
                        self.online.resolve_song(song, &requested, true);
                    }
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
        let song = if recommend { self.online.recommend.get(i) } else { self.online.songs.get(i) }?.clone();
        let id = self.media.prepare_stream(&key(&song), track(&song));
        self.media.set_stream_cover(id, &song.cover);
        self.shell.set_cover(id, song.cover.clone());
        self.shell.streams.insert(id, song);
        Some(id)
    }
    pub fn remote_liked(&self, i: usize, recommend: bool) -> bool {
        let song = if recommend { self.online.recommend.get(i) } else { self.online.songs.get(i) };
        song.is_some_and(|s| self.media.stream_index(&key(s)).is_some_and(|id| self.media.favorites.contains(&id)))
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
    /// 仅在播放舞台展开时异步预取当前曲目评论总数，非舞台态零请求。
    pub fn prefetch_stage_comment_count(&mut self) {
        if !self.stage.open {
            return;
        }
        let active = self.index();
        let song = self
            .shell
            .current
            .as_ref()
            .filter(|(id, _)| *id == active)
            .map(|(_, s)| s.clone())
            .or_else(|| {
                self.media
                    .queue
                    .contains(&active)
                    .then(|| self.shell.streams.get(&active).cloned())
                    .flatten()
            });
        if let Some(song) = song {
            self.online.prefetch_comment_count(song);
        }
    }
    pub fn request_comments(&mut self, latest: bool) {
        self.online.comments_latest = latest;
        self.shell.scroll_to = 0.;
        if let Some((_, song)) = self.shell.current.as_ref().filter(|(id, _)| *id == self.index()) {
            self.online.comments(song.clone(), latest);
        } else {
            self.online.comment_total = 0;
            self.online.comments.clear();
        }
    }
    pub(super) fn prepare_catalog_song(&mut self, mut song: Song) -> usize {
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
            self.media.set_stream_cover(id, &song.cover);
            self.shell.set_cover(id, song.cover.clone());
        }
        self.shell.streams.insert(id, song);
        id
    }
    pub fn update_online(&mut self) -> bool {
        for (i, source, id) in self.media.take_restored_streams() {
            if let Some(t) = self.media.tracks.get(i) {
                let cover = self.media.stream_cover(i).to_owned();
                if !cover.is_empty() { self.shell.set_cover(i, cover.clone()); }
                self.shell.streams.entry(i).or_insert_with(|| Song::restored_with_cover(source, id, t, cover));
            }
        }
        if let Some(i) = self.media.take_pending_stream() {
            if let Some(song) = self.shell.streams.get(&i).cloned() {
                let preferred = self.shell.prefs.platform_qualities.get(&song.source).map_or("", String::as_str).to_owned();
                if !self.try_play_cached_online(i, &song, &preferred) {
                    self.shell.resolve = Some((i, None));
                    self.online.play(song, &preferred);
                    if self.stage.open { self.prefetch_stage_comment_count(); }
                }
            }
        }
        self.online
            .refill_card_queue(&self.media.queue, self.media.current);
        let mut dirty = self.online.poll() | self.poll_cache_and_ops();
        dirty |= self.ingest_likes_pages() | self.sync_likes_total();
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
            self.apply_source_change(source, revoked);
            dirty = true;
        }
        dirty |= self.consume_card_page();
        if let (Some(meta), Some(detail)) = (&self.online.detail_meta, &mut self.shell.detail) {
            if detail.source == meta.source && detail.id == meta.id {
                let mut updated = false;
                if !meta.cover.is_empty() && detail.cover != meta.cover {
                    detail.cover.clone_from(&meta.cover);
                    updated = true;
                }
                if detail.bio.is_empty() && !meta.bio.is_empty() {
                    detail.bio.clone_from(&meta.bio);
                    updated = true;
                }
                if updated {
                    self.shell.bump_ui_rev();
                    dirty = true;
                }
            }
        }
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
            if self.shell.resolve.as_ref().is_some_and(|(_, q)| q.is_some()) {
                self.shell.resolve = None;
            }
            self.shell.notice(error);
            dirty = true;
        }
        if let Some((err_key, error)) = self.online.take_playback_error() {
            if self.shell.resolve.as_ref().is_some_and(|(_, q)| q.is_none())
                || self.shell.streams.get(&self.index()).is_some_and(|s| key(s) == err_key)
            {
                self.shell.resolve = None;
                self.schedule_auto_skip(error);
            }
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
                    if !song.cover.is_empty() {
                        self.media.set_stream_cover(i, &song.cover);
                        self.shell.set_cover(i, song.cover.clone());
                        if let Some(existing) = self.shell.streams.get_mut(&i) {
                            if existing.cover.is_empty() { existing.cover.clone_from(&song.cover); }
                        }
                    }
                    self.shell.pending_cache = Some((i, song.source.clone(), song.id.clone(), p.quality, p.is_preview, p.url));
                    self.shell.current = Some((i, song));
                    if self.stage.open {
                        self.request_qualities();
                        self.prefetch_stage_comment_count();
                    }
                    if self.shell.panel == Some(Panel::Comments) && !self.shell.leaving {
                        self.request_comments(self.online.comments_latest);
                    }
                }
            }
            dirty = true;
        }
        if let Some(quality) = self.media.take_quality() {
            self.online.current_quality_id = quality;
            let label = crate::stage::quality_badge_text(self, true);
            self.shell.bump_ui_rev();
            if let Some(label) = label {
                self.shell.notice(format!("已切换至{label}"));
            }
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
        if (self.stage.open || self.shell.prefs.desktop) && self.online.ready {
            if self.stage.open { self.prefetch_stage_comment_count(); }
            self.ensure_stage_lyrics();
        }
        let busy = self.online.loading_foreground(
            self.page,
            self.mosaic.library_only,
            self.shell.query.trim().is_empty(),
        );
        if busy != self.shell.busy {
            self.shell.busy = busy;
            dirty = true;
        }
        if let Some(msg) = self.online.take_update_notice() {
            self.shell.last_status.clone_from(&self.online.status);
            self.shell.notice(msg);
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
        let size = crate::online::CoverSize::for_extent((r.right - r.left).max(r.bottom - r.top));
        let id = self.p.queue_remote_sized(&mut m.online, url, size);
        self.p.image(id, r, radius, false, 1.)
    }

    pub fn remote_image_priority(&self, m: &mut Model, url: &str, r: Rect, radius: f32) -> Result<()> {
        let size = crate::online::CoverSize::for_extent((r.right - r.left).max(r.bottom - r.top));
        let id = self.p.queue_remote_sized_priority(&mut m.online, url, size);
        self.p.image(id, r, radius, false, 1.)
    }
}
