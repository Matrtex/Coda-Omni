// 将统一歌单 JSON 协议接入 NativeLab 曲库：单/全量原子导出、落盘确认导入与 cloud/song 曲目恢复。

pub use super::playlist_codec::{
    decode_exchange_json, encode_all_exchange_json, encode_single_exchange_json, ExchangeAlbum,
    ExchangeArtist, ExchangePlaylist, ExchangeSong, PlaylistImportSummary,
    PLAYLIST_EXCHANGE_SCHEMA, PLAYLIST_EXCHANGE_VERSION,
};
pub use super::playlist_sanitize::{
    sanitize_portable_cover_url, write_atomic_file_synced, PLAYLIST_EXCHANGE_MAX_BYTES,
};
use super::{
    favorites::now_ms,
    playlist_codec::dedupe_songs,
    playlist_cover::{validate_cover_struct, PlaylistCoverImage},
    playlist_sanitize::{clean_text, sanitize_data_map},
    profile::StoredStream,
    stream::{parse_stream_key, stream_key_for},
    Media, Playlist, Track,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

impl Media {
    pub fn set_playlist_cover(
        &mut self,
        p: usize,
        cover: Option<PlaylistCoverImage>,
    ) -> Result<(), String> {
        if let Some(ref cov) = cover {
            validate_cover_struct(cov)?;
        }
        if self.profile.is_some() && (self.restoring || self.block_save) {
            return Err("本地歌单存档当前不可写，已保留原封面".into());
        }
        let Some(prev) = self.playlists.get(p).map(|pl| (pl.cover_image.clone(), pl.updated_at)) else {
            return Err("未找到指定的本地歌单".into());
        };
        if prev.0 == cover {
            return Ok(());
        }
        let prev_unsaved = self.unsaved;
        if let Some(pl) = self.playlists.get_mut(p) {
            pl.cover_image = cover;
            pl.updated_at = now_ms();
        }
        if self.profile.is_some() {
            if let Err(err) = self.flush_session_now() {
                if let Some(pl) = self.playlists.get_mut(p) {
                    pl.cover_image = prev.0;
                    pl.updated_at = prev.1;
                }
                self.unsaved = prev_unsaved;
                return Err(err);
            }
        } else {
            self.changed();
        }
        self.bump_lists();
        Ok(())
    }

    pub fn move_playlist_track(&mut self, p: usize, from: usize, to: usize) -> bool {
        let Some(list) = self.playlists.get_mut(p) else {
            return false;
        };
        if from >= list.tracks.len() || to >= list.tracks.len() || from == to {
            return false;
        }
        let item = list.tracks.remove(from);
        list.tracks.insert(to, item);
        list.updated_at = now_ms();
        self.bump_lists();
        self.changed();
        true
    }

    fn stream_identity_map(&self) -> HashMap<usize, (String, String, bool)> {
        let mut map = HashMap::new();
        for (key, &idx) in &self.stream_keys {
            if let Some((source, id, is_cloud)) = parse_stream_key(key) {
                map.insert(idx, (source.to_owned(), id.to_owned(), is_cloud));
            }
        }
        map
    }

    fn playlist_to_exchange(
        &self,
        index: usize,
        playlist: &Playlist,
        stream_ids: &HashMap<usize, (String, String, bool)>,
        fallback_now: u64,
    ) -> ExchangePlaylist {
        let mut songs = Vec::new();
        for &track_idx in &playlist.tracks {
            let Some(track) = self.tracks.get(track_idx) else {
                continue;
            };
            let (source_id, id, cover_url, kind, data) =
                if let Some((source, sid, is_cloud)) = stream_ids.get(&track_idx) {
                    let resolved_kind = if *is_cloud {
                        "cloud".to_owned()
                    } else {
                        let stored = self.stream_kind(track_idx);
                        if !stored.is_empty() {
                            stored.to_owned()
                        } else if source.eq_ignore_ascii_case("local") {
                            "local".to_owned()
                        } else {
                            "song".to_owned()
                        }
                    };
                    let data = self.stream_data(track_idx).and_then(|d| {
                        sanitize_data_map(Some(&serde_json::Value::Object(d.clone())))
                    });
                    (
                        source.clone(),
                        sid.clone(),
                        sanitize_portable_cover_url(self.stream_cover(track_idx)),
                        resolved_kind,
                        data,
                    )
                } else if let Some(local_key) = self.keys.get(&track_idx) {
                    ("local".to_owned(), local_key.clone(), None, "local".to_owned(), None)
                } else {
                    ("local".to_owned(), format!("win-track-{track_idx}"), None, "local".to_owned(), None)
                };
            let title = clean_text(&track.title, 512);
            if title.is_empty() {
                continue;
            }
            let artist = clean_text(&track.artist, 512);
            let artists: Vec<ExchangeArtist> = artist
                .split('/')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(|name| ExchangeArtist { id: None, name: name.to_owned() })
                .collect();
            let album_name = clean_text(&track.album, 512);
            let album = (!album_name.is_empty()).then(|| ExchangeAlbum {
                id: None,
                name: album_name.clone(),
            });
            let duration_ms = (track.duration.is_finite() && track.duration > 0.)
                .then(|| (track.duration * 1000.).round() as u64);
            songs.push(ExchangeSong {
                id,
                source_id,
                title,
                artists,
                artist_text: (!artist.is_empty()).then_some(artist),
                album,
                album_name: (!album_name.is_empty()).then_some(album_name),
                duration_ms,
                cover_url,
                kind: Some(kind),
                data,
            });
        }
        let id = if playlist.id.trim().is_empty() {
            format!("win-pl-{}", index + 1)
        } else {
            playlist.id.clone()
        };
        let created_at = if playlist.created_at > 0 { playlist.created_at } else { fallback_now };
        let updated_at = if playlist.updated_at > 0 { playlist.updated_at } else { created_at };
        ExchangePlaylist {
            id,
            title: playlist.name.clone(),
            description: (!playlist.description.trim().is_empty())
                .then(|| clean_text(&playlist.description, 2000)),
            cover_url: sanitize_portable_cover_url(&playlist.cover_url),
            cover_image: playlist.cover_image.clone(),
            created_at,
            updated_at,
            songs: dedupe_songs(songs),
        }
    }

    pub fn export_single_playlist_json(&self, index: usize) -> Result<String, String> {
        let playlist = self
            .playlists
            .get(index)
            .ok_or_else(|| "未找到指定的本地歌单".to_owned())?;
        let now = now_ms();
        let stream_ids = self.stream_identity_map();
        let entry = self.playlist_to_exchange(index, playlist, &stream_ids, now);
        encode_single_exchange_json(&entry, now)
    }

    pub fn export_all_playlists_json(&self) -> Result<String, String> {
        let now = now_ms();
        let stream_ids = self.stream_identity_map();
        let entries: Vec<ExchangePlaylist> = self
            .playlists
            .iter()
            .enumerate()
            .map(|(i, p)| self.playlist_to_exchange(i, p, &stream_ids, now))
            .collect();
        encode_all_exchange_json(&entries, now)
    }

    fn resolve_imported_song(
        &mut self,
        song: &ExchangeSong,
        mutated_streams: &mut HashMap<usize, (String, String, Option<serde_json::Map<String, serde_json::Value>>)>,
    ) -> Option<(usize, Option<(String, usize)>)> {
        let kind = song.kind.as_deref().unwrap_or(if song.source_id.eq_ignore_ascii_case("local") {
            "local"
        } else {
            "song"
        });
        if song.source_id.eq_ignore_ascii_case("local") && !kind.eq_ignore_ascii_case("cloud") {
            if let Some((&idx, _)) = self.keys.iter().find(|(_, k)| k.as_str() == song.id) {
                return Some((idx, None));
            }
        }
        if !StoredStream::identity(&song.source_id, &song.id) {
            return None;
        }
        let key = stream_key_for(&song.source_id, &song.id, kind);
        if let Some(&idx) = self.stream_keys.get(&key) {
            let need_cover = self.stream_cover(idx).trim().is_empty()
                && song.cover_url.as_deref().and_then(sanitize_portable_cover_url).is_some();
            let need_meta = self.stream_data(idx).is_none() && song.data.is_some();
            if need_cover || need_meta {
                if let Some(stream) = self.streams.get(&idx) {
                    mutated_streams
                        .entry(idx)
                        .or_insert_with(|| (stream.cover.clone(), stream.kind.clone(), stream.data.clone()));
                }
                if need_cover {
                    if let Some(cover) = song.cover_url.as_deref().and_then(sanitize_portable_cover_url) {
                        self.set_stream_cover(idx, &cover);
                    }
                }
                if need_meta {
                    self.set_stream_meta(idx, kind, song.data.clone());
                }
                self.restored_streams.push((idx, song.source_id.clone(), song.id.clone()));
            }
            return Some((idx, None));
        }
        let idx = self.prepare_stream(
            &key,
            Track {
                path: PathBuf::new(),
                title: StoredStream::text(&song.title),
                artist: StoredStream::text(&song.display_artist()),
                album: StoredStream::text(&song.display_album()),
                duration: song.duration_ms.unwrap_or(0) as f64 / 1000.,
            },
        );
        if let Some(cover) = song.cover_url.as_deref().and_then(sanitize_portable_cover_url) {
            self.set_stream_cover(idx, &cover);
        }
        self.set_stream_meta(idx, kind, song.data.clone());
        self.restored_streams
            .push((idx, song.source_id.clone(), song.id.clone()));
        Some((idx, Some((key, idx))))
    }

    fn rollback_import_changes(
        &mut self,
        prev_playlists: Vec<Playlist>,
        prev_tracks_len: usize,
        prev_restored_len: usize,
        prev_unsaved: bool,
        added_stream_keys: Vec<(String, usize)>,
        mutated_streams: HashMap<usize, (String, String, Option<serde_json::Map<String, serde_json::Value>>)>,
    ) {
        self.playlists = prev_playlists;
        self.tracks.truncate(prev_tracks_len);
        self.restored_streams.truncate(prev_restored_len);
        for (key, idx) in added_stream_keys {
            self.stream_keys.remove(&key);
            self.streams.remove(&idx);
        }
        for (idx, (cover, kind, data)) in mutated_streams {
            if let Some(stream) = self.streams.get_mut(&idx) {
                stream.cover = cover;
                stream.kind = kind;
                stream.data = data;
            }
        }
        self.unsaved = prev_unsaved;
    }

    /// 解析并合并歌单；若当前已绑定本机资料目录，须先原子落盘确认成功，失败则完整回滚内存（含既有 Stream 元数据与 unsaved）。
    pub fn import_playlists_json(&mut self, raw: &str) -> Result<PlaylistImportSummary, String> {
        let now = now_ms();
        let incoming = decode_exchange_json(raw, now)?;
        let mut summary = PlaylistImportSummary::default();
        if incoming.is_empty() {
            return Ok(summary);
        }
        if self.profile.is_some() && (self.restoring || self.block_save) {
            return Err("本地歌单存档当前不可写，已保留原文件".into());
        }

        let prev_playlists = self.playlists.clone();
        let prev_tracks_len = self.tracks.len();
        let prev_restored_len = self.restored_streams.len();
        let prev_unsaved = self.unsaved;
        let mut added_stream_keys: Vec<(String, usize)> = Vec::new();
        let mut mutated_streams: HashMap<usize, (String, String, Option<serde_json::Map<String, serde_json::Value>>)> =
            HashMap::new();

        let mut changed = false;
        for item in incoming {
            let mut resolved_tracks = Vec::new();
            let mut seen_tracks = HashSet::new();
            for song in &item.songs {
                if let Some((idx, created)) = self.resolve_imported_song(song, &mut mutated_streams) {
                    if let Some(pair) = created {
                        added_stream_keys.push(pair);
                    }
                    if seen_tracks.insert(idx) {
                        resolved_tracks.push(idx);
                    }
                }
            }
            let matched = self
                .playlists
                .iter()
                .position(|p| !p.id.is_empty() && p.id == item.id)
                .or_else(|| {
                    self.playlists
                        .iter()
                        .position(|p| p.name.trim().eq_ignore_ascii_case(item.title.trim()))
                });
            let Some(pos) = matched else {
                summary.added_playlists += 1;
                summary.added_songs += resolved_tracks.len();
                self.playlists.push(Playlist {
                    id: item.id,
                    name: item.title,
                    description: item.description.unwrap_or_default(),
                    cover_url: item.cover_url.unwrap_or_default(),
                    cover_image: item.cover_image,
                    created_at: item.created_at,
                    updated_at: item.updated_at,
                    tracks: resolved_tracks,
                });
                changed = true;
                continue;
            };
            let existing = &mut self.playlists[pos];
            let mut existing_set: HashSet<usize> = existing.tracks.iter().copied().collect();
            let before = existing.tracks.len();
            for idx in resolved_tracks {
                if existing_set.insert(idx) {
                    existing.tracks.push(idx);
                }
            }
            let delta = existing.tracks.len() - before;
            let mut meta_changed = false;
            if existing.id.trim().is_empty() && !item.id.trim().is_empty() {
                existing.id = item.id;
                meta_changed = true;
            }
            if existing.description.trim().is_empty() {
                if let Some(desc) = item.description {
                    existing.description = desc;
                    meta_changed = true;
                }
            }
            if existing.cover_url.trim().is_empty() {
                if let Some(cover) = item.cover_url {
                    existing.cover_url = cover;
                    meta_changed = true;
                }
            }
            if existing.cover_image.is_none() {
                if let Some(cover_img) = item.cover_image {
                    existing.cover_image = Some(cover_img);
                    meta_changed = true;
                }
            }
            if delta > 0 || meta_changed {
                existing.updated_at = existing.updated_at.max(now);
                summary.merged_playlists += 1;
                summary.added_songs += delta;
                changed = true;
            }
        }
        if changed {
            if self.profile.is_some() {
                if let Err(err) = self.flush_session_now() {
                    self.rollback_import_changes(
                        prev_playlists,
                        prev_tracks_len,
                        prev_restored_len,
                        prev_unsaved,
                        added_stream_keys,
                        mutated_streams,
                    );
                    return Err(err);
                }
            } else {
                self.changed();
            }
            self.bump_lists();
        } else {
            self.rollback_import_changes(
                prev_playlists,
                prev_tracks_len,
                prev_restored_len,
                prev_unsaved,
                added_stream_keys,
                mutated_streams,
            );
        }
        Ok(summary)
    }

    pub fn export_playlists_file(&self, index: Option<usize>, path: &Path) -> Result<usize, String> {
        let (json, count) = match index {
            Some(i) => (self.export_single_playlist_json(i)?, 1),
            None => (self.export_all_playlists_json()?, self.playlists.len()),
        };
        write_atomic_file_synced(path, json.as_bytes())
            .map_err(|_| "写入歌单 JSON 文件失败，请检查路径权限与剩余空间".to_owned())?;
        Ok(count)
    }

    pub fn import_playlists_file(&mut self, path: &Path) -> Result<PlaylistImportSummary, String> {
        let meta = fs::metadata(path).map_err(|_| "无法读取所选歌单 JSON 文件".to_owned())?;
        if !meta.is_file() {
            return Err("所选路径不是有效文件".into());
        }
        if meta.len() as usize > PLAYLIST_EXCHANGE_MAX_BYTES {
            return Err("歌单 JSON 文件超过 16 MB 限制".into());
        }
        let bytes = fs::read(path).map_err(|_| "读取歌单 JSON 文件失败".to_owned())?;
        let raw = String::from_utf8(bytes)
            .map_err(|_| "歌单 JSON 文件不是有效的 UTF-8 编码".to_owned())?;
        self.import_playlists_json(&raw)
    }
}
