// 只向仍在等待同一曲目的播放器交付票据，迟到的成功和失败都不能抢走新请求。

use super::{key, track, Model, Panel};
use crate::online::Playback;

#[cfg(test)]
#[path = "playback_tests.rs"]
mod tests;

impl Model {
    pub(crate) fn dispatch_pending_stream(&mut self) {
        if self.online.starting_sources() {
            return;
        }
        let Some(i) = self.media.take_pending_stream() else {
            return;
        };
        #[cfg(debug_assertions)]
        coda_native::segments::timing::begin();
        let Some(song) = self.shell.streams.get(&i).cloned() else {
            self.media.stream_failed("音乐来源暂不可用，请稍后重试");
            return;
        };
        let preferred = self.preferred_quality().to_owned();
        if !self.try_play_cached_online(i, &song, &preferred) {
            self.shell.resolve = Some((i, None));
            self.online.play(song, &preferred);
            if self.stage.open {
                self.prefetch_stage_comment_count();
            }
        }
    }

    fn matches_resolution(&self, identity: &str) -> bool {
        let Some((i, quality)) = &self.shell.resolve else {
            return false;
        };
        *i == self.index()
            && self.media.queue.contains(i)
            && (quality.is_some() || self.media.waiting_for_stream())
            && self
                .shell
                .streams
                .get(i)
                .is_some_and(|s| key(s) == identity)
    }

    pub(super) fn fail_resolution(&mut self, identity: &str, error: String) {
        if matches!(self.shell.resolve, Some((_, None))) && self.matches_resolution(identity) {
            self.shell.resolve = None;
            self.media.stream_failed(&error);
            self.schedule_auto_skip(error);
        }
    }

    pub(crate) fn accept_resolution(&mut self, mut p: Playback) {
        let Some((i, quality)) = self.matching_resolution(&p) else {
            coda_native::segments::release(&p.url);
            return;
        };
        if let Some(requested) = quality {
            self.online.pending_quality_label = Some((requested.clone(), p.quality_label));
            self.online.status.clear();
            self.media
                .switch_quality_with_actual(&p.url, requested, p.actual_quality, p.is_preview, p.lx);
            return;
        }
        let identity = key(&p.song);
        if self
            .media
            .play_stream(&identity, track(&p.song), &p.url, &p.lrc)
            != Some(i)
            || !self.media.reuses_stream(i)
        {
            let msg = "播放地址无效，请稍后重试".to_owned();
            self.media.stream_failed(&msg);
            self.schedule_auto_skip(msg);
            return;
        }
        self.online.activate_playback(&mut p);
        let mut song = p.song;
        // 等待解析期间可能完成了会话恢复或歌单导入。
        song.sync_data(self.media.stream_data(i));
        if !song.cover.is_empty() {
            self.media.set_stream_cover(i, &song.cover);
            self.shell.set_cover(i, song.cover.clone());
            if let Some(existing) = self.shell.streams.get_mut(&i) {
                if existing.cover.is_empty() {
                    existing.cover.clone_from(&song.cover);
                }
            }
        }
        // LX 票据随脚本撤销，不得写入普通插件的持久音频缓存。
        self.shell.pending_cache = (!p.lx).then_some((
            i,
            song.source.clone(),
            song.id.clone(),
            p.quality,
            p.actual_quality,
            p.is_preview,
            p.url,
        ));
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
