// 原生播放器状态与本地曲库入口，选择曲目和导入文件都不会触发首次播放。

mod library;

#[cfg(test)]
mod tests;

use coda_native::audio::{Player, ENDED, FAILED};
use library::{LyricsTask, Scan};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::TryRecvError;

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
    pub revision: u64,
    pub status: String,
    pub importing: bool,
    player: Option<Player>,
    gain: Option<f32>,
    index: HashMap<String, usize>,
    scan: Option<Scan>,
    queued: Vec<PathBuf>,
    reimported: bool,
    lyrics_worker: Option<LyricsTask>,
    lyrics_task: Option<u64>,
    lyrics_generation: u64,
}

impl Media {
    pub fn import(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        if self.importing {
            self.queued.extend(paths);
            return;
        }
        if self.scan.is_none() {
            self.scan = Scan::start();
        }
        self.importing = self
            .scan
            .as_ref()
            .is_some_and(|scan| scan.requests.try_send(paths).is_ok());
        if !self.importing {
            self.scan = None;
        }
        if self.importing && self.player.is_some() {
            return;
        }
        self.status = if self.importing {
            SCANNING
        } else {
            "无法启动曲库扫描"
        }
        .into();
    }

    pub fn poll(&mut self) -> bool {
        let mut dirty = self.poll_import();
        if let (Some(task), Some(generation)) = (&self.lyrics_worker, self.lyrics_task) {
            match task.result.try_recv() {
                Ok((lines, ends)) => {
                    self.lyrics_task = None;
                    if generation == self.lyrics_generation {
                        self.lyrics = lines;
                        self.lyric_end = ends;
                        dirty = true;
                    } else {
                        // 同一路径的歌词也可能被替换，过期任务只触发最后一次请求。
                        self.start_lyrics();
                    }
                }
                Err(TryRecvError::Disconnected) => {
                    self.lyrics_worker = None;
                    self.lyrics_task = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let Some(player) = &self.player else {
            return dirty;
        };
        let snapshot = player.snapshot();
        if snapshot.duration_ms > 0 {
            let duration = snapshot.duration_ms as f64 / 1000.0;
            dirty |= self.duration != duration;
            self.duration = duration;
        }
        let position = snapshot.position_ms as f64 / 1000.0;
        dirty |= self.position != position;
        self.position = position;
        if matches!(snapshot.state, ENDED | FAILED) {
            self.player = None;
            self.playing = false;
            self.position = 0.0;
            self.duration = self.tracks[self.current].duration;
            self.status = if snapshot.state == FAILED {
                "无法播放，请检查文件格式和输出设备"
            } else {
                "已播放完毕"
            }
            .into();
            return true;
        }
        dirty
    }

    fn poll_import(&mut self) -> bool {
        if !self.importing {
            return false;
        }
        let Some(scan) = &self.scan else {
            return false;
        };
        // 每次只合并一批，长目录扫描不会挤占当前帧。
        match scan.result.try_recv() {
            Ok(Some(batch)) => {
                let mut refresh = false;
                let was_empty = self.tracks.is_empty();
                for track in batch {
                    let key = track.path.to_string_lossy().to_uppercase();
                    if let Some(&i) = self.index.get(&key) {
                        self.tracks[i] = track;
                        self.reimported = true;
                        refresh |= self.current == i;
                    } else {
                        self.index.insert(key, self.tracks.len());
                        self.tracks.push(track);
                    }
                }
                if was_empty && !self.tracks.is_empty() {
                    self.select(0);
                } else if refresh {
                    // 活动流仍使用原音频时钟，重新导入不能重开设备或跳回开头。
                    if self.player.is_none() {
                        self.duration = self.tracks[self.current].duration;
                        if self.duration > 0.0 {
                            self.position = self.position.min(self.duration);
                        }
                    }
                    self.request_lyrics();
                }
                true
            }
            Err(TryRecvError::Empty) => false,
            done @ (Ok(None) | Err(TryRecvError::Disconnected)) => {
                if done.is_err() {
                    self.scan = None;
                }
                self.importing = false;
                let queued = std::mem::take(&mut self.queued);
                if !queued.is_empty() {
                    self.import(queued);
                    return true;
                }
                // 每轮导入至多刷新一次封面缓存，追加新歌不影响旧资源。
                if std::mem::take(&mut self.reimported) {
                    self.revision = self.revision.wrapping_add(1);
                }
                if done.is_err() {
                    self.status = "曲库扫描中断".into();
                } else if self.status == SCANNING {
                    self.status = if self.tracks.is_empty() {
                        "未找到可读取的本地音频".into()
                    } else {
                        format!("本地曲库 · {} 首", self.tracks.len())
                    };
                }
                true
            }
        }
    }

    fn request_lyrics(&mut self) {
        self.lyrics_generation = self.lyrics_generation.wrapping_add(1);
        if self.lyrics_task.is_none() {
            self.start_lyrics();
        }
    }

    fn start_lyrics(&mut self) {
        if self.lyrics_worker.is_none() {
            self.lyrics_worker = LyricsTask::start();
        }
        let path = self.tracks[self.current].path.with_extension("lrc");
        if self
            .lyrics_worker
            .as_ref()
            .is_some_and(|worker| worker.requests.try_send(path).is_ok())
        {
            self.lyrics_task = Some(self.lyrics_generation);
        } else {
            self.lyrics_worker = None;
            self.lyrics.clear();
            self.lyric_end.clear();
        }
    }

    pub fn select(&mut self, i: usize) {
        let Some(track) = self.tracks.get(i) else {
            return;
        };
        let resume = self.playing;
        self.player = None;
        self.playing = false;
        self.current = i;
        self.position = 0.0;
        self.duration = track.duration;
        self.lyrics.clear();
        self.lyric_end.clear();
        self.request_lyrics();
        if resume {
            self.toggle();
        } else if !self.importing {
            self.status.clear();
        }
    }

    pub fn step(&mut self, delta: i32) {
        if !self.tracks.is_empty() {
            let i = (self.current as i64 + delta as i64).rem_euclid(self.tracks.len() as i64);
            self.select(i as usize);
        }
    }

    pub fn volume(&self) -> f32 {
        self.gain.unwrap_or(0.65)
    }
    pub fn set_volume(&mut self, level: f32) {
        if !level.is_finite() {
            return;
        }
        self.gain = Some(level.clamp(0., 1.));
        if let Some(player) = &self.player {
            player.set_volume(self.volume());
        }
    }
    pub fn toggle(&mut self) {
        let Some(track) = self.tracks.get(self.current) else {
            return;
        };
        if let Some(player) = &self.player {
            self.playing = !self.playing;
            player.set_paused(!self.playing);
        } else {
            let Some(player) = track.path.to_str().and_then(|path| Player::open(path, 0.0)) else {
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
        }
        self.status = if self.playing {
            "正在播放"
        } else {
            "已暂停"
        }
        .into();
    }

    pub fn seek(&mut self, seconds: f64) {
        if self.tracks.is_empty() || !seconds.is_finite() {
            return;
        }
        self.position = seconds.max(0.0);
        if self.duration > 0.0 {
            self.position = self.position.min(self.duration);
        }
        if let Some(player) = &self.player {
            player.seek((self.position * 1000.0).round() as u64);
        }
    }
}
