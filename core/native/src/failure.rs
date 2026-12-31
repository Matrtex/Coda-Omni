// 播放失败与分片拒绝仅携带封闭枚举和数值，供核心、Bridge 与各端宿主共享错误分类契约。
#[cfg(feature = "playback")]
use crate::audio::{Controls, Player, FAILED};
#[cfg(feature = "playback")]
use crate::timeline::End;
use crate::timeline::Issue;
#[cfg(feature = "playback")]
use std::sync::atomic::Ordering::Acquire;

pub const SEGMENT_ERROR_HEADER: &str = "x-coda-segment-error";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegmentError {
    Fetch,
    Timeout,
    Clock,
}

impl SegmentError {
    pub const fn header_value(self) -> &'static str {
        match self {
            Self::Fetch => "fetch",
            Self::Timeout => "timeout",
            Self::Clock => "clock",
        }
    }

    pub fn from_header(value: &str) -> Option<Self> {
        match value {
            "fetch" => Some(Self::Fetch),
            "timeout" => Some(Self::Timeout),
            "clock" => Some(Self::Clock),
            _ => None,
        }
    }

    pub fn from_native_code(code: &str) -> Self {
        match code {
            "native-timeout" | "native-queue-timeout" => Self::Timeout,
            _ => Self::Fetch,
        }
    }

    pub const fn to_stage_reason(self) -> (Stage, Reason) {
        match self {
            Self::Clock => (Stage::Duration, Reason::ClockRejected),
            Self::Timeout => (Stage::Fetch, Reason::Timeout),
            Self::Fetch => (Stage::Fetch, Reason::Rejected),
        }
    }
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Init = 0,
    Fetch = 1,
    Duration = 2,
    Decode = 3,
    Output = 4,
}

#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Request = 0,
    Timeout = 1,
    Rejected = 2,
    InvalidLength = 3,
    ShortRead = 4,
    InvalidManifest = 5,
    ClockRejected = 6,
    Open = 7,
    Seek = 8,
    Incomplete = 9,
    FrameMismatch = 10,
    Empty = 11,
    EarlyEnd = 12,
    Device = 13,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub stage: Stage,
    pub segment: Option<usize>,
    pub reason: Reason,
    pub frame_delta: Option<i64>,
}

pub fn classify_http_status(status: u16, header: Option<&str>) -> (Stage, Reason) {
    match (status, header.and_then(SegmentError::from_header)) {
        (502, Some(err)) => err.to_stage_reason(),
        (408 | 504, _) => (Stage::Fetch, Reason::Timeout),
        _ => (Stage::Fetch, Reason::Rejected),
    }
}

impl Issue {
    pub const fn to_stage_reason(self) -> (Stage, Reason, Option<i64>) {
        match self {
            Self::InvalidManifest => (Stage::Duration, Reason::InvalidManifest, None),
            Self::Incomplete => (Stage::Decode, Reason::Incomplete, None),
            Self::FrameMismatch(delta) => (Stage::Decode, Reason::FrameMismatch, Some(delta)),
            Self::ReadFailed => (Stage::Fetch, Reason::Request, None),
            Self::Empty => (Stage::Decode, Reason::Empty, None),
            Self::EarlyEnd => (Stage::Duration, Reason::EarlyEnd, None),
        }
    }
}

#[cfg(feature = "playback")]
impl Controls {
    pub(crate) fn record_issue(&self, issue: Issue) {
        let (stage, reason, delta) = issue.to_stage_reason();
        self.record(stage, reason, delta);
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

#[cfg(feature = "playback")]
impl Player {
    pub fn failure(&self) -> Option<Failure> {
        if self.shared.state.load(Acquire) != FAILED {
            return None;
        }
        self.shared.failure.get().copied()
    }
}
