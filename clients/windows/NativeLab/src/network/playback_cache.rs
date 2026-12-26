// 在线音轨本地 LRU 缓存命中、损坏自愈回退、云端收藏回写反馈与离线诊断导出通知协同。
use crate::{model::Model, online::Song};

impl Model {
    /// 待播在线曲目优先尝试零网络等待的本地磁盘 LRU 缓存；未命中时返回 false 由调用方走桥接解析。
    pub(super) fn try_play_cached_online(&mut self, i: usize, song: &Song, preferred: &str) -> bool {
        let Some(cache) = self.shell.audio_cache.as_ref() else {
            return false;
        };
        if !self.shell.prefs.audio_cache_enabled {
            return false;
        }
        let Some((cache_key, quality, path)) = cache.lookup(&song.source, &song.id, preferred) else {
            return false;
        };
        let identity = super::key(song);
        if self
            .media
            .play_cached_stream(&identity, super::track(song), &path, cache_key, "")
            != Some(i)
        {
            return false;
        }
        self.online.current_quality_id = quality;
        self.shell.current = Some((i, song.clone()));
        self.shell.pending_cache = None;
        self.online.ensure_lyrics(song);
        if self.stage.open {
            self.request_qualities();
            self.prefetch_stage_comment_count();
        }
        true
    }

    /// 轮询缓存自愈回退、起播就绪后台写入缓存、云端收藏回写反馈及诊断日志导出提示。
    pub(super) fn poll_cache_and_ops(&mut self) -> bool {
        let mut dirty = false;
        if let Some((idx, cache_key)) = self.media.take_cached_fallback() {
            if let Some(cache) = &self.shell.audio_cache {
                cache.evict(&cache_key);
            }
            crate::diag_log::log_warn(
                "audio-cache",
                "cached track missing or corrupt; evicted and falling back to online stream",
            );
            if idx == self.index() && self.media.waiting_for_stream() && self.media.queue.contains(&idx) {
                if let Some(song) = self.shell.streams.get(&idx).cloned() {
                    self.shell.resolve = Some((idx, None));
                    let preferred = self
                        .shell
                        .prefs
                        .platform_qualities
                        .get(&song.source)
                        .map_or("", String::as_str);
                    self.online.play(song, preferred);
                    dirty = true;
                }
            }
        }
        if let Some(fb) = self.online.take_like_feedback() {
            // 仅当远端插件显式拒绝（而非不支持）且本地状态仍与本次乐观切换一致时自动回滚并轻提示。
            if self.media.favorites.contains(&fb.track_id) == fb.attempted_liked {
                self.media.toggle_favorite(fb.track_id);
            }
            self.shell
                .notice(format!("云端收藏同步失败：{}", fb.message));
            dirty = true;
        }
        if let Some(notice) = self.online.take_diag_notice() {
            self.shell.notice(notice);
            dirty = true;
        }
        if self.shell.pending_cache.is_some() && self.media.is_playback_started() {
            if let Some((idx, source, id, quality, is_preview, url)) =
                self.shell.pending_cache.take()
            {
                if idx == self.index() {
                    if let Some(cache) = &self.shell.audio_cache {
                        cache.record_quality(&source, &id, &quality);
                        cache.schedule_download(&source, &id, &quality, is_preview, &url);
                    }
                }
            }
        }
        dirty
    }
}
