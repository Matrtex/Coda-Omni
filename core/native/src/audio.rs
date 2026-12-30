// Symphonia 后台解码与 CPAL 原生输出控制句柄，设备回调无锁消费缓冲并保持无损时钟。

#[path = "failure.rs"]
mod failure;
pub use failure::{Failure, Reason, Stage};
use crate::backend::CpalBackend;
use crate::input;
use crate::playback::{play_with_backend, RecoveryConfig};
use cpal::{FromSample, SizedSample};
use rodio::Source;
use rtrb::Consumer;
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::atomic::{
    self, AtomicBool, AtomicU32, AtomicU64, AtomicUsize,
    Ordering::{AcqRel, Acquire, Relaxed, Release},
};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

pub(crate) const NO_SEEK: u64 = u64::MAX;
const MAX_CONCURRENT_WORKERS: usize = 12;
static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);
pub const OPENING: u32 = 0;
pub const READY: u32 = 1;
pub const ENDED: u32 = 2;
pub const FAILED: u32 = 3;

struct WorkerGuard;

impl WorkerGuard {
    fn try_acquire() -> Option<Self> {
        let mut cur = ACTIVE_WORKERS.load(Acquire);
        while cur < MAX_CONCURRENT_WORKERS {
            match ACTIVE_WORKERS.compare_exchange(cur, cur + 1, AcqRel, Acquire) {
                Ok(_) => return Some(Self),
                Err(actual) => cur = actual,
            }
        }
        None
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, AcqRel);
    }
}

pub(crate) struct Controls {
    pub(crate) stopped: Arc<AtomicBool>,
    #[cfg(debug_assertions)]
    pub(crate) trace: Option<Arc<crate::segments::timing::Trace>>,
    pub(crate) stream_url: Option<String>,
    pub(crate) failure: std::sync::OnceLock<Failure>,
    pub(crate) part: AtomicUsize,
    pub(crate) measured_end: AtomicBool,
    paused: AtomicBool,
    gain: AtomicU32,
    seek_ms: AtomicU64,
    resume_pos_ms: AtomicU64,
    // 奇数表示正在成对更新 rate 与 frames，snapshot 读到奇数时直接返回 resume_pos_ms。
    clock_gen: AtomicU64,
    frames: AtomicU64,
    rate: AtomicU32,
    duration_ms: AtomicU64,
    pub(crate) state: AtomicU32,
    callbacks: AtomicU64,
    reset_gen: AtomicU64,
    ack_reset_gen: AtomicU64,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            stopped: Arc::default(),
            #[cfg(debug_assertions)]
            trace: None,
            stream_url: None,
            failure: Default::default(),
            part: AtomicUsize::new(0),
            measured_end: AtomicBool::new(false),
            paused: AtomicBool::new(false),
            gain: AtomicU32::new(0),
            seek_ms: AtomicU64::new(NO_SEEK),
            resume_pos_ms: AtomicU64::new(NO_SEEK),
            clock_gen: AtomicU64::new(0),
            frames: AtomicU64::new(0),
            rate: AtomicU32::new(0),
            duration_ms: AtomicU64::new(0),
            state: AtomicU32::new(OPENING),
            callbacks: AtomicU64::new(0),
            reset_gen: AtomicU64::new(0),
            ack_reset_gen: AtomicU64::new(0),
        }
    }
}

impl Controls {
    pub(crate) fn running(&self) -> bool {
        !self.stopped.load(Acquire) && self.state.load(Acquire) < ENDED
    }

    pub(crate) fn is_paused(&self) -> bool {
        self.paused.load(Acquire)
    }

    pub(crate) fn pending_seek(&self) -> u64 {
        self.seek_ms.load(Acquire)
    }

    pub(crate) fn finish_seek(&self, target: u64) {
        let _ = self
            .seek_ms
            .compare_exchange(target, NO_SEEK, AcqRel, Acquire);
    }

    pub(crate) fn duration_ms(&self) -> u64 {
        self.duration_ms.load(Acquire)
    }

    pub(crate) fn set_duration_ms(&self, ms: u64) {
        self.duration_ms.store(ms, Release);
    }

    #[cfg(debug_assertions)]
    pub(crate) fn rendered_frames(&self) -> u64 { self.frames.load(Acquire) }

    pub(crate) fn callback_count(&self) -> u64 {
        self.callbacks.load(Relaxed)
    }

    pub(crate) fn resume_anchor_or_frames(&self) -> u64 {
        let anchor = self.resume_pos_ms.load(Acquire);
        if anchor != NO_SEEK {
            anchor
        } else {
            self.frames_ms()
        }
    }

    pub(crate) fn frames_ms(&self) -> u64 {
        loop {
            let g1 = self.clock_gen.load(Acquire);
            if g1 & 1 != 0 {
                let anchor = self.resume_pos_ms.load(Acquire);
                if anchor != NO_SEEK {
                    return anchor;
                }
                std::hint::spin_loop();
                continue;
            }
            let frames = self.frames.load(Acquire);
            let rate = self.rate.load(Acquire);
            atomic::fence(Acquire);
            let g2 = self.clock_gen.load(Acquire);
            if g1 == g2 {
                return frames.saturating_mul(1000) / rate.max(1) as u64;
            }
        }
    }

    pub(crate) fn position_ms(&self) -> u64 {
        if self.state.load(Acquire) == ENDED && self.measured_end.load(Acquire) {
            return self.duration_ms();
        }
        if self.state.load(Acquire) == FAILED {
            return self.frames_ms();
        }
        let target = self.seek_ms.load(Acquire);
        if target != NO_SEEK {
            // 仅暂时限制界面预览，保留原始定位意图直到目标片完成复测。
            if self.stream_url.is_some() && self.duration_ms() > 0 {
                return target.min(self.duration_ms());
            }
            return target;
        }
        let anchor = self.resume_pos_ms.load(Acquire);
        if anchor != NO_SEEK {
            return anchor;
        }
        self.frames_ms()
    }

    pub(crate) fn set_clock(&self, rate: u32, frames: u64, anchor_ms: u64, keep_anchor: bool) {
        self.resume_pos_ms.store(anchor_ms, Release);
        self.clock_gen.fetch_add(1, AcqRel);
        self.rate.store(rate, Release);
        self.frames.store(frames, Release);
        self.clock_gen.fetch_add(1, AcqRel);
        if !keep_anchor {
            self.resume_pos_ms.store(NO_SEEK, Release);
        }
    }

    pub(crate) fn begin_reset(&self) -> u64 {
        self.reset_gen.fetch_add(1, AcqRel) + 1
    }

    pub(crate) fn acked_reset(&self) -> u64 {
        self.ack_reset_gen.load(Acquire)
    }

    pub(crate) fn clear_reset(&self) {
        self.reset_gen.store(0, Release);
        self.ack_reset_gen.store(0, Release);
    }

    pub(crate) fn finish_ended(&self) {
        if !self.stopped.load(Acquire) {
            let _ = self.state.compare_exchange(READY, ENDED, AcqRel, Acquire);
        }
    }

    pub(crate) fn finish_failed(&self) {
        self.record(Stage::Output, Reason::Device, None);
        if !self.stopped.load(Acquire)
            && self
                .state
                .compare_exchange(OPENING, FAILED, AcqRel, Acquire)
                .is_err()
        {
            let _ = self.state.compare_exchange(READY, FAILED, AcqRel, Acquire);
        }
    }
}

pub struct Player {
    pub(crate) pending: Option<Arc<str>>,
    pub(crate) shared: Arc<Controls>,
}

#[repr(C)]
#[derive(Debug, Default)]
pub struct Snapshot {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub state: u32,
}

impl Player {
    /// 首次在线解析期间并行初始化系统音频接口，不启动回调，不持有闲置声卡。
    pub fn prime_output() {
        static START: std::sync::Once = std::sync::Once::new();
        START.call_once(|| {
            let _ = thread::Builder::new().name("coda-output-probe".into()).spawn(|| {
                use crate::backend::OutputBackend;
                crate::rt::prefetch_rt_api();
                let _ = CpalBackend::new().probe_format();
            });
        });
    }

    pub fn open(source: &str, volume: f32) -> Option<Self> {
        let mut player = Self::prepare(source, volume)?;
        player.try_start().then_some(player)
    }

    /// 只校验音源并建立独立控制状态，允许宿主在等待线程名额时暂停、定位或取消。
    pub fn prepare(source: &str, volume: f32) -> Option<Self> {
        if !input::local_file(Path::new(source)) && !input::valid_ticket(source) && crate::segments::base(source).is_none() {
            return None;
        }
        let player = Self {
            pending: Some(Arc::from(source)),
            shared: Arc::new(Controls {
                #[cfg(debug_assertions)]
                trace: crate::segments::base(source).and_then(|_| crate::segments::timing::take()),
                stream_url: crate::segments::base(source).map(|_| source.to_owned()),
                ..Controls::default()
            }),
        };
        player.set_volume(volume);
        Some(player)
    }

    /// 返回 false 时尚未创建线程，调用方可在下一轮轮询重试。已启动的句柄不会重复提交。
    pub fn try_start(&mut self) -> bool {
        let Some(source) = self.pending.as_ref() else {
            return true;
        };
        let Some(guard) = WorkerGuard::try_acquire() else {
            return false;
        };
        let state = self.shared.clone();
        let source = source.clone();
        if thread::Builder::new()
            .name("coda-audio".into())
            .spawn(move || {
                let _guard = guard;
                crate::rt::promote_decode_thread();
                let result = std::panic::catch_unwind(|| play(&source, &state));
                if !matches!(result, Ok(Ok(()))) {
                    state.finish_failed();
                }
            })
            .is_err()
        {
            return false;
        }
        self.pending = None;
        true
    }

    pub fn set_volume(&self, value: f32) {
        if value.is_finite() {
            self.shared
                .gain
                .store(value.clamp(0., 1.).to_bits(), Relaxed);
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, Release);
    }

    pub fn seek(&self, ms: u64) {
        let duration = self.shared.duration_ms.load(Acquire);
        let target = if duration > 0 && self.shared.stream_url.is_none() {
            ms.min(duration)
        } else {
            ms.min(NO_SEEK - 1)
        };
        self.shared.seek_ms.store(target, Release);
    }

    pub fn snapshot(&self) -> Snapshot {
        let state = self.shared.state.load(Acquire);
        let position_ms = self.shared.position_ms();
        let duration_ms = self.shared.duration_ms.load(Acquire);
        Snapshot {
            position_ms,
            // 无索引的 AAC 可能只有估计时长，进度条不能短于已实际播放的内容。
            duration_ms: if duration_ms == 0 {
                0
            } else {
                duration_ms.max(position_ms)
            },
            state,
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // 不等网络或音频线程退出，已在读取的分段由超时收尾，设备回调立即静音。
        self.shared.stopped.store(true, Release);
        if let Some(url) = &self.shared.stream_url { crate::segments::release(url); }
    }
}

pub(crate) fn render<T: SizedSample + FromSample<f32>>(
    data: &mut [T],
    channels: usize,
    rx: &mut Consumer<f32>,
    state: &Controls,
    local_reset_gen: &mut u64,
) {
    state.callbacks.fetch_add(1, Relaxed);
    data.fill(T::EQUILIBRIUM);
    if channels == 0 {
        return;
    }
    let target_reset = state.reset_gen.load(Acquire);
    if target_reset != *local_reset_gen {
        if let Ok(chunk) = rx.read_chunk(rx.slots()) {
            chunk.commit_all();
        }
        *local_reset_gen = target_reset;
        state.ack_reset_gen.store(target_reset, Release);
        return;
    }
    if !state.running() || state.paused.load(Acquire) || state.seek_ms.load(Acquire) != NO_SEEK {
        return;
    }
    let available = rx.slots().min(data.len()) / channels * channels;
    if available == 0 {
        return;
    }
    let gain = f32::from_bits(state.gain.load(Relaxed));
    if let Ok(chunk) = rx.read_chunk(available) {
        let (first, second) = chunk.as_slices();
        for (output, value) in data.iter_mut().zip(first.iter().chain(second)) {
            let scaled = value * gain;
            // f32::NAN.clamp(-1., 1.) 仍返回 NaN，必须先过滤异常样本防止爆音或未定义行为。
            let safe = if scaled.is_finite() {
                scaled.clamp(-1., 1.)
            } else {
                0.
            };
            *output = T::from_sample(safe);
        }
        state
            .frames
            .fetch_add((available / channels) as u64, Release);
        chunk.commit_all();
    }
}

// Vorbis 首包可能只含预热数据。把零长度跨度交给解码器继续读，避免重采样器提前判为结束。
pub(crate) struct DecodedPcm<S>(pub(crate) S);

impl<S: Source> Iterator for DecodedPcm<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        self.0.next()
    }
}

impl<S: Source> Source for DecodedPcm<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.0.current_span_len().filter(|&len| len > 0)
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.0.channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.0.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.0.total_duration()
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        self.0.try_seek(position)
    }
}

// 单线程共享解码器仅由解码控制线程持有，切换设备采样率或声道数时重建重采样器。
pub(crate) struct SharedDecoder<S>(pub(crate) Rc<RefCell<S>>);

impl<S: Source> Iterator for SharedDecoder<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        self.0.borrow_mut().next()
    }
}

impl<S: Source> Source for SharedDecoder<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.0.borrow().current_span_len()
    }

    fn channels(&self) -> rodio::ChannelCount {
        self.0.borrow().channels()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        self.0.borrow().sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.0.borrow().total_duration()
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        self.0.borrow_mut().try_seek(position)
    }
}

fn play(source: &str, state: &Arc<Controls>) -> Result<(), ()> {
    let mut backend = CpalBackend::new();
    let failed = Arc::new(AtomicBool::default());
    if state.stream_url.is_some() {
        return play_with_backend(&mut backend, state, failed.clone(), RecoveryConfig::default(), || {
            crate::segments::Segmented::open(source, state.clone())
        });
    }
    play_with_backend(
        &mut backend,
        state,
        failed.clone(),
        RecoveryConfig::default(),
        || input::decoder(source, failed, state.stopped.clone()),
    )
}
