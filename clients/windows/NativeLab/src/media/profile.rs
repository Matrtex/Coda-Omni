// 用户数据目录独占写入，按 SQLite 稳定标识保存可恢复状态，网络票据仅在进程内使用。

use super::library::{regular, Request, Scan};
use super::playlist_sanitize::{sanitize_data_map, sanitize_portable_cover_url, write_atomic_file_synced};
pub(super) use super::profile_worker::Profile;
use super::queue::playlist_name;
use super::stream::{parse_stream_key, stream_key_for};
use super::{ListeningRecord, Media, PlayMode, Playlist, Track, SCANNING};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const MAX_SESSION: u64 = 32 * 1024 * 1024;

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Session {
    pub(super) current: Option<String>,
    pub(super) position: f64,
    pub(super) volume: Option<f32>,
    pub(super) before_mute: Option<f32>,
    pub(super) mode: PlayMode,
    pub(super) queue: Vec<String>,
    pub(super) manual_queue: bool,
    pub(super) favorites: Vec<String>,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub(super) favorite_times: HashMap<String, u64>,
    pub(super) history: Vec<String>,
    pub(super) records: Vec<(String, u64, u64, bool)>,
    pub(super) playlists: Vec<(String, Vec<String>)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) playlist_meta: Vec<PlaylistMeta>,
    pub(super) streams: Vec<StoredStream>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) restored_like_sources: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) cloud_likes_total: Option<usize>,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct PlaylistMeta {
    pub(super) id: String,
    pub(super) description: String,
    pub(super) cover_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) cover_image: Option<super::playlist_cover::PlaylistCoverImage>,
    pub(super) created_at: u64,
    pub(super) updated_at: u64,
}

#[derive(Serialize, Deserialize)]
pub(super) struct StoredStream {
    pub(super) tag: String,
    pub(super) source: String,
    pub(super) id: String,
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) album: String,
    pub(super) duration: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) cover: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(super) kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) data: Option<serde_json::Map<String, serde_json::Value>>,
}

impl StoredStream {
    pub(super) fn identity(source: &str, id: &str) -> bool {
        let safe = |s: &str| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
        };
        safe(source)
            && source.len() <= 128
            && !id.is_empty()
            && id.len() <= 512
            && id
                .chars()
                .all(|c| c.is_alphanumeric() || "_.:-+@".contains(c))
    }

    pub(super) fn text(s: &str) -> String {
        if s.contains("://") || s.contains("ticket=") || s.contains("Bearer ") {
            String::new()
        } else {
            s.chars().filter(|c| !c.is_control()).take(512).collect()
        }
    }

    pub(super) fn cover_url(s: &str) -> String {
        let trimmed = s.trim();
        if trimmed.is_empty()
            || trimmed.len() > 2048
            || trimmed.contains(['\\', '\r', '\n', '\0'])
            || trimmed.chars().any(char::is_control)
            || trimmed.contains("ticket=")
            || trimmed.contains("Bearer ")
        {
            return String::new();
        }
        if trimmed.starts_with("https://")
            || trimmed.starts_with("http://")
            || trimmed.starts_with("//")
            || trimmed.starts_with("/api/proxy/image?url=")
        {
            trimmed.to_owned()
        } else {
            String::new()
        }
    }
    fn collect(m: &Media) -> Vec<(usize, Self)> {
        let referenced: HashSet<usize> = m
            .queue
            .iter()
            .chain(m.favorites.iter().filter(|i| !m.cloud_likes.contains(i)))
            .chain(&m.history)
            .chain(m.playlists.iter().flat_map(|p| &p.tracks))
            .copied()
            .filter(|i| m.streams.contains_key(i))
            .collect();
        let mut entries: Vec<_> = m
            .stream_keys
            .iter()
            .filter_map(|(key, &i)| {
                if !referenced.contains(&i) {
                    return None;
                }
                let (source, id, is_cloud) = parse_stream_key(key)?;
                if !Self::identity(source, id) {
                    return None;
                }
                let track = m.tracks.get(i)?;
                let stored_kind = if is_cloud {
                    "cloud".to_owned()
                } else {
                    let k = m.stream_kind(i);
                    if k.is_empty() {
                        String::new()
                    } else {
                        k.to_owned()
                    }
                };
                let data = m.stream_data(i).and_then(|d| {
                    sanitize_data_map(Some(&serde_json::Value::Object(d.clone())))
                });
                Some((
                    i,
                    Self {
                        tag: format!("remote-{i}"),
                        source: source.into(),
                        id: id.into(),
                        title: Self::text(&track.title),
                        artist: Self::text(&track.artist),
                        album: Self::text(&track.album),
                        duration: track.duration,
                        cover: Self::cover_url(m.stream_cover(i)),
                        kind: stored_kind,
                        data,
                    },
                ))
            })
            .collect();
        entries.sort_unstable_by_key(|(i, _)| *i);
        entries
    }
}

impl Session {
    pub fn read(dir: &Path) -> Option<Box<Self>> {
        let file = dir.join("session.json");
        if !file.try_exists().ok()? {
            return Some(Box::default());
        }
        if regular(&file)?.len() > MAX_SESSION {
            return None;
        }
        serde_json::from_reader(BufReader::new(File::open(file).ok()?)).ok()
    }

    fn forget_sources(&mut self, revoked: &HashSet<String>) -> bool {
        if revoked.is_empty() {
            return false;
        }
        let mut removed = HashSet::new();
        self.streams.retain(|s| {
            if revoked.contains(&s.source) && s.tag.starts_with("remote-") {
                removed.insert(s.tag.clone());
                false
            } else {
                true
            }
        });
        if removed.is_empty() {
            return false;
        }
        if self.current.as_ref().is_some_and(|id| removed.contains(id)) {
            self.current = None;
            self.position = 0.;
        }
        let keep = |id: &String| !removed.contains(id);
        self.queue.retain(keep);
        self.favorites.retain(keep);
        self.favorite_times.retain(|k, _| keep(k));
        self.history.retain(keep);
        self.records.retain(|r| keep(&r.0));
        for (_, ids) in &mut self.playlists {
            ids.retain(keep);
        }
        self.cloud_likes_total = None;
        true
    }

    pub(super) fn blank(&self) -> bool {
        self.current.is_none()
            && self.queue.is_empty()
            && self.favorites.is_empty()
            && self.favorite_times.is_empty()
            && self.history.is_empty()
            && self.records.is_empty()
            && self.playlists.is_empty()
            && self.streams.is_empty()
            && self.restored_like_sources.is_empty()
            && self.cloud_likes_total.is_none()
            && !self.manual_queue
            && self.volume.unwrap_or(0.85) == 0.85
            && self.mode == PlayMode::RepeatAll
    }

    pub(super) fn write(&self, dir: &Path) -> io::Result<()> {
        let raw = serde_json::to_vec(self).map_err(io::Error::other)?;
        if raw.len() as u64 > MAX_SESSION {
            return Err(io::Error::other("本机播放记录过大"));
        }
        write_atomic_file_synced(&dir.join("session.json"), &raw)
    }
}

impl Media {
    // 仅交互式客户端显式开启，探针、测试和无权限环境沿用纯内存模式。
    #[cfg(test)]
    pub fn restore(&mut self, dir: PathBuf) {
        self.restore_upgrading(dir, None)
    }
    pub fn owns_profile(&self) -> bool {
        self.profile.is_some() && !self.block_save
    }
    pub fn restore_upgrading(&mut self, dir: PathBuf, legacy: Option<PathBuf>) {
        if self.importing || self.profile.is_some() || !self.tracks.is_empty() {
            return;
        }
        let Ok(profile) = Profile::open(dir) else {
            self.status = "曲库目录不可写或已由另一窗口使用，本次仅使用内存".into();
            return;
        };
        self.scan = Scan::start(Some(profile.dir.clone()));
        if !self
            .scan
            .as_ref()
            .is_some_and(|s| s.requests.try_send(Request::Resume(legacy)).is_ok())
        {
            self.scan = None;
            self.status = "无法启动曲库恢复".into();
            return;
        }
        self.restoring = true;
        self.importing = true;
        self.profile = Some(profile);
        self.status = SCANNING.into();
    }

    pub(super) fn changed(&mut self) {
        self.unsaved = true;
    }

    fn build_session_snapshot(&self) -> Session {
        // 远程条目保留展示字段与脱敏后的插件参数，重播时仍须向 Bridge 申请票据。
        let streams = StoredStream::collect(self);
        let tags: HashMap<_, _> = streams.iter().map(|(i, s)| (*i, &s.tag)).collect();
        let key = |i: &usize| self.keys.get(i).or_else(|| tags.get(i).copied()).cloned();
        let ids = |list: &[usize]| list.iter().filter_map(key).collect::<Vec<_>>();
        Session {
            current: key(&self.current).filter(|_| !self.queue.is_empty()),
            position: self.position,
            volume: Some(self.volume()),
            before_mute: self.before_mute,
            mode: self.mode,
            queue: ids(&self.queue),
            manual_queue: self.manual_queue,
            favorites: self
                .favorites
                .iter()
                .filter(|i| !self.cloud_likes.contains(i))
                .filter_map(key)
                .collect(),
            favorite_times: self
                .favorites
                .iter()
                .filter(|i| !self.cloud_likes.contains(i))
                .filter_map(|i| {
                    let ts = self.favorite_meta.get(i)?.liked_at.filter(|&t| t > 0)?;
                    Some((key(i)?, ts))
                })
                .collect(),
            history: ids(&self.history),
            records: self
                .records
                .iter()
                .filter_map(|r| Some((key(&r.track)?, r.played_at, r.listened_ms, r.completed)))
                .collect(),
            playlists: self
                .playlists
                .iter()
                .map(|p| (p.name.clone(), ids(&p.tracks)))
                .collect(),
            playlist_meta: self
                .playlists
                .iter()
                .map(|p| PlaylistMeta {
                    id: p.id.clone(),
                    description: p.description.clone(),
                    cover_url: p.cover_url.clone(),
                    cover_image: p.cover_image.clone(),
                    created_at: p.created_at,
                    updated_at: p.updated_at,
                })
                .collect(),
            streams: streams.into_iter().map(|(_, s)| s).collect(),
            restored_like_sources: self.legacy_likes.restored_sources(),
            cloud_likes_total: self.cloud_likes_total,
        }
    }

    pub(super) fn flush_session_now(&mut self) -> Result<(), String> {
        if self.restoring || self.block_save {
            return Err("本地歌单存档当前不可写，已保留原文件".into());
        }
        let Some(profile) = self.profile.as_ref() else {
            return Ok(());
        };
        let state = self.build_session_snapshot();
        profile
            .write_now(state)
            .map_err(|_| "写入本地歌单存档失败，已保留原文件".to_owned())?;
        if let Some(profile) = self.profile.as_mut() {
            profile.last = Instant::now();
            profile.failed.store(false, Ordering::Release);
            self.unsaved = false;
        }
        Ok(())
    }

    pub(super) fn save_if_due(&mut self, shutdown: bool) -> bool {
        if self.restoring || self.block_save {
            return false;
        }
        let Some(profile) = self.profile.as_ref() else {
            return false;
        };
        if !shutdown && profile.failed.swap(false, Ordering::AcqRel) {
            self.status = "无法写入播放记录，已保留上次的存档".into();
            self.unsaved = true;
            return true;
        }
        let elapsed = profile.last.elapsed();
        if !shutdown
            && !(self.unsaved && elapsed >= Duration::from_millis(650)
                || self.playing && elapsed >= Duration::from_secs(15))
        {
            return false;
        }
        let state = self.build_session_snapshot();
        if let Some(profile) = self.profile.as_mut() {
            profile.last = Instant::now();
            profile.enqueue(state);
            self.unsaved = false;
        }
        false
    }

    pub(super) fn begin_session(
        &mut self,
        session: Option<Box<Session>>,
        recoverable: Vec<super::legacy_likes::RecoverableLike>,
    ) {
        let Some(saved) = session else {
            self.block_save = true;
            self.legacy_likes.clear();
            self.status = "本机播放记录损坏，已保留原文件".into();
            return;
        };
        self.legacy_likes.stage(recoverable);
        if self.gain.is_none() || (self.migrating && !self.unsaved) {
            self.gain = saved
                .volume
                .filter(|v| v.is_finite())
                .map(|v| v.clamp(0., 1.));
            self.before_mute = saved.before_mute.filter(|v| *v > 0.01 && *v <= 1.);
        }
        if !self.unsaved && !self.mode_from_prefs {
            self.mode = saved.mode;
        }
        self.pending = Some(saved);
    }

    pub(super) fn finish_session(&mut self) {
        self.restoring = false;
        let Some(mut saved) = self.pending.take() else {
            return;
        };
        self.legacy_likes
            .activate(std::mem::take(&mut saved.restored_like_sources));
        if saved.forget_sources(&self.revoked_sources) {
            self.changed();
        }
        self.revoked_sources.clear();
        let mut restored = Vec::new();
        for s in saved.streams {
            if !s.tag.starts_with("remote-") || !StoredStream::identity(&s.source, &s.id) {
                continue;
            }
            let key = stream_key_for(&s.source, &s.id, &s.kind);
            let clean_data = s.data.and_then(|d| sanitize_data_map(Some(&serde_json::Value::Object(d))));
            // 恢复期间已经点播的条目仅补缺失参数，不覆盖较新的解析数据。
            if let Some(&i) = self.stream_keys.get(&key) {
                if self.stream_data(i).is_none() && clean_data.is_some() {
                    self.set_stream_meta(i, &s.kind, clean_data);
                    self.restored_streams.push((i, s.source, s.id));
                }
                restored.push((s.tag, i));
                continue;
            }
            let i = self.prepare_stream(
                &key,
                Track {
                    path: PathBuf::new(),
                    title: s.title,
                    artist: s.artist,
                    album: s.album,
                    duration: s.duration,
                },
            );
            let cover = sanitize_portable_cover_url(&s.cover).unwrap_or_else(|| StoredStream::cover_url(&s.cover));
            if !cover.is_empty() {
                if let Some(stream) = self.streams.get_mut(&i) {
                    stream.cover = cover;
                }
            }
            self.set_stream_meta(i, &s.kind, clean_data);
            self.restored_streams.push((i, s.source, s.id));
            restored.push((s.tag, i));
        }
        let mut by_id: HashMap<_, _> = self
            .keys
            .iter()
            .map(|(&i, key)| (key.as_str(), i))
            .collect();
        by_id.extend(restored.iter().map(|(s, i)| (s.as_str(), *i)));
        let indices = |ids: Vec<String>| {
            let mut seen = HashSet::new();
            ids.into_iter()
                .filter_map(|k| by_id.get(k.as_str()).copied())
                .filter(|&i| seen.insert(i))
                .collect::<Vec<_>>()
        };
        let merge = |visible: &mut Vec<usize>, incoming: Vec<usize>| {
            let mut seen = visible.iter().copied().collect::<HashSet<_>>();
            visible.extend(incoming.into_iter().filter(|&i| seen.insert(i)));
        };
        // 缓存分页期间已经发生的选择与编辑优先，避免迟到数据将用户切回旧曲目。
        let permanent = indices(saved.favorites);
        for i in &permanent {
            self.cloud_likes.remove(i);
        }
        merge(&mut self.favorites, permanent);
        for (tag, ts) in saved.favorite_times {
            if ts > 0 {
                if let Some(&i) = by_id.get(tag.as_str()) {
                    if self.favorites.contains(&i) {
                        self.favorite_meta
                            .entry(i)
                            .or_default()
                            .liked_at
                            .get_or_insert(ts);
                    }
                }
            }
        }
        if self.cloud_likes_total.is_none() {
            self.cloud_likes_total = saved.cloud_likes_total;
        }
        self.favorites_revision = self.favorites_revision.wrapping_add(1);
        self.list_revision = self.list_revision.wrapping_add(1);
        merge(&mut self.history, indices(saved.history));
        self.history.truncate(1000);
        self.records.extend(saved.records.into_iter().filter_map(
            |(tag, played_at, listened_ms, completed)| {
                Some(ListeningRecord {
                    track: *by_id.get(tag.as_str())?,
                    played_at,
                    listened_ms,
                    completed,
                })
            },
        ));
        self.records.truncate(1000);
        for (idx, (name, list)) in saved.playlists.into_iter().enumerate() {
            if let Some(name) = playlist_name(&name) {
                let meta = saved.playlist_meta.get(idx);
                if let Some(p) = self.playlists.iter_mut().find(|p| p.name == name) {
                    merge(&mut p.tracks, indices(list));
                    if let Some(m) = meta {
                        if p.id.is_empty() && !m.id.is_empty() {
                            p.id = m.id.clone();
                        }
                    }
                } else {
                    let mut pl = Playlist::new(name, indices(list));
                    if let Some(m) = meta {
                        if !m.id.is_empty() { pl.id = m.id.clone(); }
                        pl.description = m.description.clone();
                        pl.cover_url = m.cover_url.clone();
                        if let Some(cov) = m.cover_image.as_ref() {
                            if super::playlist_cover::validate_cover_struct(cov).is_ok() {
                                pl.cover_image = Some(cov.clone());
                            }
                        }
                        if m.created_at > 0 { pl.created_at = m.created_at; }
                        if m.updated_at > 0 { pl.updated_at = m.updated_at; }
                    }
                    self.playlists.push(pl);
                }
            }
        }
        if !self.manual_queue {
            let mut queue = indices(saved.queue);
            if !saved.manual_queue {
                merge(&mut queue, std::mem::take(&mut self.queue));
            }
            self.queue = queue;
            self.manual_queue = saved.manual_queue;
        }
        if self.queue.is_empty() {
            self.reset_track();
            return;
        }
        let current = saved
            .current
            .as_deref()
            .and_then(|k| by_id.get(k))
            .copied()
            .filter(|i| self.queue.contains(i));
        if !self.interacted {
            if let Some(i) = current {
                self.choose(i);
                if saved.position.is_finite() && saved.position > 0. {
                    self.position = if self.duration > 0. {
                        saved.position.min(self.duration)
                    } else {
                        saved.position
                    };
                }
            } else if let Some(&i) = self.queue.first() {
                self.choose(i);
            }
        }
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        self.cancel_quality();
        self.player.take();
        self.finish_record(false);
        // 注销后立即关闭时，不得用半份曲库覆盖存档，只从完整存档删除已撤销来源。
        if !self.revoked_sources.is_empty() {
            if let Some(profile) = &self.profile {
                if let Some(mut saved) = self.pending.take().or_else(|| Session::read(&profile.dir))
                {
                    if saved.forget_sources(&self.revoked_sources) {
                        profile.enqueue(*saved);
                    }
                }
            }
        }
        self.save_if_due(true);
    }
}
