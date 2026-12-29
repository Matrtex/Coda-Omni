// 恢复在线曲目参数、同步收藏清单，并在来源失效或暂停时清理曲目缓存。
use super::*;

impl Model {
    pub(super) fn sync_current_data(&mut self, i: usize) {
        if let Some((_, current)) = self.shell.current.as_mut().filter(|(id, _)| *id == i) {
            current.sync_data(self.media.stream_data(i));
        }
    }
    pub(super) fn restore_streams(&mut self) {
        for (i, source, id) in self.media.take_restored_streams() {
            if let Some(t) = self.media.tracks.get(i) {
                let cover = self.media.stream_cover(i).to_owned();
                if !cover.is_empty() { self.shell.set_cover(i, cover.clone()); }
                let song = self.shell.streams.entry(i)
                    .or_insert_with(|| Song::restored_with_cover(source, id, t, cover));
                song.sync_data(self.media.stream_data(i));
                self.sync_current_data(i);
            }
        }
    }

    pub(crate) fn favorites_total(&self) -> usize {
        self.online
            .likes_count_for(self.media.favorites.len(), self.media.local_favorites_count())
    }

    pub(super) fn sync_likes_total(&mut self) -> bool {
        if let Some(live) = self.online.live_cloud_likes_total() {
            if self.media.cloud_likes_total != Some(live) {
                self.media.set_cloud_likes_total(Some(live));
                return true;
            }
        } else if self.online.cloud_likes_settled_empty() {
            if self.media.cloud_likes_total.is_some() {
                self.media.set_cloud_likes_total(None);
                return true;
            }
        } else if let Some(persisted) = self.media.cloud_likes_total {
            self.online.seed_persisted_likes_total(Some(persisted));
        }
        false
    }

    pub(super) fn ingest_likes_pages(&mut self) -> bool {
        let mut dirty = false;
        let was_extending = self.online.likes.extend_queue;
        let server_sorted = self.online.likes.server_sorted
            && self.online.likes.sort == self.shell.prefs.favorites_sort;
        for _ in 0..4 {
            let Some(songs) = self.online.take_likes() else {
                break;
            };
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
                    if self.online.likes.extend_queue && server_sorted {
                        self.media.enqueue(i);
                    }
                }
                self.media
                    .record_favorite_meta(i, liked_at, liked_rank, added);
            }
            dirty = true;
        }
        self.online.complete_favorites_queue();
        // 旧版未排序 Bridge 续载完成后，按当前排序一次性对齐播放队列（保留当前曲目与插播队列）。
        if was_extending && !self.online.likes.extend_queue && !server_sorted {
            let sorted = self.media.sorted_favorites(
                self.shell.prefs.favorites_sort,
                &self.shell.streams,
                &self.online.plugins,
            );
            self.media.sync_favorites_queue(&sorted);
            self.shell.favorites_cache = None;
            dirty = true;
        }
        dirty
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

    pub(super) fn apply_source_change(&mut self, source: String, revoked: bool) {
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
            self.cancel_like_write(*id);
            self.shell.remove_cover(id);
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
                    let keep_cover = std::mem::take(&mut s.cover);
                    *s = Song::restored_with_cover(source.clone(), s.id.clone(), t, keep_cover);
                    s.sync_data(self.media.stream_data(*i));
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
    }
}
