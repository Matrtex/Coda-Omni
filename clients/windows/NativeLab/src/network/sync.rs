// 同步收藏清单并在来源失效或暂停时清理曲目缓存。
use super::*;

impl Model {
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
