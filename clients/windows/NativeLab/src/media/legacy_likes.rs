// 在生产模式按来源筛查旧版 liked.json 的在线收藏，仅在用户确认后迁入本机并记录已处理来源。

use super::{
    legacy::{read_restored_sources, reader, Song, MAX_TRACKS},
    library::{local, regular},
    profile::StoredStream,
    Media, Track,
};
use serde::{de::IgnoredAny, Deserialize};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub(super) struct RecoverableLike {
    pub(super) source: String,
    pub(super) id: String,
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) album: String,
    pub(super) duration: f64,
}

#[derive(Default)]
pub(super) struct LegacyLikes {
    pending: Vec<RecoverableLike>,
    staged: Vec<RecoverableLike>,
    restored_sources: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum MaybeSong {
    Song(Song),
    Ignore(IgnoredAny),
}

pub(super) fn valid_source(source: &str) -> bool {
    !source.eq_ignore_ascii_case("local") && StoredStream::identity(source, "0")
}

pub(super) fn normalize_sources(sources: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for source in sources {
        if valid_source(&source) && seen.insert(source.to_ascii_lowercase()) {
            out.push(source);
        }
    }
    out
}

fn matches_source(selected: &str, source: &str) -> bool {
    selected.is_empty()
        || selected.eq_ignore_ascii_case("aggregate")
        || selected.eq_ignore_ascii_case(source)
}

fn has_local_path(path: &Option<PathBuf>) -> bool {
    path.as_ref()
        .is_some_and(|p| !p.to_string_lossy().trim().is_empty())
}

pub(super) fn scan(root: &Path, source: &Path, restored: &[String]) -> Vec<RecoverableLike> {
    if !local(source) || !regular(source).is_some_and(|m| m.is_dir()) {
        return Vec::new();
    }
    let (Ok(src_canon), Ok(dst_canon)) = (source.canonicalize(), root.canonicalize()) else {
        return Vec::new();
    };
    if src_canon == dst_canon {
        return Vec::new();
    }
    let Ok(Some(file)) = reader(source, "liked.json") else {
        return Vec::new();
    };
    // 若旧版 liked-local.json 存在但损坏，宁可保守跳过，绝不重复推回已恢复来源。
    let Ok(legacy_restored) = read_restored_sources(source) else {
        return Vec::new();
    };
    let mut done = restored
        .iter()
        .chain(&legacy_restored)
        .filter(|s| valid_source(s))
        .map(|s| s.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    // 同步屏蔽保留字 local，防止伪造来源混入在线待恢复列表。
    done.insert("local".into());
    let Ok(entries) = serde_json::from_reader::<_, Vec<MaybeSong>>(file) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for entry in entries {
        if out.len() >= MAX_TRACKS {
            break;
        }
        let MaybeSong::Song(song) = entry else {
            continue;
        };
        if has_local_path(&song.local_path)
            || !valid_source(&song.source_id)
            || !StoredStream::identity(&song.source_id, &song.id)
            || done.contains(&song.source_id.to_ascii_lowercase())
        {
            continue;
        }
        let title = StoredStream::text(&song.title);
        if title.trim().is_empty() {
            continue;
        }
        if !seen.insert((song.source_id.to_ascii_lowercase(), song.id.clone())) {
            continue;
        }
        out.push(RecoverableLike {
            source: song.source_id,
            id: song.id,
            title,
            artist: StoredStream::text(&song.artist_text),
            album: StoredStream::text(&song.album_name),
            duration: song.duration_ms.max(0) as f64 / 1000.,
        });
    }
    out
}

impl LegacyLikes {
    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.staged.clear();
    }

    pub(super) fn stage(&mut self, items: Vec<RecoverableLike>) {
        self.staged = items;
    }

    pub(super) fn activate(&mut self, saved_sources: Vec<String>) {
        let mut combined = std::mem::take(&mut self.restored_sources);
        combined.extend(saved_sources);
        self.restored_sources = normalize_sources(combined);
        let done = self
            .restored_sources
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect::<HashSet<_>>();
        self.pending = std::mem::take(&mut self.staged)
            .into_iter()
            .filter(|item| !done.contains(&item.source.to_ascii_lowercase()))
            .collect();
    }

    pub(super) fn restored_sources(&self) -> Vec<String> {
        self.restored_sources.clone()
    }
}

impl Media {
    pub fn recoverable_likes(&self, selected: &str) -> usize {
        if self.restoring || !self.owns_profile() {
            return 0;
        }
        self.legacy_likes
            .pending
            .iter()
            .filter(|item| matches_source(selected, &item.source))
            .count()
    }

    pub fn restore_old_likes(&mut self, selected: &str) -> usize {
        if self.restoring || !self.owns_profile() {
            return 0;
        }
        let mut matched = Vec::new();
        let mut remaining = Vec::new();
        for item in std::mem::take(&mut self.legacy_likes.pending) {
            if matches_source(selected, &item.source) {
                matched.push(item);
            } else {
                remaining.push(item);
            }
        }
        self.legacy_likes.pending = remaining;
        if matched.is_empty() {
            return 0;
        }
        let mut handled = self
            .legacy_likes
            .restored_sources
            .iter()
            .map(|s| s.to_ascii_lowercase())
            .collect::<HashSet<_>>();
        let mut existing = self.favorites.iter().copied().collect::<HashSet<_>>();
        let mut insert_front = Vec::new();
        let mut added = 0usize;
        for item in matched {
            if handled.insert(item.source.to_ascii_lowercase()) {
                self.legacy_likes.restored_sources.push(item.source.clone());
            }
            let key = format!("{}:{}:{}", item.source.len(), item.source, item.id);
            let idx = if let Some(&i) = self.stream_keys.get(&key) {
                i
            } else {
                let i = self.prepare_stream(
                    &key,
                    Track {
                        path: PathBuf::new(),
                        title: item.title,
                        artist: item.artist,
                        album: item.album,
                        duration: item.duration,
                    },
                );
                self.restored_streams.push((i, item.source, item.id));
                i
            };
            if existing.insert(idx) {
                self.cloud_likes.remove(&idx);
                insert_front.push(idx);
                added += 1;
            } else if self.cloud_likes.remove(&idx) {
                added += 1;
            }
        }
        if !insert_front.is_empty() {
            self.favorites.splice(0..0, insert_front);
        }
        if added > 0 {
            self.revision = self.revision.wrapping_add(1);
            self.favorites_revision = self.favorites_revision.wrapping_add(1);
        }
        self.changed();
        added
    }
}
