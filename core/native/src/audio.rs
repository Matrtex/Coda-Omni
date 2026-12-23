// Symphonia 后台解码与 CPAL 原生输出，设备回调仅消费无锁缓冲区并累计实际输出帧数。

use crate::input;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use rodio::{source::UniformSourceIterator, Source};
use rtrb::{Consumer, Producer, RingBuffer};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const NO_SEEK: u64 = u64::MAX;
const MAX_CONCURRENT_WORKERS: usize = 6;
static ACTIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);
pub const OPENING: u32 = 0;
pub const READY: u32 = 1;
pub const ENDED: u32 = 2;
pub const FAILED: u32 = 3;

struct WorkerGuard;

impl WorkerGuard {
    fn try_acquire() -> Option<Self> {
        let mut cur = ACTIVE_WORKERS.load(SeqCst);
        while cur < MAX_CONCURRENT_WORKERS {
            match ACTIVE_WORKERS.compare_exchange(cur, cur + 1, SeqCst, SeqCst) {
                Ok(_) => return Some(Self),
                Err(actual) => cur = actual,
            }
        }
        None
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        ACTIVE_WORKERS.fetch_sub(1, SeqCst);
    }
}

#[derive(Default)]
struct Controls {
    stopped: Arc<AtomicBool>,
    paused: AtomicBool,
    flushing: AtomicBool,
    gain: AtomicU32,
    seek_ms: AtomicU64,
    frames: AtomicU64,
    rate: AtomicU32,
    duration_ms: AtomicU64,
    state: AtomicU32,
}

impl Controls {
    fn running(&self) -> bool {
        !self.stopped.load(SeqCst) && self.state.load(SeqCst) < ENDED
    }

    fn position_ms(&self) -> u64 {
        let target = self.seek_ms.load(SeqCst);
        if target != NO_SEEK {
            return target;
        }
        self.frames.load(SeqCst).saturating_mul(1000) / self.rate.load(SeqCst).max(1) as u64
    }
}

pub struct Player {
    shared: Arc<Controls>,
}

#[repr(C)]
#[derive(Debug, Default)]
pub struct Snapshot {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub state: u32,
}

impl Player {
    pub fn open(source: &str, volume: f32) -> Option<Self> {
        if !input::local_file(Path::new(source)) && !input::valid_ticket(source) {
            return None;
        }
        let guard = WorkerGuard::try_acquire()?;
        let player = Self {
            shared: Arc::new(Controls::default()),
        };
        player.shared.seek_ms.store(NO_SEEK, SeqCst);
        player.set_volume(volume);
        let state = player.shared.clone();
        let source = source.to_owned();
        thread::Builder::new()
            .name("coda-audio".into())
            .spawn(move || {
                let _guard = guard;
                let result = std::panic::catch_unwind(|| play(&source, &state));
                if !matches!(result, Ok(Ok(()))) && !state.stopped.load(SeqCst) {
                    state.state.store(FAILED, SeqCst);
                }
            })
            .ok()?;
        Some(player)
    }

    pub fn set_volume(&self, value: f32) {
        if value.is_finite() {
            self.shared
                .gain
                .store(value.clamp(0., 1.).to_bits(), SeqCst);
        }
    }

    pub fn set_paused(&self, paused: bool) {
        self.shared.paused.store(paused, SeqCst);
    }

    pub fn seek(&self, ms: u64) {
        let duration = self.shared.duration_ms.load(SeqCst);
        let target = if duration > 0 {
            ms.min(duration)
        } else {
            ms.min(NO_SEEK - 1)
        };
        self.shared.seek_ms.store(target, SeqCst);
    }

    pub fn snapshot(&self) -> Snapshot {
        let position_ms = self.shared.position_ms();
        let duration_ms = self.shared.duration_ms.load(SeqCst);
        Snapshot {
            position_ms,
            // 无索引的 AAC 可能只有估计时长，进度条不能短于已实际播放的内容。
            duration_ms: if duration_ms == 0 {
                0
            } else {
                duration_ms.max(position_ms)
            },
            state: self.shared.state.load(SeqCst),
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // 不等网络线程退出，已在读取的分段由超时收尾，设备回调立即静音。
        self.shared.stopped.store(true, SeqCst);
    }
}

fn render<T: SizedSample + FromSample<f32>>(
    data: &mut [T],
    channels: usize,
    rx: &mut Consumer<f32>,
    state: &Controls,
) {
    data.fill(T::EQUILIBRIUM);
    if state.flushing.load(SeqCst) {
        if let Ok(chunk) = rx.read_chunk(rx.slots()) {
            chunk.commit_all();
        }
        return;
    }
    if !state.running() || state.paused.load(SeqCst) || state.seek_ms.load(SeqCst) != NO_SEEK {
        return;
    }
    let available = rx.slots().min(data.len()) / channels * channels;
    if available == 0 {
        return;
    }
    let gain = f32::from_bits(state.gain.load(SeqCst));
    if let Ok(chunk) = rx.read_chunk(available) {
        let (first, second) = chunk.as_slices();
        for (output, value) in data.iter_mut().zip(first.iter().chain(second)) {
            *output = T::from_sample((value * gain).clamp(-1., 1.));
        }
        chunk.commit_all();
        state
            .frames
            .fetch_add((available / channels) as u64, SeqCst);
    }
}

fn output<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    mut rx: Consumer<f32>,
    shared: &Arc<Controls>,
) -> Result<Stream, ()> {
    let channels = config.channels as usize;
    let state = shared.clone();
    let errors = shared.clone();
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| render(data, channels, &mut rx, &state),
            move |err| {
                if !matches!(
                    err.kind(),
                    cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
                ) {
                    errors.state.store(FAILED, SeqCst);
                }
            },
            None,
        )
        .map_err(|_| ())
}

// Vorbis 首包可能只含预热数据。把零长度跨度交给解码器继续读，避免重采样器提前判为结束。
struct DecodedPcm<S>(S);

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

fn play(source: &str, state: &Arc<Controls>) -> Result<(), ()> {
    let device = cpal::default_host().default_output_device().ok_or(())?;
    let format = device.default_output_config().map_err(|_| ())?;
    let config = format.config();
    let rate = config.sample_rate;
    let channels = config.channels as usize;
    if !(8000..=768000).contains(&rate) || !(1..=32).contains(&channels) {
        return Err(());
    }
    let failed = Arc::new(AtomicBool::default());
    if !state.running() {
        return Ok(());
    }
    let decoder = input::decoder(source, failed.clone(), state.stopped.clone())?;
    if !state.running() {
        return Ok(());
    }
    let mut samples = UniformSourceIterator::new(
        DecodedPcm(decoder),
        config.channels.try_into().map_err(|_| ())?,
        rate.try_into().map_err(|_| ())?,
    );
    if !state.running() {
        return Ok(());
    }
    let total = samples.total_duration().unwrap_or_default().as_millis() as u64;
    state.duration_ms.store(total, SeqCst);
    state.rate.store(rate, SeqCst);
    let capacity = (rate as usize / 2) * channels;
    let (mut tx, rx) = RingBuffer::<f32>::new(capacity);
    let stream = match format.sample_format() {
        SampleFormat::F32 => output::<f32>(&device, config, rx, state),
        SampleFormat::I16 => output::<i16>(&device, config, rx, state),
        SampleFormat::I32 => output::<i32>(&device, config, rx, state),
        SampleFormat::I24 => output::<cpal::I24>(&device, config, rx, state),
        _ => Err(()),
    }?;
    if !state.running() {
        return Ok(());
    }
    stream.play().map_err(|_| ())?;
    state
        .state
        .compare_exchange(OPENING, READY, SeqCst, SeqCst)
        .map_err(|_| ())?;
    let mut block = Vec::with_capacity(channels * 1024);
    let mut exhausted = false;
    while state.running() {
        if state.seek_ms.load(SeqCst) != NO_SEEK {
            flush(&tx, capacity, state)?;
            let target = state.seek_ms.load(SeqCst);
            let requested = Duration::from_millis(target);
            // 若底层流格式不支持 seek（如无索引流切换音质），平滑放弃 seek 并继续播放，避免误触发 FAILED 反复重建系统播放器。
            if samples.try_seek(requested).is_ok() {
                state
                    .frames
                    .store(target.saturating_mul(rate as u64) / 1000, SeqCst);
                exhausted = false;
            }
            let _ = state
                .seek_ms
                .compare_exchange(target, NO_SEEK, SeqCst, SeqCst);
            state.flushing.store(false, SeqCst);
            continue;
        }
        if state.paused.load(SeqCst) {
            let suspended = stream.pause().is_ok();
            while state.running()
                && state.paused.load(SeqCst)
                && state.seek_ms.load(SeqCst) == NO_SEEK
            {
                thread::sleep(Duration::from_millis(25));
            }
            if suspended && state.running() {
                stream.play().map_err(|_| ())?;
            }
            continue;
        }
        if exhausted && tx.slots() == capacity {
            let position = state.position_ms();
            if failed.load(SeqCst)
                || position == 0
                || (total != 0 && position.saturating_add(1500) < total)
            {
                return Err(());
            }
            thread::sleep(Duration::from_millis(40));
            if state.seek_ms.load(SeqCst) == NO_SEEK {
                state.state.store(ENDED, SeqCst);
                return Ok(());
            }
            continue;
        }
        if exhausted || tx.slots() < block.capacity() {
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        block.clear();
        block.extend(samples.by_ref().take(channels * 1024));
        exhausted = block.len() < channels * 1024;
        block.truncate(block.len() / channels * channels);
        tx.push_entire_slice(&block).map_err(|_| ())?;
    }
    Ok(())
}

// 拖动时等设备确认旧样本已丢弃，避免上一段声音混入新位置。
fn flush(tx: &Producer<f32>, capacity: usize, state: &Controls) -> Result<(), ()> {
    state.flushing.store(true, SeqCst);
    let deadline = Instant::now() + Duration::from_secs(1);
    while tx.slots() != capacity {
        if !state.running() || Instant::now() >= deadline {
            return Err(());
        }
        thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_first_packet_is_not_end_of_track() {
        struct HeaderThenAudio(std::array::IntoIter<f32, 2>);

        impl Iterator for HeaderThenAudio {
            type Item = f32;
            fn next(&mut self) -> Option<f32> {
                self.0.next()
            }
        }

        impl Source for HeaderThenAudio {
            fn current_span_len(&self) -> Option<usize> {
                Some(0)
            }
            fn channels(&self) -> rodio::ChannelCount {
                rodio::ChannelCount::new(1).unwrap()
            }
            fn sample_rate(&self) -> rodio::SampleRate {
                rodio::SampleRate::new(48000).unwrap()
            }
            fn total_duration(&self) -> Option<Duration> {
                None
            }
        }

        let pcm = DecodedPcm(HeaderThenAudio([0.1, 0.2].into_iter()));
        let channels = pcm.channels();
        let rate = pcm.sample_rate();
        let uniform = UniformSourceIterator::new(pcm, channels, rate);
        assert_eq!(uniform.collect::<Vec<_>>(), [0.1, 0.2]);
    }

    #[test]
    fn render_only_counts_played_frames_and_flushes_on_seek() {
        let player = Player {
            shared: Arc::new(Controls::default()),
        };
        let state = &player.shared;
        state.rate.store(1000, SeqCst);
        state.seek_ms.store(NO_SEEK, SeqCst);
        let (mut tx, mut rx) = RingBuffer::<f32>::new(8);
        tx.push_entire_slice(&[0.5, -1., 0.1, -0.2]).unwrap();
        player.set_volume(0.5);
        player.set_paused(true);
        let mut buf = [1f32; 6];
        render(&mut buf, 2, &mut rx, state);
        assert_eq!(buf, [0.; 6]);
        assert_eq!(rx.slots(), 4);
        player.set_paused(false);
        render(&mut buf, 2, &mut rx, state);
        assert_eq!(buf, [0.25, -0.5, 0.05, -0.1, 0., 0.]);
        assert_eq!(player.snapshot().position_ms, 2);
        tx.push_entire_slice(&[1., 1.]).unwrap();
        player.seek(99);
        state.flushing.store(true, SeqCst);
        render(&mut buf, 2, &mut rx, state);
        assert_eq!(rx.slots(), 0);
        assert_eq!(player.snapshot().position_ms, 99);
        assert_eq!(buf, [0.; 6]);
    }
}
