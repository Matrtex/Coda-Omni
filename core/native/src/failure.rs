// 播放失败仅携带封闭枚举和数值，禁止把底层错误文本或音源标识带到宿主。
use super::{Controls, Player, FAILED};
use crate::timeline::{End, Issue};
use std::sync::atomic::Ordering::Acquire;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Init,
    Fetch,
    Duration,
    Decode,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Request,
    Timeout,
    Rejected,
    InvalidLength,
    ShortRead,
    InvalidManifest,
    ClockRejected,
    Open,
    Seek,
    Incomplete,
    FrameMismatch,
    Empty,
    EarlyEnd,
    Device,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub stage: Stage,
    pub segment: Option<usize>,
    pub reason: Reason,
    pub frame_delta: Option<i64>,
}

impl Controls {
    pub(crate) fn record_issue(&self, issue: Issue) {
        match issue {
            Issue::InvalidManifest => self.record(Stage::Duration, Reason::InvalidManifest, None),
            Issue::Incomplete => self.record(Stage::Decode, Reason::Incomplete, None),
            Issue::FrameMismatch(delta) => {
                self.record(Stage::Decode, Reason::FrameMismatch, Some(delta))
            }
            Issue::ReadFailed => self.record(Stage::Fetch, Reason::Request, None),
            Issue::Empty => self.record(Stage::Decode, Reason::Empty, None),
            Issue::EarlyEnd => self.record(Stage::Duration, Reason::EarlyEnd, None),
        }
    }

    pub(crate) fn check_end(&self, failed: bool) -> Result<(), ()> {
        let end = if self.measured_end.load(Acquire) {
            End::Measured
        } else {
            End::Estimated
        };
        if let Err(issue) = end.after_drain(failed, self.frames_ms(), self.duration_ms()) {
            self.record_issue(issue);
        }
        if self.failure.get().is_some() {
            Err(())
        } else {
            Ok(())
        }
    }

    pub(crate) fn record(&self, stage: Stage, reason: Reason, frame_delta: Option<i64>) {
        let _ = self.failure.set(Failure {
            stage,
            segment: self.part.load(Acquire).checked_sub(1),
            reason,
            frame_delta,
        });
    }
}

impl Player {
    pub fn failure(&self) -> Option<Failure> {
        if self.shared.state.load(Acquire) != FAILED {
            return None;
        }
        self.shared.failure.get().copied()
    }
}
