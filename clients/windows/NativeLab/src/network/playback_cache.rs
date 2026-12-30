// 在线音轨本地 LRU 缓存命中、损坏自愈回退、离线诊断导出通知协同。
use crate::{model::Model, online::Song};

impl Model {
    /// 仅在换曲或需要重新解析时撤销旧请求，同曲恢复不清空现有音质。
    pub(crate) fn prepare_selection(&mut self, i: usize) {
        if !self.media.reuses_stream(i) {
            self.cancel_resolution();
        }
    }

    /// 旧曲目、旧档位的回执不能拿走当前请求。相同曲目的不同批次由引擎取消票据区分。
    pub(crate) fn matching_resolution(
        &mut self, p: &crate::online::Playback,
    ) -> Option<(usize, Option<String>)> {
        let (i, requested) = self.shell.resolve.as_ref()?;
        let song = self.shell.streams.get(i)?;
        if *i != self.index()
            || !self.media.queue.contains(i)
            || (requested.is_none() && !self.media.waiting_for_stream())
            || song.id != p.song.id
            || song.source != p.song.source
            || requested.is_some() != p.switching
            || requested.as_ref().is_some_and(|q| q != &p.quality)
        {
            return None;
        }
        self.shell.resolve.take()
    }

    /// 待播在线曲目优先尝试零网络等待的本地磁盘 LRU 缓存；未命中时返回 false 由调用方走桥接解析。
    pub(super) fn try_play_cached_online(&mut self, i: usize, song: &Song, preferred: &str) -> bool {
        let Some(cache) = self.shell.audio_cache.as_ref() else {
            return false;
        };
        if !self.shell.prefs.audio_cache_enabled {
            return false;
        }
        let scoped = self.online.cache_source(&song.source)
            .and_then(|scope| cache.lookup(&scope, &song.id, preferred));
        let Some((cache_key, quality, path)) = scoped.or_else(|| cache.lookup(&song.source, &song.id, preferred)) else {
            return false;
        };
        let actual_quality = cache.lookup_actual_quality(&cache_key);
        let identity = super::key(song);
        if self
            .media
            .play_cached_stream(&identity, super::track(song), &path, cache_key, "")
            != Some(i)
        {
            return false;
        }
        self.shell.resolve = None;
        self.online.bind_cached_song(song, quality, actual_quality);
        self.shell.current = Some((i, song.clone()));
        self.shell.pending_cache = None;
        self.online.ensure_lyrics(song);
        if self.stage.open {
            self.request_qualities();
            self.prefetch_stage_comment_count();
        }
        true
    }

    /// 轮询缓存自愈回退、起播就绪后台写入缓存、诊断日志导出提示。
    pub(super) fn poll_cache_and_ops(&mut self) -> bool {
        let current = self.media.current;
        let stamp = (self.media.is_playback_started() && self.media.position >= 0.75)
            .then_some((current, self.media.list_revision, self.media.mode));
        if self.online.warm_queue != stamp {
            self.online.warm_queue = stamp;
            let next = stamp.and_then(|_| self.media.prefetch_target()).and_then(|i| {
                let song = self.shell.streams.get(&i)?;
                let quality = self.shell.prefs.platform_qualities.get(&song.source);
                Some(((current, i), song, quality.map_or("", String::as_str)))
            });
            self.online.prefetch(next);
        }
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
        if let Some(notice) = self.online.take_diag_notice() {
            self.shell.notice(notice);
            dirty = true;
        }
        if self.shell.pending_cache.is_some() && self.media.is_playback_started() {
            if let Some((idx, source, id, quality, actual_quality, is_preview, url)) =
                self.shell.pending_cache.take()
            {
                if idx == self.index() {
                    if let (Some(cache), Some(scope)) = (&self.shell.audio_cache, self.online.download_source(&source, &url)) {
                        cache.schedule_download(
                            &scope,
                            &id,
                            &quality,
                            &actual_quality,
                            is_preview,
                            &url,
                        );
                    }
                }
            }
        }
        dirty
    }

    /// 切档预解码交接成功后更新音质展示，并将非试听、非 LX 的新流同步写入磁盘缓存。
    pub(super) fn commit_switched_quality(
        &mut self,
        quality: String,
        actual_quality: String,
        is_preview: bool,
        url: String,
        lx: bool,
    ) {
        self.online.current_quality_label = self.online.pending_quality_label.take()
            .filter(|(id, _)| id == &quality)
            .map(|(_, label)| label)
            .unwrap_or_default();
        self.online.current_quality_id = quality.clone();
        self.online.current_actual_quality_id = actual_quality.clone();
        self.online.current_preview = is_preview;
        let label = crate::stage::quality_badge_text(self, true);
        self.shell.bump_ui_rev();
        if let Some(label) = label {
            self.shell.notice(format!("已切换至{label}"));
        }
        if !lx && !is_preview {
            let active = self.index();
            let song = self
                .shell
                .current
                .as_ref()
                .filter(|(id, _)| *id == active)
                .map(|(_, s)| s)
                .or_else(|| self.shell.streams.get(&active));
            if let (Some(cache), Some(song)) = (&self.shell.audio_cache, song) {
                let Some(scope) = self.online.download_source(&song.source, &url) else { return; };
                cache.schedule_download(
                    &scope,
                    &song.id,
                    &quality,
                    &actual_quality,
                    false,
                    &url,
                );
            }
        }
    }
}
