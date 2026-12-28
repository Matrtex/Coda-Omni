// 用稳定曲目下标区分资料库与播放顺序，处理循环、历史、收藏和本机歌单。

use super::Media;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

/// 缓存播放队列与本地歌单的归属判定结果，将万级歌单首页滚动检查降至 O(1)。
#[derive(Default)]
pub(super) struct PlaylistMatchCache {
    stamp: (u64, usize, Option<usize>, Option<usize>, usize),
    queue_set: HashSet<usize>,
    results: HashMap<usize, (usize, Option<usize>, Option<usize>, bool)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PlayMode {
    #[default]
    RepeatAll,
    Shuffle,
    RepeatOne,
    Sequence,
}

impl PlayMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::RepeatAll => "列表循环",
            Self::Shuffle => "随机播放",
            Self::RepeatOne => "单曲循环",
            Self::Sequence => "顺序播放",
        }
    }
}

pub struct ListeningRecord {
    pub track: usize,
    pub played_at: u64,
    pub listened_ms: u64,
    pub completed: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cover_url: String,
    pub cover_image: Option<super::playlist_cover::PlaylistCoverImage>,
    pub created_at: u64,
    pub updated_at: u64,
    pub tracks: Vec<usize>,
}

impl Playlist {
    pub fn new(name: String, tracks: Vec<usize>) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(1);
        let now = super::favorites::now_ms();
        let seq = SEQ.fetch_add(1, Ordering::Relaxed);
        Self {
            id: format!("win-pl-{now}-{seq}"),
            name,
            description: String::new(),
            cover_url: String::new(),
            cover_image: None,
            created_at: now,
            updated_at: now,
            tracks,
        }
    }
}

pub(super) fn playlist_name(value: &str) -> Option<String> {
    let name = value.trim();
    (!name.is_empty() && !name.chars().any(char::is_control) && name.chars().count() <= 100)
        .then(|| name.to_owned())
}

impl Media {
    /// 启动时优先应用 preferences.json 中持久化的播放模式，不被旧会话覆盖。
    pub fn set_initial_mode(&mut self, mode: PlayMode) {
        self.mode = mode;
        self.mode_from_prefs = true;
    }

    pub fn cycle_mode(&mut self) {
        self.mode = match self.mode {
            PlayMode::RepeatAll => PlayMode::Shuffle,
            PlayMode::Shuffle => PlayMode::RepeatOne,
            PlayMode::RepeatOne => PlayMode::Sequence,
            PlayMode::Sequence => PlayMode::RepeatAll,
        };
        self.mode_changed();
    }

    pub fn toggle_shuffle(&mut self) {
        self.mode = if self.mode == PlayMode::Shuffle {
            PlayMode::RepeatAll
        } else {
            PlayMode::Shuffle
        };
        self.mode_changed();
    }

    fn mode_changed(&mut self) {
        self.shuffle.clear();
        if self.mode == PlayMode::Shuffle && self.started {
            self.shuffle.confirm(self.current);
        }
        self.status = self.mode.label().into();
        self.changed();
    }

    pub(super) fn bump_lists(&mut self) {
        self.list_revision = self.list_revision.wrapping_add(1);
    }

    /// 判断当前播放队列是否完全归属于指定本地歌单且包含当前曲目（按队列/歌单版本缓存，避免 O(N×M) 扫描）。
    pub fn queue_matches_playlist(&self, playlist_index: usize, current: usize) -> bool {
        let Some(list) = self.playlists.get(playlist_index) else {
            return false;
        };
        if list.tracks.is_empty() || self.queue.is_empty() {
            return false;
        }
        let stamp = (
            self.list_revision,
            self.queue.len(),
            self.queue.first().copied(),
            self.queue.last().copied(),
            self.playlists.len(),
        );
        let list_sig = (
            list.tracks.len(),
            list.tracks.first().copied(),
            list.tracks.last().copied(),
        );
        let mut cache = self.playlist_match_cache.borrow_mut();
        if cache.stamp != stamp || cache.queue_set.is_empty() {
            cache.stamp = stamp;
            cache.queue_set.clear();
            cache.queue_set.reserve(self.queue.len());
            cache.queue_set.extend(self.queue.iter().copied());
            cache.results.clear();
        }
        let subset = match cache.results.get(&playlist_index) {
            Some(&(len, first, last, matched))
                if (len, first, last) == list_sig =>
            {
                matched
            }
            _ => {
                let matched = if list.tracks.len() < cache.queue_set.len() {
                    false
                } else {
                    let list_set: HashSet<usize> = list.tracks.iter().copied().collect();
                    cache.queue_set.iter().all(|id| list_set.contains(id))
                };
                cache
                    .results
                    .insert(playlist_index, (list_sig.0, list_sig.1, list_sig.2, matched));
                matched
            }
        };
        subset && (cache.queue_set.contains(&current) || list.tracks.contains(&current))
    }

    fn edit_queue(&mut self) {
        self.manual_queue = true;
        self.bump_lists();
        self.changed();
    }

    pub fn enqueue(&mut self, i: usize) {
        if !self.available(i) || self.queue.contains(&i) {
            return;
        }
        let empty = self.queue.is_empty();
        self.queue.push(i);
        self.edit_queue();
        if empty {
            self.select(i);
        }
    }

    pub fn random_index(&mut self, len: usize) -> usize {
        if len <= 1 {
            return 0;
        }
        if self.shuffle_seed == 0 {
            self.shuffle_seed = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(1, |d| (d.as_nanos() as u64) | 1);
        }
        let x = &mut self.shuffle_seed;
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        *x as usize % len
    }

    pub fn play_next(&mut self, i: usize) {
        if !self.available(i) {
            return;
        }
        if self.queue.is_empty() {
            self.enqueue(i);
            return;
        }
        if i == self.current {
            return;
        }
        self.queue.retain(|&v| v != i);
        let pos = self
            .queue
            .iter()
            .position(|&v| v == self.current)
            .map_or(0, |p| p + 1);
        self.queue.insert(pos, i);
        self.play_next_queue.retain(|&v| v != i);
        self.play_next_queue.push_front(i);
        self.edit_queue();
    }

    pub fn move_queue(&mut self, from: usize, to: usize) {
        if from < self.queue.len() && to < self.queue.len() && from != to {
            let i = self.queue.remove(from);
            self.queue.insert(to, i);
            self.edit_queue();
        }
    }

    pub fn remove_queue(&mut self, i: usize) {
        let Some(pos) = self.queue.iter().position(|&v| v == i) else {
            return;
        };
        self.queue.remove(pos);
        self.play_next_queue.retain(|&v| v != i);
        self.shuffle.remove(i);
        self.edit_queue();
        if self.queue.is_empty() {
            self.clear_queue();
        } else if i == self.current {
            let resume = self.playing;
            self.select(self.queue[pos.min(self.queue.len() - 1)]);
            if resume {
                self.start_playback();
            }
        }
    }

    pub fn clear_queue(&mut self) {
        self.queue.clear();
        self.play_next_queue.clear();
        self.shuffle.clear();
        self.interacted = true;
        self.reset_track();
        self.edit_queue();
        self.status = "已清空播放队列".into();
    }

    pub fn play_list(&mut self, ids: &[usize], start: usize) {
        let mut seen = HashSet::new();
        let queue: Vec<_> = ids
            .iter()
            .copied()
            .filter(|&i| self.available(i) && seen.insert(i))
            .collect();
        let Some(&first) = queue.first() else { return };
        let selected = if seen.contains(&start) { start } else { first };
        let empty = self.queue.is_empty();
        if self.queue != queue {
            self.queue = queue;
            self.shuffle.clear();
            if self.mode == PlayMode::Shuffle && self.current == selected && self.started {
                self.shuffle.confirm(selected);
            }
        }
        self.play_next_queue.clear();
        self.edit_queue();
        if empty {
            self.select(selected);
        }
        self.play(selected);
    }

    /// 按最终排序结果补齐并重排喜欢播放队列，严格保留当前曲目与用户手动插播顺序。
    pub fn sync_favorites_queue(&mut self, sorted: &[usize]) {
        if self.queue.is_empty() || sorted.is_empty() {
            return;
        }
        let mut seen = HashSet::new();
        let mut next_queue = Vec::with_capacity(sorted.len().max(self.queue.len()));
        for &id in sorted {
            if self.available(id) && seen.insert(id) {
                next_queue.push(id);
            }
        }
        for &id in &self.queue {
            if self.available(id) && seen.insert(id) {
                next_queue.push(id);
            }
        }
        if next_queue.is_empty() {
            return;
        }
        // 将手动「下一首播放」条目保留在当前曲目之后，不破坏用户插播。
        if !self.play_next_queue.is_empty() && seen.contains(&self.current) {
            let manual: Vec<usize> = self
                .play_next_queue
                .iter()
                .copied()
                .filter(|&id| id != self.current && seen.contains(&id))
                .collect();
            if !manual.is_empty() {
                next_queue.retain(|id| !manual.contains(id));
                if let Some(pos) = next_queue.iter().position(|&id| id == self.current) {
                    for (offset, id) in manual.into_iter().enumerate() {
                        next_queue.insert(pos + 1 + offset, id);
                    }
                }
            }
        }
        if next_queue != self.queue {
            self.queue = next_queue;
            self.edit_queue();
        }
    }

    pub fn play(&mut self, i: usize) {
        if !self.available(i) {
            return;
        }
        if self.current != i || !self.queue.contains(&i) {
            if self.mode == PlayMode::Shuffle {
                self.shuffle.branch(self.current, false);
            }
            self.select(i);
        }
        self.start_playback();
    }

    /// 仅在有目标时切换并请求起播。顺序队尾保留当前仍在途的解析。
    pub fn step(&mut self, delta: i32) -> bool {
        let Some(i) = self.destination(delta, false) else {
            return false;
        };
        if self.mode == PlayMode::Shuffle && delta < 0 && i == self.current {
            self.seek(0.);
        } else {
            self.select(i);
        }
        self.start_playback();
        true
    }

    /// 判断当前队列是否存在可自动切换的下一首（顺序播放到达队尾时返回 false）。
    pub fn has_next_track(&self) -> bool {
        let n = self.queue.len();
        if n <= 1 || self.mode == PlayMode::RepeatOne {
            return false;
        }
        if self.mode == PlayMode::Shuffle {
            return self.has_shuffle_target();
        }
        if self.mode == PlayMode::Sequence {
            let at = self
                .queue
                .iter()
                .position(|&v| v == self.current)
                .unwrap_or(0);
            return at + 1 < n;
        }
        true
    }

    pub(super) fn destination(&mut self, delta: i32, ended: bool) -> Option<usize> {
        let n = self.queue.len();
        if n == 0 || delta == 0 {
            return None;
        }
        if ended && self.mode == PlayMode::RepeatOne {
            return Some(self.current);
        }
        if delta > 0 {
            while let Some(manual_next) = self.play_next_queue.pop_front() {
                if manual_next != self.current
                    && self.queue.contains(&manual_next)
                    && self.available(manual_next)
                {
                    if self.mode == PlayMode::Shuffle {
                        self.shuffle.branch(self.current, true);
                    }
                    return Some(manual_next);
                }
            }
        }
        if self.mode == PlayMode::Shuffle {
            return self.shuffle_destination(delta < 0);
        }
        let at = self
            .queue
            .iter()
            .position(|&v| v == self.current)
            .unwrap_or(0);
        let next = at as i64 + delta as i64;
        if self.mode == PlayMode::Sequence && next >= n as i64 {
            return None;
        }
        Some(self.queue[next.rem_euclid(n as i64) as usize])
    }

    pub fn toggle_favorite(&mut self, i: usize) {
        if !self.available(i) {
            return;
        }
        if let Some(p) = self.favorites.iter().position(|&v| v == i) {
            self.cloud_likes.remove(&i);
            self.favorite_meta.remove(&i);
            self.favorites.remove(p);
        } else {
            self.favorites.insert(0, i);
            self.favorite_meta.insert(
                i,
                super::FavoriteMeta {
                    liked_at: Some(super::favorites::now_ms()),
                    source_rank: None,
                },
            );
        }
        self.favorites_revision = self.favorites_revision.wrapping_add(1);
        self.changed();
    }

    pub(super) fn pause_record(&mut self) {
        if let Some(t) = self.observed.take() {
            self.listened += t.elapsed();
        }
    }

    pub(super) fn finish_record(&mut self, completed: bool) {
        self.pause_record();
        let listened_ms = std::mem::take(&mut self.listened).as_millis() as u64;
        if listened_ms < 4000 {
            return;
        }
        self.records.insert(
            0,
            ListeningRecord {
                track: self.current,
                played_at: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as u64),
                listened_ms,
                completed,
            },
        );
        self.records.truncate(1000);
        self.bump_lists();
        self.changed();
    }

    pub(super) fn remember(&mut self) {
        if self.mode == PlayMode::Shuffle {
            self.shuffle.confirm(self.current);
        }
        self.observed = Some(std::time::Instant::now());
        self.changed();
        if self.history.first() != Some(&self.current) {
            self.history.retain(|&v| v != self.current);
            self.history.insert(0, self.current);
            self.history.truncate(1000);
            self.bump_lists();
            self.changed();
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.records.clear();
        self.observed = None;
        self.listened = Default::default();
        self.bump_lists();
        self.changed();
    }

    pub fn create_playlist(&mut self, name: &str) -> Option<usize> {
        let name = playlist_name(name)?;
        if self.playlists.iter().any(|p| p.name == name) {
            return None;
        }
        self.playlists.push(Playlist::new(name, Vec::new()));
        self.bump_lists();
        self.changed();
        Some(self.playlists.len() - 1)
    }

    pub fn rename_playlist(&mut self, p: usize, name: &str) {
        let Some(name) = playlist_name(name) else {
            return;
        };
        if p < self.playlists.len() && !self.playlists.iter().any(|list| list.name == name) {
            self.playlists[p].name = name;
            self.playlists[p].updated_at = super::favorites::now_ms();
            self.bump_lists();
            self.changed();
        }
    }

    pub fn delete_playlist(&mut self, p: usize) {
        if p < self.playlists.len() {
            self.playlists.remove(p);
            self.bump_lists();
            self.changed();
        }
    }

    pub fn add_to_playlist(&mut self, p: usize, i: usize) {
        if !self.available(i) {
            return;
        }
        if let Some(list) = self.playlists.get_mut(p) {
            if !list.tracks.contains(&i) {
                list.tracks.push(i);
                self.bump_lists();
                self.changed();
            }
        }
    }

    pub fn remove_from_playlist(&mut self, p: usize, i: usize) {
        if let Some(list) = self.playlists.get_mut(p) {
            let before = list.tracks.len();
            list.tracks.retain(|&v| v != i);
            if list.tracks.len() != before {
                self.bump_lists();
            }
            self.changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remember_bumps_list_revision_when_reordering_history_in_place() {
        let mut media = Media::default();
        media.history = vec![0, 1];
        media.current = 1;
        let before = media.list_revision;
        media.remember();
        assert_eq!(media.history, vec![1, 0]);
        assert_ne!(media.list_revision, before);
        assert_eq!(media.revision, 0);
    }

    #[test]
    fn play_next_takes_strict_priority_in_shuffle_mode_and_random_start_varies() {
        let mut media = Media::default();
        for i in 0..8 {
            media.tracks.push(super::super::Track {
                path: format!("C:\\demo\\t{i}.flac").into(),
                title: format!("T{i}"),
                artist: "A".into(),
                album: "B".into(),
                duration: 180.0,
            });
        }
        media.queue = (0..8).collect();
        media.current = 0;
        media.mode = PlayMode::Shuffle;
        media.shuffle_seed = 42;

        // 连续指定「下一首播放」5、3，随机模式下仍严格按指定顺序先播 3 再播 5。
        media.play_next(5);
        media.play_next(3);
        assert_eq!(media.destination(1, false), Some(3));
        media.current = 3;
        assert_eq!(media.destination(1, true), Some(5));
        media.current = 5;
        // 手动插播队列消费完毕后恢复随机切歌，且不会重复选中当前曲。
        let next = media.destination(1, false).unwrap();
        assert_ne!(next, 5);

        // 随机起点应覆盖非 0 下标。
        let picks: HashSet<_> = (0..24).map(|_| media.random_index(8)).collect();
        assert!(picks.iter().any(|&i| i != 0));
    }
}
