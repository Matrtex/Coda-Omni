// 分段队列与紧急定位调度状态，遇原生槽位超时执行有界重试并保留紧急片优先级。
use super::failure;
use std::{collections::VecDeque, time::Instant};

pub(super) const MAX_QUEUE_TIMEOUT_RETRIES: u8 = 2;

pub(super) struct Queue {
    pub(super) ready: Vec<bool>,
    pub(super) urgent: VecDeque<usize>,
    pub(super) failed: Vec<Option<failure::Reject>>,
    pub(super) queue_timeouts: Vec<u8>,
    pub(super) touched: Instant,
    pub(super) bytes: u64,
}

impl Queue {
    pub(super) fn next_job(&mut self, next: &mut usize) -> Option<(usize, bool)> {
        while *next < self.ready.len() && (self.ready[*next] || self.failed[*next].is_some()) {
            *next += 1;
        }
        while let Some(i) = self.urgent.pop_front() {
            if i < self.ready.len() && !self.ready[i] && self.failed[i].is_none() {
                return Some((i, true));
            }
        }
        (*next < self.ready.len()).then_some((*next, false))
    }

    pub(super) fn schedule_queue_timeout_retry(&mut self, index: usize, was_urgent: bool) -> bool {
        if index >= self.ready.len() || self.ready[index] || self.failed[index].is_some() {
            return false;
        }
        let attempts = &mut self.queue_timeouts[index];
        if *attempts < MAX_QUEUE_TIMEOUT_RETRIES {
            *attempts += 1;
            if was_urgent && !self.urgent.contains(&index) {
                self.urgent.push_back(index);
            }
            true
        } else {
            false
        }
    }
}
