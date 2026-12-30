// 只接受本机 Bridge 临时音频票据，合并同一来源的重复解析并隔离延迟歌词。

use super::{lyrics::MAX_LRC, Media, Track};
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::Arc;

pub(super) struct Stream {
    pub url: String,
    pub lyrics: Arc<str>,
    pub cover: String,
    pub kind: String,
    pub data: Option<Map<String, Value>>,
    pub(super) suspended: bool,
}

pub(super) fn stream_key_for(source: &str, id: &str, kind: &str) -> String {
    if kind.eq_ignore_ascii_case("cloud") {
        format!("c:{}:{source}:{id}", source.len())
    } else {
        format!("{}:{source}:{id}", source.len())
    }
}

pub(super) fn parse_stream_key(key: &str) -> Option<(&str, &str, bool)> {
    let (is_cloud, raw) = match key.strip_prefix("c:") {
        Some(rest) => (true, rest),
        None => (false, key),
    };
    let (n, rest) = raw.split_once(':')?;
    let len = n.parse::<usize>().ok()?;
    let (source, tail) = rest.split_at_checked(len)?;
    let id = tail.strip_prefix(':')?;
    Some((source, id, is_cloud))
}

pub(super) fn valid_ticket(url: &str) -> bool {
    if coda_native::segments::base(url).is_some() { return true; }
    let Some((port, ticket)) = url
        .strip_prefix("http://127.0.0.1:")
        .and_then(|s| s.split_once("/api/proxy/audio?ticket="))
    else {
        return false;
    };
    port.bytes().all(|c| c.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| p > 0)
        && ticket.len() == 32
        && ticket
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

impl Media {
    /// 已经打开的在线播放器在暂停、恢复和同曲重选时保持同一实例。
    pub(crate) fn reuses_stream(&self, i: usize) -> bool {
        self.current == i && self.player.is_some() && self.streams.contains_key(&i)
            && self.queue.contains(&i)
    }

    pub fn stream_index(&self, key: &str) -> Option<usize> {
        self.stream_keys.get(key).copied()
    }
    pub fn prepare_stream(&mut self, key: &str, mut track: Track) -> usize {
        track.path.clear();
        if !track.duration.is_finite() || track.duration < 0. {
            track.duration = 0.;
        }
        if let Some(&i) = self.stream_keys.get(key) {
            let old = &self.tracks[i];
            if old.title != track.title || old.artist != track.artist || old.album != track.album {
                self.revision = self.revision.wrapping_add(1);
            }
            self.tracks[i] = track;
            return i;
        }
        let i = self.tracks.len();
        self.tracks.push(track);
        self.stream_keys.insert(key.into(), i);
        self.streams.insert(
            i,
            Stream {
                url: String::new(),
                lyrics: Arc::from(""),
                cover: String::new(),
                kind: String::new(),
                data: None,
                suspended: false,
            },
        );
        i
    }

    pub fn set_stream_meta(&mut self, i: usize, kind: &str, data: Option<Map<String, Value>>) {
        let mut dirty = false;
        if let Some(stream) = self.streams.get_mut(&i) {
            let norm_kind = match kind.trim().to_ascii_lowercase().as_str() {
                "cloud" => "cloud",
                "local" => "local",
                "song" => "song",
                _ => "",
            };
            if stream.kind != norm_kind {
                stream.kind = norm_kind.to_owned();
                dirty = true;
            }
            if data.is_some() && stream.data != data {
                stream.data = data;
                dirty = true;
            }
        }
        if dirty {
            self.changed();
        }
    }

    pub fn set_stream_data(&mut self, i: usize, data: &Map<String, Value>) {
        if let Some(stream) = self.streams.get_mut(&i) {
            if stream.data.as_ref() != Some(data) {
                stream.data = Some(data.clone());
                self.changed();
            }
        }
    }

    pub fn stream_kind(&self, i: usize) -> &str {
        self.streams.get(&i).map_or("", |s| s.kind.as_str())
    }

    pub fn stream_data(&self, i: usize) -> Option<&Map<String, Value>> {
        self.streams.get(&i).and_then(|s| s.data.as_ref())
    }

    pub fn set_stream_cover(&mut self, i: usize, cover: &str) {
        let trimmed = cover.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Some(stream) = self.streams.get_mut(&i) {
            if stream.cover != trimmed {
                stream.cover = trimmed.to_owned();
                self.changed();
            }
        }
    }

    pub fn stream_cover(&self, i: usize) -> &str {
        self.streams.get(&i).map_or("", |s| s.cover.as_str())
    }

    pub fn take_restored_streams(&mut self) -> Vec<(usize, String, String)> {
        std::mem::take(&mut self.restored_streams)
    }

    pub fn has_pending_stream(&self) -> bool {
        self.pending_stream == Some(self.current)
    }

    pub fn take_pending_stream(&mut self) -> Option<usize> {
        self.pending_stream.take()
    }

    pub fn play_stream(
        &mut self,
        key: &str,
        track: Track,
        url: &str,
        lyrics: &str,
    ) -> Option<usize> {
        let i = self.bind_stream(key, track, url, lyrics)?;
        self.cached_playback = None;
        self.start_playback();
        Some(i)
    }

    /// 重播命中本地磁盘 LRU 缓存时直接从本地缓存文件起播，失败自动自愈并回退在线流。
    pub fn play_cached_stream(
        &mut self,
        key: &str,
        track: Track,
        cache_path: &std::path::Path,
        cache_key: String,
        lyrics: &str,
    ) -> Option<usize> {
        let path_str = cache_path.to_str()?;
        if key.is_empty() || key.len() > 4096 || !cache_path.is_absolute() {
            return None;
        }
        let i = self.prepare_stream(key, track);
        let old = self.streams.remove(&i);
        let (old_lyrics, old_cover, old_kind, old_data) = old.map_or_else(
            || (Arc::from(""), String::new(), String::new(), None),
            |s| (s.lyrics, s.cover, s.kind, s.data),
        );
        let lyrics = if !lyrics.is_empty() && lyrics.len() <= MAX_LRC {
            Arc::from(lyrics)
        } else {
            old_lyrics
        };
        self.streams.insert(
            i,
            Stream {
                url: path_str.into(),
                lyrics,
                cover: old_cover,
                kind: old_kind,
                data: old_data,
                suspended: false,
            },
        );
        self.trim_lyrics(i);
        let resume = (self.current == i && self.queue.contains(&i)).then_some(self.position);
        self.select(i);
        if let Some(seconds) = resume {
            self.seek(seconds);
        }
        self.cached_playback = Some((i, cache_key));
        self.start_playback();
        Some(i)
    }

    pub(crate) fn prefetch_target(&self) -> Option<usize> {
        use super::PlayMode;
        if self.mode == PlayMode::RepeatOne {
            return None;
        }
        if let Some(&i) = self.play_next_queue.iter().find(|&&i| i != self.current && self.available(i)) {
            return Some(i);
        }
        if self.mode == PlayMode::Shuffle || self.queue.len() < 2 { return None; }
        let pos = self.queue.iter().position(|&i| i == self.current)?;
        self.queue.get(pos + 1).copied().or_else(|| (self.mode == PlayMode::RepeatAll).then(|| self.queue[0]))
    }

    pub fn is_playback_started(&self) -> bool {
        self.playing && self.started && self.player.is_some()
    }

    pub fn take_cached_fallback(&mut self) -> Option<(usize, String)> {
        self.cached_fallback.take()
    }

    pub(super) fn trigger_cached_fallback_if_active(&mut self) -> bool {
        let Some((idx, cache_key)) = self.cached_playback.take() else {
            return false;
        };
        if idx != self.current {
            return false;
        }
        if let Some(stream) = self.streams.get_mut(&idx) {
            stream.url.clear();
        }
        self.started = false;
        self.player = None;
        self.duration = 0.0;
        self.cached_fallback = Some((idx, cache_key));
        if self.playing {
            self.status = "缓存已失效，正在回退在线播放…".into();
        }
        self.changed();
        true
    }

    /// 结合上次音频快照时刻平滑插值并补偿固定输出缓冲延迟，仅在真实音频引擎运行期生效。
    pub fn smooth_position(&self) -> f64 {
        if !self.playing || !self.started {
            return self.position;
        }
        let latency = match self.player.as_ref() {
            Some(super::output::Output::Native(..)) => 0.045,
            Some(super::output::Output::Windows(..)) => 0.025,
            #[cfg(test)]
            Some(super::output::Output::TimedOut) => return self.position,
            None => return self.position,
        };
        let elapsed = self
            .position_synced_at
            .map_or(0.0, |t| t.elapsed().as_secs_f64())
            .min(0.08);
        let raw = (self.position + elapsed - latency).max(0.0);
        if self.duration > 0.0 {
            raw.min(self.duration)
        } else {
            raw
        }
    }

    pub fn set_sleep(&mut self, minutes: u32) {
        self.remaining = minutes.min(24 * 60);
        self.sleep = (self.remaining > 0)
            .then(|| std::time::Instant::now() + std::time::Duration::from_secs(self.remaining as u64 * 60));
    }

    pub fn sleep_left(&self) -> u32 {
        self.remaining
    }

    pub(super) fn poll_sleep(&mut self) -> bool {
        let Some(deadline) = self.sleep else {
            return false;
        };
        let left = deadline
            .saturating_duration_since(std::time::Instant::now())
            .as_millis()
            .div_ceil(60_000) as u32;
        if left == self.remaining {
            return false;
        }
        self.remaining = left;
        if left == 0 {
            self.sleep = None;
            self.cancel_quality();
            self.pending_stream = None;
            if self.playing {
                self.toggle();
            }
            self.status = "睡眠定时结束，已自动暂停播放".into();
        }
        true
    }

    pub(super) fn bind_stream(
        &mut self,
        key: &str,
        track: Track,
        url: &str,
        lyrics: &str,
    ) -> Option<usize> {
        if key.is_empty() || key.len() > 4096 || !valid_ticket(url) {
            return None;
        }
        let i = self.prepare_stream(key, track);
        let old = self.streams.remove(&i);
        let (old_lyrics, old_cover, old_kind, old_data) = old.map_or_else(
            || (Arc::from(""), String::new(), String::new(), None),
            |s| (s.lyrics, s.cover, s.kind, s.data),
        );
        let lyrics = if !lyrics.is_empty() && lyrics.len() <= MAX_LRC {
            Arc::from(lyrics)
        } else {
            old_lyrics
        };
        self.streams.insert(
            i,
            Stream {
                url: url.into(),
                lyrics,
                cover: old_cover,
                kind: old_kind,
                data: old_data,
                suspended: false,
            },
        );
        self.trim_lyrics(i);
        // 同曲换票时沿用刚恢复或等待期间拖动后的进度，首次打开解码器前完成定位。
        let resume = (self.current == i && self.queue.contains(&i)).then_some(self.position);
        self.select(i);
        if let Some(seconds) = resume {
            self.seek(seconds);
        }
        Some(i)
    }

    pub fn suspend_streams(&mut self, ids: &[usize]) {
        let mut current = false;
        for &i in ids {
            let Some(stream) = self.streams.get_mut(&i) else {
                continue;
            };
            stream.url = String::new();
            stream.lyrics = Arc::from("");
            // 暂停来源时仅保留允许跨会话使用的参数，丢弃运行期凭据。
            stream.data = stream.data.take().and_then(|data| {
                super::playlist_sanitize::sanitize_data_map(Some(&Value::Object(data)))
            });
            stream.suspended = true;
            if self.pending_stream == Some(i) {
                self.pending_stream = None;
            }
            current |= self.current == i;
        }
        if current && !self.queue.is_empty() {
            // 取消旧解码器与歌词任务，保留原曲、进度及监听记录以供用户重试。
            let saved = (self.position, self.duration);
            self.playing = false;
            self.started = false;
            self.choose(self.current);
            (self.position, self.duration) = saved;
            self.status = "音乐来源暂不可用，请稍后重试".into();
            self.changed();
        }
    }

    pub fn invalidate_source(&mut self, source: &str) {
        if source.is_empty() {
            return;
        }
        // 缓存可能还在按批恢复。即使当前没有映射，也要拦下旧会话里迟到的引用。
        if self.restoring {
            self.revoked_sources.insert(source.into());
        }
        let prefix = format!("{}:{source}:", source.len());
        let cloud_prefix = format!("c:{}:{source}:", source.len());
        let ids: Vec<_> = self
            .stream_keys
            .iter()
            .filter_map(|(key, &i)| {
                (key.starts_with(&prefix) || key.starts_with(&cloud_prefix)).then_some(i)
            })
            .collect();
        self.invalidate_streams(&ids);
    }

    pub(super) fn invalidate_streams(&mut self, ids: &[usize]) {
        let retired = ids
            .iter()
            .copied()
            .filter(|i| self.streams.contains_key(i))
            .collect::<HashSet<_>>();
        if retired.is_empty() {
            return;
        }
        self.stream_keys.retain(|_, i| !retired.contains(i));
        self.restored_streams
            .retain(|(i, _, _)| !retired.contains(i));
        for &i in &retired {
            self.streams.remove(&i);
            // 不移动其他索引，避免并发封面任务或 UI 引用误指向下一条曲目。
            self.tracks[i] = Track {
                path: Default::default(),
                title: String::new(),
                artist: String::new(),
                album: String::new(),
                duration: 0.,
            };
        }
        let keep = |i: &usize| !retired.contains(i);
        self.queue.retain(keep);
        self.play_next_queue.retain(keep);
        self.shuffle.retain(keep);
        self.cloud_likes.retain(keep);
        self.favorites.retain(keep);
        self.favorite_meta.retain(|i, _| keep(i));
        self.favorites_revision = self.favorites_revision.wrapping_add(1);
        self.history.retain(keep);
        self.records.retain(|s| keep(&s.track));
        for list in &mut self.playlists {
            list.tracks.retain(keep);
        }
        self.list_revision = self.list_revision.wrapping_add(1);
        if self
            .pending_stream
            .as_ref()
            .is_some_and(|i| retired.contains(i))
        {
            self.pending_stream = None;
        }
        if retired.contains(&self.current) {
            self.observed = None;
            self.listened = Default::default();
            self.player = None;
            self.playing = false;
            if let Some(&next) = self.queue.first() {
                self.choose(next);
            } else {
                self.reset_track();
            }
            self.status = "音乐来源已切换".into();
        }
        self.revision = self.revision.wrapping_add(1);
        self.changed();
    }

    pub fn apply_lyrics(&mut self, lyrics: &str) {
        if self.queue.is_empty() || lyrics.is_empty() || lyrics.len() > MAX_LRC {
            return;
        }
        if let Some(stream) = self.streams.get_mut(&self.current) {
            if stream.suspended {
                return;
            }
            stream.lyrics = Arc::from(lyrics);
            self.trim_lyrics(self.current);
            self.request_lyrics();
        }
    }

    fn trim_lyrics(&mut self, keep: usize) {
        let mut budget = 8 * MAX_LRC - self.streams[&keep].lyrics.len();
        for (&i, stream) in &mut self.streams {
            if i == keep {
                continue;
            }
            if stream.lyrics.len() > budget {
                stream.lyrics = Arc::from("");
            }
            budget -= stream.lyrics.len();
        }
    }
}
