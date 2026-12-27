// 随机模式用稳定曲目 ID 保存当前项两侧的导航路径，首次回退沿可见队列逆序查找。

use super::{Media, PlayMode};
use std::collections::{HashSet, VecDeque};

const MAX_SHUFFLE_HISTORY: usize = 200;

#[derive(Clone, Copy, Debug)]
struct Visit {
    id: usize,
    heard: bool,
}

#[derive(Default, Debug)]
pub(super) struct ShuffleHistory {
    back: VecDeque<Visit>,
    forward: VecDeque<Visit>,
    confirmed: Option<usize>,
    failed: HashSet<usize>,
}

impl ShuffleHistory {
    #[cfg(test)]
    pub(super) fn failures(&self) -> &HashSet<usize> {
        &self.failed
    }

    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(super) fn remove(&mut self, id: usize) {
        self.retain(|x| *x != id);
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&usize) -> bool) {
        self.back.retain(|v| keep(&v.id));
        self.forward.retain(|v| keep(&v.id));
        self.failed.retain(&mut keep);
        self.confirmed = self.confirmed.filter(keep);
    }

    pub(super) fn confirm(&mut self, id: usize) {
        self.failed.remove(&id);
        self.confirmed = Some(id);
    }

    fn push(path: &mut VecDeque<Visit>, visit: Visit, other_len: usize) {
        if let Some(last) = path.back_mut().filter(|last| last.id == visit.id) {
            last.heard |= visit.heard;
        } else {
            path.push_back(visit);
        }
        // 当前项也占一个位置，回退到历史起点后继续回退时淘汰最远的前进项。
        if path.len() + other_len >= MAX_SHUFFLE_HISTORY {
            path.pop_front();
        }
    }

    /// 新点播、插播或随机抽取会分叉。只记已起播的来源，首次切歌保留可撤回的起点。
    pub(super) fn branch(&mut self, current: usize, stepping: bool) {
        // 未起播的项只用于撤回连续按键，用户重新点播后不能冒充听过的歌曲。
        self.back.retain(|visit| visit.heard);
        let anchor = stepping && self.back.is_empty() && self.forward.is_empty();
        let heard = self.confirmed == Some(current);
        if (heard || anchor) && !self.failed.contains(&current) {
            Self::push(&mut self.back, Visit { id: current, heard }, 0);
        }
        self.confirmed = None;
        self.forward.clear();
    }
}

impl Media {
    pub(super) fn shuffle_failed(&mut self) {
        if self.mode == PlayMode::Shuffle {
            self.shuffle.remove(self.current);
            self.shuffle.failed.insert(self.current);
        }
    }

    fn shuffle_candidate(&self, id: usize) -> bool {
        id != self.current && !self.shuffle.failed.contains(&id) && self.available(id)
    }

    pub(super) fn has_shuffle_target(&self) -> bool {
        self.queue.iter().any(|&id| self.shuffle_candidate(id))
    }

    fn random_other(&mut self) -> Option<usize> {
        // 常规队列沿用原来的单次抽取。遇到失效项才按可播曲目数重新取样，避免反复重抽。
        if self.queue.len() > 1 && self.shuffle.failed.is_empty() {
            let at = self.queue.iter().position(|&id| id == self.current)?;
            let other = self.random_index(self.queue.len() - 1);
            let id = self.queue[other + usize::from(other >= at)];
            if self.shuffle_candidate(id) {
                return Some(id);
            }
        }
        let count = self
            .queue
            .iter()
            .filter(|&&id| self.shuffle_candidate(id))
            .count();
        if count == 0 {
            return None;
        }
        let rank = self.random_index(count);
        self.queue
            .iter()
            .copied()
            .filter(|&id| self.shuffle_candidate(id))
            .nth(rank)
    }

    pub(super) fn shuffle_destination(&mut self, previous: bool) -> Option<usize> {
        // 队列删除和音源撤销会同步清理两侧路径，重排只改变无历史时的回退顺序。
        let mut target = None;
        while let Some(visit) = if previous {
            self.shuffle.back.pop_back()
        } else {
            self.shuffle.forward.pop_back()
        } {
            if self.shuffle_candidate(visit.id) && self.queue.contains(&visit.id) {
                target = Some(visit);
                break;
            }
        }
        if previous && target.is_none() {
            let at = self.queue.iter().position(|&id| id == self.current)?;
            target = self.queue[..at]
                .iter()
                .rev()
                .chain(self.queue[at + 1..].iter().rev())
                .copied()
                .find(|&id| self.shuffle_candidate(id))
                .map(|id| Visit { id, heard: false });
        }
        if let Some(target) = target {
            let history = &mut self.shuffle;
            let current = Visit {
                id: self.current,
                heard: history.confirmed == Some(self.current),
            };
            history.confirmed = target.heard.then_some(target.id);
            if !history.failed.contains(&self.current) {
                let (path, other) = if previous {
                    (&mut history.forward, &history.back)
                } else {
                    (&mut history.back, &history.forward)
                };
                ShuffleHistory::push(path, current, other.len());
            }
            return Some(target.id);
        }
        if !previous {
            if let Some(id) = self.random_other() {
                self.shuffle.branch(self.current, true);
                return Some(id);
            }
        }
        (!self.shuffle.failed.contains(&self.current) && self.available(self.current))
            .then_some(self.current)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Media, PlayMode, Track};

    fn media_with_tracks(n: usize) -> Media {
        let mut m = Media::default();
        for i in 0..n {
            m.prepare_stream(
                &format!("4:demo:{i}"),
                Track {
                    path: Default::default(),
                    title: format!("S{i}"),
                    artist: "Artist".into(),
                    album: "Album".into(),
                    duration: 180.0,
                },
            );
        }
        m.queue = (0..n).collect();
        m.current = 0;
        m.mode = PlayMode::Shuffle;
        m.shuffle_seed = 99;
        m
    }

    #[test]
    fn shuffle_queue_edits_preserve_ids_and_replacement_discards_both_directions() {
        let mut m = media_with_tracks(8);
        let ids = [4, 6, 3, 0, 1, 7, 5, 2];
        for id in [4, 1, 3] {
            m.play_list(&ids, id);
            m.remember();
        }
        m.move_queue(0, 7);
        m.remove_queue(1);
        assert!(m.step(-1));
        assert_eq!(m.current, 4);
        m.remove_queue(3);
        assert!(m.shuffle.forward.is_empty());
        m.play_next(2);
        m.play_next(2);
        assert!(m.step(1));
        assert_eq!(m.current, 2);
        assert_eq!(m.queue.iter().filter(|&&id| id == 2).count(), 1);
        m.remember();
        m.play(5);
        m.remember();
        m.step(-1);
        assert_eq!(m.current, 2);
        m.play_list(&[5, 4, 6, 2, 2, usize::MAX], 2);
        assert_eq!(m.queue, [5, 4, 6, 2]);
        assert!(m.shuffle.back.is_empty() && m.shuffle.forward.is_empty());
        m.step(-1);
        assert_eq!(m.current, 6);
        m.step(1);
        assert_eq!(m.current, 2);
    }

    #[test]
    fn shuffle_no_random_draw_when_retracing_and_no_phantom_unready_visits() {
        let mut m = media_with_tracks(9);
        m.remember();
        m.step(1);
        let skipped = m.current;
        m.step(1);
        let target = m.current;
        assert_ne!(target, skipped);
        assert_ne!(target, 0);
        m.remember();
        let seed = m.shuffle_seed;
        for _ in 0..32 {
            m.step(-1);
            assert_eq!(m.current, 0);
            m.step(1);
            assert_eq!(m.current, target);
            assert_eq!(m.shuffle_seed, seed);
        }
        m.remember();
        m.step(1);
        assert_ne!(m.shuffle_seed, seed);
        assert_ne!(m.current, target);
    }

    #[test]
    fn shuffle_mode_cycle_keeps_manual_steps_and_automatic_boundaries_distinct() {
        let mut m = media_with_tracks(5);
        m.remember();
        m.play(4);
        m.remember();
        m.step(-1);
        assert_eq!(m.current, 0);
        m.cycle_mode();
        assert_eq!(m.mode, PlayMode::RepeatOne);
        assert_eq!(m.destination(1, true), Some(0));
        m.step(-1);
        assert_eq!(m.current, 4);
        m.cycle_mode();
        assert_eq!(m.mode, PlayMode::Sequence);
        assert_eq!(m.destination(1, true), None);
        assert!(!m.step(1));
        m.cycle_mode();
        assert_eq!(m.mode, PlayMode::RepeatAll);
        assert_eq!(m.destination(1, true), Some(0));
        m.cycle_mode();
        assert_eq!(m.mode, PlayMode::Shuffle);
        m.step(-1);
        assert_eq!(m.current, 3);
        m.step(1);
        assert_eq!(m.current, 4);
    }

    #[test]
    fn shuffle_empty_single_failed_and_removed_sources_are_safe() {
        let mut m = media_with_tracks(4);
        m.clear_queue();
        assert!(!m.step(-1) && !m.step(1));
        m.play_list(&[2, 2], 2);
        m.seek(42.);
        assert!(m.step(-1));
        assert_eq!((m.current, m.position), (2, 0.));
        m.play_list(&[3, 0, 1, 2], 2);
        m.play_next(1);
        m.invalidate_streams(&[1]);
        assert!(m.play_next_queue.is_empty());
        m.tracks[0].path.clear();
        m.streams.remove(&0);
        m.step(-1);
        assert_eq!(m.current, 3);
        m.stream_failed("不可播");
        m.step(1);
        assert_eq!(m.current, 2);
        m.stream_failed("不可播");
        assert!(!m.has_next_track() && !m.step(-1) && !m.step(1));
        m.play(3);
        m.remember();
        assert!(!m.shuffle.failed.contains(&3));
    }

    #[test]
    fn shuffle_prev_follows_real_history_and_next_walks_forward_before_random() {
        let mut m = media_with_tracks(10);
        m.remember();
        // 连续随机下一首 3 次：0 -> a -> b -> c
        let a = m.destination(1, false).unwrap();
        assert_ne!(a, 0);
        m.current = a;
        m.remember();
        let b = m.destination(1, false).unwrap();
        assert_ne!(b, a);
        m.current = b;
        m.remember();
        let c = m.destination(1, false).unwrap();
        assert_ne!(c, b);
        m.current = c;
        m.remember();

        // 连续上一首必须严格按 c -> b -> a -> 0 原路回溯，绝不随机。
        assert_eq!(m.destination(-1, false), Some(b));
        m.current = b;
        assert_eq!(m.destination(-1, false), Some(a));
        m.current = a;
        assert_eq!(m.destination(-1, false), Some(0));
        m.current = 0;
        // 历史耗尽后继续回退，首曲回到末曲，再前进仍能回到原起点。
        m.position = 42.0;
        m.step(-1);
        assert_eq!(m.current, 9);
        assert_eq!(m.position, 0.0);
        assert_eq!(m.destination(1, false), Some(0));
        m.current = 0;

        // 从历史起点按下一首，必须先沿历史 0 -> a -> b -> c 顺序前进，到达末尾后才抽新随机曲。
        assert_eq!(m.destination(1, false), Some(a));
        m.current = a;
        assert_eq!(m.destination(1, false), Some(b));
        m.current = b;
        assert_eq!(m.destination(1, false), Some(c));
        m.current = c;
        m.remember();
        let d = m.destination(1, false).unwrap();
        assert_ne!(d, c);
        m.current = d;
        assert_eq!(m.destination(-1, false), Some(c));
    }

    #[test]
    fn shuffle_history_respects_play_next_priority_and_200_entry_bound() {
        let mut m = media_with_tracks(12);
        m.remember();
        let a = m.destination(1, false).unwrap();
        m.current = a;
        m.remember();
        let b = m.destination(1, false).unwrap();
        m.current = b;
        m.remember();
        assert_eq!(m.destination(-1, false), Some(a));
        m.current = a;
        m.remember();
        // 回溯期间插入「下一首播放」7，应优先播 7 并记录进历史栈。
        m.play_next(7);
        assert_eq!(m.destination(1, false), Some(7));
        m.current = 7;
        assert_eq!(m.destination(-1, false), Some(a));
        m.current = a;

        // 超过 200 次随机切歌后历史栈严格保持 <= 200 条不无限增长。
        for _ in 0..260 {
            let next = m.destination(1, false).unwrap();
            m.current = next;
            m.remember();
        }
        assert_eq!(m.shuffle.back.len() + 1, super::MAX_SHUFFLE_HISTORY);
        for _ in 0..260 {
            m.current = m.destination(-1, false).unwrap();
        }
        assert_eq!(m.shuffle.forward.len() + 1, super::MAX_SHUFFLE_HISTORY);
    }
}
