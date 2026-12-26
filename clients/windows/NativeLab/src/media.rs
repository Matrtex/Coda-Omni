// 汇合本机曲库、播放队列和授权音频流，在主线程按帧消费后台导入及歌词结果。

pub mod audio_cache;
mod favorites;
#[cfg(test)]
mod favorites_tests;
mod legacy;
mod legacy_likes;
mod legacy_snapshot;
mod library;
mod lyrics;
mod output;
mod profile;
mod profile_worker;
mod quality;
mod queue;
mod shuffle;
mod stream;

#[cfg(test)]
mod tests;

use coda_native::audio::{ENDED, FAILED, READY};
use library::{Event, Request, Scan};
use lyrics::{LyricsTask, Source, Word};
use output::Output;
use profile::{Profile, Session};
pub use audio_cache::AudioCache;
pub use favorites::{parse_liked_at, FavoriteMeta, FavoriteSort};
pub use lyrics::VerbatimSpan;
pub(crate) use favorites::FavoritesCacheKey;
pub use queue::{ListeningRecord, PlayMode, Playlist};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};
use stream::Stream;

const SCANNING: &str = "正在读取本地曲库…";

pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: f64,
}

#[derive(Default)]
pub struct Media {
    pub tracks: Vec<Track>,
    pub current: usize,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
    pub lyrics: Vec<(f64, String)>,
    pub lyric_end: Vec<f64>,
    pub translations: Vec<String>,
    pub romanizations: Vec<String>,
    pub secondary: Vec<bool>,
    pub revision: u64,
    pub status: String,
    pub importing: bool,
    pub queue: Vec<usize>,
    play_next_queue: VecDeque<usize>,
    pub favorites: Vec<usize>,
    pub cloud_likes: HashSet<usize>,
    pub cloud_likes_total: Option<usize>,
    pub(crate) favorite_meta: HashMap<usize, FavoriteMeta>,
    pub favorites_revision: u64,
    pub list_revision: u64,
    pub history: Vec<usize>,
    pub records: Vec<ListeningRecord>,
    observed: Option<Instant>,
    listened: Duration,
    migrating: bool,
    pub playlists: Vec<Playlist>,
    playlist_match_cache: std::cell::RefCell<queue::PlaylistMatchCache>,
    pub mode: PlayMode,
    mode_from_prefs: bool,
    player: Option<Output>,
    quality_switch: Option<quality::QualitySwitch>,
    switched_quality: Option<String>,
    terminal_failure: Option<(usize, String)>,
    playback_ready: bool,
    pub(super) started: bool,
    pub(super) position_synced_at: Option<Instant>,
    pub(super) cached_playback: Option<(usize, String)>,
    pub(super) cached_fallback: Option<(usize, String)>,
    gain: Option<f32>,
    before_mute: Option<f32>,
    pub(super) sleep: Option<Instant>,
    pub(super) remaining: u32,
    manual_queue: bool,
    shuffle_seed: u64,
    shuffle: shuffle::ShuffleHistory,
    profile: Option<Profile>,
    pending: Option<Box<Session>>,
    restoring: bool,
    interacted: bool,
    block_save: bool,
    unsaved: bool,
    keys: HashMap<usize, String>,
    index: HashMap<String, usize>,
    streams: HashMap<usize, Stream>,
    stream_keys: HashMap<String, usize>,
    pending_stream: Option<usize>,
    revoked_sources: HashSet<String>,
    restored_streams: Vec<(usize, String, String)>,
    legacy_likes: legacy_likes::LegacyLikes,
    scan: Option<Scan>,
    queued: Vec<PathBuf>,
    reimported: bool,
    lyrics_worker: Option<LyricsTask>,
    lyrics_task: Option<u64>,
    lyrics_generation: u64,
    lyrics_settled_gen: u64,
    pub lyrics_revision: u64,
    words: Vec<Vec<Word>>,
}

impl Media {
    pub fn has_unsaved(&self) -> bool { self.unsaved }
    pub fn local_favorites_count(&self) -> usize {
        self.favorites.iter().filter(|i| !self.streams.contains_key(i)).count()
    }
    pub fn set_cloud_likes_total(&mut self, total: Option<usize>) {
        if self.cloud_likes_total != total {
            self.cloud_likes_total = total;
            self.changed();
        }
    }
    pub fn take_terminal_failure(&mut self) -> Option<(usize, String)> { self.terminal_failure.take() }
    pub fn take_playback_ready(&mut self) -> bool { std::mem::take(&mut self.playback_ready) }
    pub fn lyrics_settled(&self) -> bool { self.lyrics_task.is_none() && self.lyrics_settled_gen == self.lyrics_generation }
    pub fn import(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() { return; }
        if self.importing { self.queued.extend(paths); return; }
        if self.scan.is_none() { self.scan = Scan::start(self.profile.as_ref().map(|p| p.dir.clone())); }
        self.importing = self.scan.as_ref().is_some_and(|s| s.requests.try_send(Request::Import(paths)).is_ok());
        if !self.importing { self.scan = None; }
        if self.importing && self.player.is_some() { return; }
        self.status = if self.importing { SCANNING } else { "无法启动曲库扫描" }.into();
    }

    pub fn poll(&mut self) -> bool {
        let mut dirty = self.poll_import();
        dirty |= self.poll_lyrics();
        dirty |= self.poll_sleep();
        dirty |= self.poll_output();
        dirty |= self.poll_quality();
        dirty | self.save_if_due(false)
    }

    fn poll_output(&mut self) -> bool {
        let Some(player) = self.player.as_mut() else {
            return false;
        };
        let native = matches!(player, Output::Native(..));
        let snapshot = player.snapshot();
        let mut dirty = false;
        if snapshot.duration_ms > 0 {
            let duration = snapshot.duration_ms as f64 / 1000.0;
            dirty |= self.duration != duration;
            self.duration = duration;
        }
        if snapshot.state == READY {
            let position = snapshot.position_ms as f64 / 1000.0;
            if self.position != position {
                self.position = position;
                self.position_synced_at = Some(Instant::now());
                dirty = true;
            } else if self.position_synced_at.is_none() {
                self.position_synced_at = Some(Instant::now());
            }
            if !self.started && self.playing {
                self.started = true;
                self.playback_ready = true;
                self.remember();
                dirty = true;
            }
        }
        if !matches!(snapshot.state, ENDED | FAILED) {
            return dirty;
        }

        self.cancel_quality();
        let previous = self.player.take();
        if snapshot.state == FAILED && native {
            // Rust 解码器要求 206，返回 200 的本机授权票据交给系统媒体引擎。
            if let Some(mut next) =
                previous.and_then(|p| p.fallback(&self.tracks[self.current].path))
            {
                crate::diag_log::log_warn("audio", "native decoder failed; falling back to SystemPlayer");
                next.set_volume(self.volume());
                next.set_paused(!self.playing);
                next.seek((self.position * 1000.).round() as u64);
                self.player = Some(next);
                self.status = "正在使用系统解码".into();
                return true;
            }
        }
        if snapshot.state == FAILED && self.trigger_cached_fallback_if_active() {
            return true;
        }
        self.finish_record(snapshot.state == ENDED);
        let advance = snapshot.state == ENDED && self.playing;
        self.playing = false;
        self.position = 0.;
        self.duration = self.tracks[self.current].duration;
        if advance {
            if let Some(i) = self.destination(1, true) {
                self.choose(i);
                self.toggle();
                return true;
            }
        }
        let msg = if snapshot.state == ENDED {
            "已播放完毕"
        } else if self.streams.contains_key(&self.current) {
            "音频流不可用，请重新选择曲目"
        } else {
            "无法播放，请检查文件格式和输出设备"
        };
        self.status = msg.into();
        if snapshot.state == FAILED {
            crate::diag_log::log_error("audio", &format!("terminal playback failure: {msg}"));
            self.terminal_failure = Some((self.current, msg.into()));
        }
        self.changed();
        true
    }

    fn poll_import(&mut self) -> bool {
        if !self.importing {
            return false;
        }
        let Some(scan) = self.scan.as_ref() else {
            return false;
        };
        // 每次只合并一批，长目录扫描不会挤占当前帧。
        match scan.result.try_recv() {
            Ok(Event::Rows(batch)) => self.merge(batch),
            Ok(Event::UpgradeFailed(reason)) => {
                // 首次升级失败时保留重试机会，关窗不得以空会话覆盖旧资料。
                self.block_save = true;
                self.restoring = false;
                self.importing = false;
                self.scan = None;
                self.profile = None;
                self.legacy_likes.clear();
                self.status = format!("{reason}，本次仅使用内存，下次启动重试");
                let queued = std::mem::take(&mut self.queued);
                self.import(queued);
            }
            Ok(Event::MigrationRejected(reason)) => {
                self.migrating = false;
                self.restoring = false;
                self.importing = false;
                self.status = reason.into();
                let queued = std::mem::take(&mut self.queued);
                self.import(queued);
            }
            Ok(Event::Recheck(paths)) => {
                // 音频指纹未变也可能换了同名歌词，显式重导时按路径重读。
                if paths
                    .iter()
                    .any(|p| self.index.get(p) == Some(&self.current))
                {
                    self.request_lyrics();
                }
            }
            Ok(Event::Session(saved, recoverable)) => self.begin_session(saved, recoverable),
            Ok(Event::Cached) => self.finish_session(),
            Err(TryRecvError::Empty) => return false,
            done @ (Ok(Event::Failed | Event::Done) | Err(TryRecvError::Disconnected)) => {
                let failed = !matches!(done, Ok(Event::Done));
                if done.is_err() {
                    self.scan = None;
                }
                if self.restoring {
                    self.restoring = false;
                    self.block_save = true;
                    self.legacy_likes.clear();
                }
                self.importing = false;
                let queued = std::mem::take(&mut self.queued);
                if !queued.is_empty() {
                    self.import(queued);
                    return true;
                }
                if std::mem::take(&mut self.reimported) {
                    self.revision = self.revision.wrapping_add(1);
                }
                let migrated = std::mem::take(&mut self.migrating);
                if failed {
                    self.status = "曲库扫描中断，请检查目录和可用空间".into();
                } else if migrated {
                    self.status = format!(
                        "旧版本地资料已迁入，共 {} 首，{} 个歌单",
                        self.keys.len(),
                        self.playlists.len()
                    );
                } else if self.status == SCANNING {
                    self.status = if self.keys.is_empty() {
                        "拖入音乐文件或文件夹开始聆听".into()
                    } else {
                        format!("本地曲库 · {} 首", self.keys.len())
                    };
                }
            }
        }
        true
    }

    fn merge(&mut self, batch: Vec<(String, Track)>) {
        let mut refresh = false;
        let was_empty = self.tracks.is_empty();
        // 恢复明确清空的队列时，首批曲目只入库，避免短暂显示第一首及其歌词。
        let keep_empty = self
            .pending
            .as_ref()
            .is_some_and(|s| s.manual_queue && s.queue.is_empty());
        for (id, track) in batch {
            let key = track
                .path
                .to_string_lossy()
                .replace('/', "\\")
                .to_uppercase();
            if let Some(&i) = self.index.get(&key) {
                self.tracks[i] = track;
                self.reimported = true;
                refresh |= self.current == i;
            } else {
                let i = self.tracks.len();
                self.index.insert(key, i);
                self.keys.insert(i, id);
                self.tracks.push(track);
                if !self.manual_queue && !keep_empty {
                    self.queue.push(i);
                    self.list_revision = self.list_revision.wrapping_add(1);
                }
            }
        }
        if was_empty && !self.queue.is_empty() {
            self.choose(self.queue[0]);
        } else if refresh && !self.queue.is_empty() {
            // 活动流仍使用原音频时钟，重新导入不能重开设备或跳回开头。
            if self.player.is_none() {
                self.duration = self.tracks[self.current].duration;
                if self.duration > 0.0 {
                    self.position = self.position.min(self.duration);
                }
            }
            self.request_lyrics();
        }
    }

    fn poll_lyrics(&mut self) -> bool {
        let (Some(task), Some(generation)) = (&self.lyrics_worker, self.lyrics_task) else {
            return false;
        };
        match task.result.try_recv() {
            Ok(lines) => {
                self.lyrics_task = None;
                if generation == self.lyrics_generation {
                    self.lyrics_settled_gen = generation;
                    self.lyrics_revision = self.lyrics_revision.wrapping_add(1);
                    self.lyrics = lines.rows;
                    self.lyric_end = lines.ends;
                    self.words = lines.words;
                    self.translations = lines.translations;
                    self.romanizations = lines.romanizations;
                    self.secondary = lines.secondary;
                    return true;
                }
                self.start_lyrics();
            }
            Err(TryRecvError::Disconnected) => {
                self.lyrics_worker = None;
                self.lyrics_task = None;
                self.lyrics_settled_gen = self.lyrics_generation;
            }
            Err(TryRecvError::Empty) => {}
        }
        false
    }

    fn request_lyrics(&mut self) {
        self.lyrics_generation = self.lyrics_generation.wrapping_add(1);
        if self.lyrics_task.is_none() {
            self.start_lyrics();
        }
    }

    fn start_lyrics(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        let Some(track) = self.tracks.get(self.current) else {
            return;
        };
        let source = if let Some(stream) = self.streams.get(&self.current) {
            Source::Online(stream.lyrics.clone())
        } else {
            Source::File(track.path.clone())
        };
        if self.lyrics_worker.is_none() {
            self.lyrics_worker = LyricsTask::start();
        }
        if self
            .lyrics_worker
            .as_ref()
            .is_some_and(|w| w.requests.try_send(source).is_ok())
        {
            self.lyrics_task = Some(self.lyrics_generation);
        } else {
            self.lyrics_worker = None;
            self.lyrics_settled_gen = self.lyrics_generation;
            self.clear_lyrics();
        }
    }

    fn available(&self, i: usize) -> bool {
        self.tracks
            .get(i)
            .is_some_and(|t| !t.path.as_os_str().is_empty() || self.streams.contains_key(&i))
    }

    pub fn select(&mut self, i: usize) {
        if !self.available(i) {
            return;
        }
        if !self.queue.contains(&i) {
            self.queue.push(i);
            self.manual_queue = true;
            self.list_revision = self.list_revision.wrapping_add(1);
        }
        self.play_next_queue.retain(|&v| v != i);
        self.interacted = true;
        self.choose(i);
        self.changed();
    }

    fn choose(&mut self, i: usize) {
        let Some(track) = self.tracks.get(i) else {
            return;
        };
        let duration = track.duration;
        let resume = self.playing;
        self.reset_track();
        self.current = i;
        self.shuffle.record_visit(i);
        self.duration = duration;
        self.request_lyrics();
        if resume {
            self.toggle();
        } else if !self.importing {
            self.status.clear();
        }
    }

    fn clear_lyrics(&mut self) {
        self.lyrics_revision = self.lyrics_revision.wrapping_add(1);
        self.lyrics.clear();
        self.lyric_end.clear();
        self.words.clear();
        self.translations.clear();
        self.romanizations.clear();
        self.secondary.clear();
    }

    fn reset_track(&mut self) {
        self.cancel_quality();
        self.finish_record(false);
        self.pending_stream = None;
        self.player = None;
        self.playing = false;
        self.started = false;
        self.position_synced_at = None;
        self.cached_playback = None;
        self.position = 0.;
        self.duration = 0.;
        self.lyrics_generation = self.lyrics_generation.wrapping_add(1);
        self.clear_lyrics();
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

    pub fn toggle(&mut self) {
        if !self.available(self.current) {
            return;
        }
        let Some(track) = self.tracks.get(self.current) else {
            return;
        };
        if !self.queue.contains(&self.current) {
            // 清空队列后空格和媒体键保持空状态，只有主动选择才重新入队。
            return;
        }
        self.interacted = true;
        if let Some(player) = self.player.as_mut() {
            self.playing = !self.playing;
            player.set_paused(!self.playing);
            self.position_synced_at = self.playing.then(Instant::now);
            if self.playing && self.started {
                self.observed = Some(Instant::now());
            } else {
                self.pause_record();
            }
        } else {
            let opened = if let Some(stream) = self.streams.get_mut(&self.current) {
                if stream.url.is_empty() {
                    self.pending_stream = Some(self.current);
                    self.status = "正在获取播放地址…".into();
                    return;
                }
                // 每次真正打开解码器只交付一次临时票据，队列重播时重新解析。
                Output::open(&std::mem::take(&mut stream.url))
            } else {
                track.path.to_str().and_then(Output::open)
            };
            let Some(mut player) = opened else {
                if self.trigger_cached_fallback_if_active() {
                    return;
                }
                self.status = "音频未能启动，请稍后重试".into();
                return;
            };
            if self.duration > 0.0 && self.position >= self.duration {
                self.position = 0.0;
            }
            if self.position > 0.0 {
                player.seek((self.position * 1000.0).round() as u64);
            }
            player.set_volume(self.volume());
            self.player = Some(player);
            self.playing = true;
            self.started = false;
            self.observed = None;
        }
        self.status = if self.playing {
            "正在播放"
        } else {
            "已暂停"
        }
        .into();
        self.changed();
    }

    pub fn seek(&mut self, seconds: f64) {
        if self.queue.is_empty() || !seconds.is_finite() {
            return;
        }
        self.interacted = true;
        if let Some(switch) = self.quality_switch.as_mut() {
            switch.target = None;
        }
        self.position = seconds.max(0.0);
        if self.duration > 0.0 {
            self.position = self.position.min(self.duration);
        }
        if let Some(player) = self.player.as_mut() {
            player.seek((self.position * 1000.0).round() as u64);
            self.position_synced_at = Some(Instant::now());
        }
        self.changed();
    }
}
