// 通过宿主安全文件门禁复用 core/native 纯片时钟与时间轴契约，不重复实现盒解析和清单格式。
use coda_native::{fragment_clock::FragmentClock, timeline::Timeline as CoreTimeline};
use std::path::Path;

#[derive(Clone, Copy)]
pub(super) struct Clock(FragmentClock);

impl Clock {
    pub(super) fn read(path: &Path) -> Option<Self> {
        let mut file = crate::runtime::owned_dir::open_plain(path, false, false)?;
        let len = file.metadata().ok()?.len();
        FragmentClock::read(&mut file, len).map(Self)
    }

    pub(super) fn measure(&self, path: &Path, estimate: f64) -> Option<f64> {
        let mut file = crate::runtime::owned_dir::open_plain(path, false, false)?;
        let len = file.metadata().ok()?.len();
        self.0.measure(&mut file, len, estimate)
    }
}

pub(super) struct Timeline {
    pub clock: Option<Clock>,
    pub inner: CoreTimeline,
}

impl Timeline {
    pub(super) fn new(clock: Option<Clock>, durations: Vec<f64>) -> Option<Self> {
        Some(Self {
            inner: CoreTimeline::from_seconds(durations, clock.is_some()).ok()?,
            clock,
        })
    }

    pub(super) fn part_seconds(&self, index: usize) -> Option<f64> {
        self.inner.part_seconds(index)
    }

    pub(super) fn replace_part(&mut self, index: usize, seconds: f64) -> bool {
        self.inner.replace_part(index, seconds).is_ok()
    }

    pub(super) fn playlist(&self) -> String {
        self.inner.to_hls_playlist()
    }
}
