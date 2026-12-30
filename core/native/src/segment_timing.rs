// 调试版单次分段播放的匿名耗时。设备回调仅写原子值，后台线程输出时间，不采集音频。
use std::{
    io::Write,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

static NEXT: Mutex<Option<Arc<Trace>>> = Mutex::new(None);

pub(crate) struct Trace {
    start: Instant,
    pub part: AtomicU64,
    pub decoded: AtomicU64,
    pub callback: AtomicU64,
    pub predicted: AtomicU64,
}

impl Trace {
    pub fn stamp(&self, field: &AtomicU64) {
        if field.load(Ordering::Relaxed) == 0 {
            let us = self.start.elapsed().as_micros().max(1) as u64;
            let _ = field.compare_exchange(0, us, Ordering::Release, Ordering::Relaxed);
        }
    }

    pub fn submitted(&self, delay: Duration) {
        if self.callback.load(Ordering::Relaxed) != 0 {
            return;
        }
        self.stamp(&self.callback);
        self.predicted.store(
            self.callback.load(Ordering::Acquire) + delay.as_micros() as u64,
            Ordering::Release,
        );
    }
}

pub(crate) fn take() -> Option<Arc<Trace>> {
    NEXT.lock().ok()?.take()
}

pub fn begin() {
    let start = Instant::now();
    if std::env::var_os("CODA_SEGMENT_TIMING").as_deref() != Some(std::ffi::OsStr::new("1")) {
        return;
    }
    let Some(dir) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let trace = Arc::new(Trace {
        start,
        part: 0.into(),
        decoded: 0.into(),
        callback: 0.into(),
        predicted: 0.into(),
    });
    if let Ok(mut slot) = NEXT.lock() {
        *slot = Some(trace.clone());
    }
    let _ = std::thread::Builder::new().name("coda-timing".into()).spawn(move || {
        let mut values = [0u64; 4];
        for _ in 0..3000 {
            if Arc::strong_count(&trace) == 1 { break; }
            values = [&trace.part, &trace.decoded, &trace.callback, &trace.predicted].map(|v| v.load(Ordering::Acquire));
            if values[3] > 0 { break; }
            std::thread::sleep(Duration::from_millis(20));
        }
        if values[3] == 0 { return; }
        let file = std::path::PathBuf::from(dir).join("coda-segment-timing.log");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
            let [part, decoded, cb, estimated] = values;
            let _ = writeln!(f, "us request=0 part={part} decoded={decoded} callback={cb} predicted={estimated}");
        }
    });
}
