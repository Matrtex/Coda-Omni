// 串联曲目播放意图、异步票据与输出控制，只有用户的切换操作才反转意图。

use super::{Media, Output};
use std::time::Instant;

impl Media {
    pub fn waiting_for_stream(&self) -> bool {
        self.playing && self.player.is_none()
    }

    pub fn toggle(&mut self) {
        if !self.playing {
            self.start_playback();
            return;
        }
        self.interacted = true;
        self.pending_stream = None;
        self.playing = false;
        if let Some(player) = &mut self.player {
            player.set_paused(true);
        }
        self.position_synced_at = None;
        self.pause_record();
        self.status = "已暂停".into();
        self.changed();
    }

    pub fn stream_failed(&mut self, reason: &str) {
        if self.waiting_for_stream() {
            self.shuffle_failed();
            self.pending_stream = None;
            self.playing = false;
            self.status = reason.into();
            self.changed();
        }
    }

    pub(super) fn start_playback(&mut self) {
        if !self.available(self.current) || !self.queue.contains(&self.current) {
            return;
        }
        self.interacted = true;
        if let Some(player) = &mut self.player {
            if self.playing {
                return;
            }
            player.set_paused(false);
            self.position_synced_at = Some(Instant::now());
            if self.started {
                self.observed = Some(Instant::now());
            }
        } else {
            // 票据被网络层取走后保留播放意图，暂停仍能取消本次请求。
            self.playing = true;
            let opened = if let Some(stream) = self.streams.get_mut(&self.current) {
                if stream.url.is_empty() {
                    self.pending_stream = Some(self.current);
                    self.status = "正在获取播放地址…".into();
                    self.changed();
                    return;
                }
                Output::open(&std::mem::take(&mut stream.url))
            } else {
                self.tracks[self.current]
                    .path
                    .to_str()
                    .and_then(Output::open)
            };
            let Some(mut player) = opened else {
                if !self.trigger_cached_fallback_if_active() {
                    self.stream_failed("音频未能启动，请稍后重试");
                }
                return;
            };
            let segmented = player.segmented();
            if !segmented && self.duration > 0.0 && self.position >= self.duration {
                self.position = 0.0;
            }
            if self.position > 0.0 {
                player.seek((self.position * 1000.0).round() as u64);
            }
            if segmented {
                // 分段流真实时长由首张回环清单决定，预起播阶段清零旧时长防止残留或误截断。
                self.duration = 0.0;
            } else if self.streams.contains_key(&self.current) {
                self.duration = self.tracks[self.current].duration;
            }
            player.set_volume(self.volume());
            self.player = Some(player);
            self.started = false;
            self.observed = None;
        }
        self.playing = true;
        self.status = "正在播放".into();
        self.changed();
    }

    pub fn volume(&self) -> f32 {
        self.gain.unwrap_or(0.85)
    }

    pub fn set_volume(&mut self, level: f32) {
        if !level.is_finite() {
            return;
        }
        let volume = level.clamp(0., 1.);
        self.gain = Some(volume);
        if volume > 0.01 {
            self.before_mute = Some(volume);
        }
        if let Some(player) = &self.player {
            player.set_volume(volume);
        }
        self.changed();
    }

    pub fn toggle_mute(&mut self) {
        self.set_volume(if self.volume() > 0.01 {
            0.
        } else {
            self.before_mute.unwrap_or(0.85)
        });
    }
}
