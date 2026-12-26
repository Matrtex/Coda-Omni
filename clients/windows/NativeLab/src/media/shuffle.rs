// 随机播放模式有界历史栈与游标：确保「上一首」严格回溯真实播放历史、「下一首」优先沿历史前进再随机。

const MAX_SHUFFLE_HISTORY: usize = 200;

#[derive(Default, Debug)]
pub(super) struct ShuffleHistory {
    entries: Vec<usize>,
    cursor: Option<usize>,
}

impl ShuffleHistory {
    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.cursor = None;
    }

    pub(super) fn remove(&mut self, id: usize) {
        self.retain(|x| *x != id);
    }

    pub(super) fn retain(&mut self, mut keep: impl FnMut(&usize) -> bool) {
        if self.entries.is_empty() {
            return;
        }
        let cur = self.cursor.unwrap_or(self.entries.len().saturating_sub(1));
        let mut new_cur: Option<usize> = None;
        let mut next = Vec::with_capacity(self.entries.len());
        for (idx, &id) in self.entries.iter().enumerate() {
            if keep(&id) {
                if idx <= cur {
                    new_cur = Some(next.len());
                }
                next.push(id);
            }
        }
        self.entries = next;
        self.cursor = if self.entries.is_empty() {
            None
        } else {
            Some(new_cur.unwrap_or(0))
        };
    }

    /// 若当前曲目尚未落在游标位置（例如刚切入随机模式或用户手动点播），将其锚定进历史栈。
    pub(super) fn record_visit(&mut self, id: usize) {
        if self.cursor.and_then(|c| self.entries.get(c)) == Some(&id) {
            return;
        }
        self.push_branch(id);
    }

    /// 确保当前曲目已锚定在游标处（用于随机切歌前初始化起点）。
    pub(super) fn ensure_current(&mut self, current: usize) {
        if self.entries.is_empty() {
            self.entries.push(current);
            self.cursor = Some(0);
        } else if self.cursor.and_then(|c| self.entries.get(c)) != Some(&current) {
            self.push_branch(current);
        }
    }

    /// 推入新曲目：若游标位于历史中部，则截断旧前向分支再压栈，并保持最大 200 条有界容量。
    pub(super) fn push_branch(&mut self, id: usize) {
        if let Some(c) = self.cursor {
            if c + 1 < self.entries.len() {
                self.entries.truncate(c + 1);
            }
        }
        if self.entries.last() != Some(&id) {
            self.entries.push(id);
        }
        if self.entries.len() > MAX_SHUFFLE_HISTORY {
            let drop_n = self.entries.len() - MAX_SHUFFLE_HISTORY;
            self.entries.drain(0..drop_n);
        }
        self.cursor = Some(self.entries.len() - 1);
    }

    /// 严格向后回溯真实播放历史（绝不随机抽取），若已到达历史起点则返回 None。
    pub(super) fn step_prev(&mut self, queue: &[usize], current: usize) -> Option<usize> {
        self.ensure_current(current);
        let mut idx = self.cursor?;
        while idx > 0 {
            idx -= 1;
            let cand = self.entries[idx];
            if cand != current && queue.contains(&cand) {
                self.cursor = Some(idx);
                return Some(cand);
            }
        }
        None
    }

    /// 若游标位于历史回溯态，优先沿真实历史向前步进；已达栈尾时返回 None 交由随机抽取。
    pub(super) fn step_next_from_history(
        &mut self,
        queue: &[usize],
        current: usize,
    ) -> Option<usize> {
        self.ensure_current(current);
        let mut idx = self.cursor?;
        while idx + 1 < self.entries.len() {
            idx += 1;
            let cand = self.entries[idx];
            if cand != current && queue.contains(&cand) {
                self.cursor = Some(idx);
                return Some(cand);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Media, PlayMode, Track};

    fn media_with_tracks(n: usize) -> Media {
        let mut m = Media::default();
        for i in 0..n {
            m.tracks.push(Track {
                path: format!("C:\\demo\\s{i}.flac").into(),
                title: format!("S{i}"),
                artist: "Artist".into(),
                album: "Album".into(),
                duration: 180.0,
            });
        }
        m.queue = (0..n).collect();
        m.current = 0;
        m.mode = PlayMode::Shuffle;
        m.shuffle_seed = 99;
        m
    }

    #[test]
    fn shuffle_prev_follows_real_history_and_next_walks_forward_before_random() {
        let mut m = media_with_tracks(10);
        // 连续随机下一首 3 次：0 -> a -> b -> c
        let a = m.destination(1, false).unwrap();
        assert_ne!(a, 0);
        m.current = a;
        let b = m.destination(1, false).unwrap();
        assert_ne!(b, a);
        m.current = b;
        let c = m.destination(1, false).unwrap();
        assert_ne!(c, b);
        m.current = c;

        // 连续上一首必须严格按 c -> b -> a -> 0 原路回溯，绝不随机。
        assert_eq!(m.destination(-1, false), Some(b));
        m.current = b;
        assert_eq!(m.destination(-1, false), Some(a));
        m.current = a;
        assert_eq!(m.destination(-1, false), Some(0));
        m.current = 0;
        // 到达历史起点后再按上一首，返回 None（由 step 归零重播当前曲，绝不随机跳转）。
        assert_eq!(m.destination(-1, false), None);
        m.position = 42.0;
        m.step(-1);
        assert_eq!(m.current, 0);
        assert_eq!(m.position, 0.0);

        // 从历史起点按下一首，必须先沿历史 0 -> a -> b -> c 顺序前进，到达末尾后才抽新随机曲。
        assert_eq!(m.destination(1, false), Some(a));
        m.current = a;
        assert_eq!(m.destination(1, false), Some(b));
        m.current = b;
        assert_eq!(m.destination(1, false), Some(c));
        m.current = c;
        let d = m.destination(1, false).unwrap();
        assert_ne!(d, c);
        m.current = d;
        assert_eq!(m.destination(-1, false), Some(c));
    }

    #[test]
    fn shuffle_history_respects_play_next_priority_and_200_entry_bound() {
        let mut m = media_with_tracks(12);
        let a = m.destination(1, false).unwrap();
        m.current = a;
        let b = m.destination(1, false).unwrap();
        m.current = b;
        assert_eq!(m.destination(-1, false), Some(a));
        m.current = a;
        // 回溯期间插入「下一首播放」7，应优先播 7 并记录进历史栈。
        m.play_next(7);
        assert_eq!(m.destination(1, false), Some(7));
        m.current = 7;
        assert_eq!(m.destination(-1, false), Some(a));

        // 超过 200 次随机切歌后历史栈严格保持 <= 200 条不无限增长。
        for _ in 0..260 {
            let next = m.destination(1, false).unwrap();
            m.current = next;
        }
        assert!(m.shuffle.entries.len() <= super::MAX_SHUFFLE_HISTORY);
    }
}
