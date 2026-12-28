// 将统一歌单 JSON 协议接入 NativeLab 曲库：支持单/全量导出、文件校验导入与离线曲目引用恢复。

pub use super::playlist_codec::{
    decode_exchange_json, encode_all_exchange_json, encode_single_exchange_json,
    sanitize_portable_cover_url, ExchangeAlbum, ExchangeArtist, ExchangePlaylist, ExchangeSong,
    PlaylistImportSummary, PLAYLIST_EXCHANGE_MAX_BYTES, PLAYLIST_EXCHANGE_SCHEMA,
    PLAYLIST_EXCHANGE_VERSION,
};
use super::{
    favorites::now_ms,
    playlist_codec::{clean_text, dedupe_songs},
    profile::StoredStream,
    Media, Playlist, Track,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

impl Media {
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

    fn stream_identity_map(&self) -> HashMap<usize, (String, String)> {
        let mut map = HashMap::new();
        for (key, &idx) in &self.stream_keys {
            let Some((n, rest)) = key.split_once(':') else {
                continue;
            };
            let Ok(len) = n.parse::<usize>() else {
                continue;
            };
            let Some((source, tail)) = rest.split_at_checked(len) else {
                continue;
            };
            let Some(id) = tail.strip_prefix(':') else {
                continue;
            };
            map.insert(idx, (source.to_owned(), id.to_owned()));
        }
        map
    }

    fn playlist_to_exchange(
        &self,
        index: usize,
        playlist: &Playlist,
        stream_ids: &HashMap<usize, (String, String)>,
        fallback_now: u64,
    ) -> ExchangePlaylist {
        let mut songs = Vec::new();
        for &track_idx in &playlist.tracks {
            let Some(track) = self.tracks.get(track_idx) else {
                continue;
            };
            let (source_id, id, cover_url) = if let Some((source, sid)) = stream_ids.get(&track_idx) {
                (
                    source.clone(),
                    sid.clone(),
                    sanitize_portable_cover_url(self.stream_cover(track_idx)),
                )
            } else if let Some(local_key) = self.keys.get(&track_idx) {
                ("local".to_owned(), local_key.clone(), None)
            } else {
                ("local".to_owned(), format!("win-track-{track_idx}"), None)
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
                .map(|name| ExchangeArtist {
                    id: None,
                    name: name.to_owned(),
                })
                .collect();
            let album_name = clean_text(&track.album, 512);
            let album = (!album_name.is_empty()).then(|| ExchangeAlbum {
                id: None,
                name: album_name.clone(),
            });
            let duration_ms = (track.duration.is_finite() && track.duration > 0.)
                .then(|| (track.duration * 1000.).round() as u64);
            let kind = if source_id.eq_ignore_ascii_case("local") {
                "local".to_owned()
            } else {
                "song".to_owned()
            };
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
                data: None,
            });
        }
        let id = if playlist.id.trim().is_empty() {
            format!("win-pl-{}", index + 1)
        } else {
            playlist.id.clone()
        };
        let created_at = if playlist.created_at > 0 {
            playlist.created_at
        } else {
            fallback_now
        };
        let updated_at = if playlist.updated_at > 0 {
            playlist.updated_at
        } else {
            created_at
        };
        ExchangePlaylist {
            id,
            title: playlist.name.clone(),
            description: (!playlist.description.trim().is_empty())
                .then(|| clean_text(&playlist.description, 2000)),
            cover_url: sanitize_portable_cover_url(&playlist.cover_url),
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

    fn resolve_imported_song(&mut self, song: &ExchangeSong) -> Option<usize> {
        if song.source_id.eq_ignore_ascii_case("local") {
            if let Some((&idx, _)) = self.keys.iter().find(|(_, k)| k.as_str() == song.id) {
                return Some(idx);
            }
        }
        if !StoredStream::identity(&song.source_id, &song.id) {
            return None;
        }
        let key = format!("{}:{}:{}", song.source_id.len(), song.source_id, song.id);
        if let Some(&idx) = self.stream_keys.get(&key) {
            return Some(idx);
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
        self.restored_streams
            .push((idx, song.source_id.clone(), song.id.clone()));
        Some(idx)
    }

    pub fn import_playlists_json(&mut self, raw: &str) -> Result<PlaylistImportSummary, String> {
        let now = now_ms();
        let incoming = decode_exchange_json(raw, now)?;
        let mut summary = PlaylistImportSummary::default();
        if incoming.is_empty() {
            return Ok(summary);
        }

        let mut changed = false;
        for item in incoming {
            let mut resolved_tracks = Vec::new();
            let mut seen_tracks = HashSet::new();
            for song in &item.songs {
                if let Some(idx) = self.resolve_imported_song(song) {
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
            if delta > 0 || meta_changed {
                existing.updated_at = existing.updated_at.max(now);
                summary.merged_playlists += 1;
                summary.added_songs += delta;
                changed = true;
            }
        }
        if changed {
            self.bump_lists();
            self.changed();
        }
        Ok(summary)
    }

    pub fn export_playlists_file(&self, index: Option<usize>, path: &Path) -> Result<usize, String> {
        let (json, count) = match index {
            Some(i) => (self.export_single_playlist_json(i)?, 1),
            None => (self.export_all_playlists_json()?, self.playlists.len()),
        };
        fs::write(path, json.as_bytes())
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
