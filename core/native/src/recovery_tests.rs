// 用模拟后端与合成静音流确定性验证热插拔、默认设备切换、休眠卡死、暂停/停止意图及有界退避恢复。

use crate::audio::{render, Controls, Player, Snapshot, ENDED, FAILED, READY};
use crate::backend::{BackendError, OutputBackend, OutputFormat, OutputStream, StreamSignal};
use crate::playback::{play_with_backend, RecoveryConfig};
use rodio::Source;
use rtrb::Consumer;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

struct SilentSource {
    rate: u32,
    channels: u16,
    total_samples: usize,
    cursor: usize,
    seekable: bool,
}

impl SilentSource {
    fn new(rate: u32, channels: u16, duration_ms: u64, seekable: bool) -> Self {
        let frames = (rate as u64 * duration_ms / 1000) as usize;
        Self {
            rate,
            channels,
            total_samples: frames * channels as usize,
            cursor: 0,
            seekable,
        }
    }
}

impl Iterator for SilentSource {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        if self.cursor >= self.total_samples {
            return None;
        }
        self.cursor += 1;
        Some(0.)
    }
}

impl Source for SilentSource {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::new(self.channels).unwrap()
    }

    fn sample_rate(&self) -> rodio::SampleRate {
        rodio::SampleRate::new(self.rate).unwrap()
    }

    fn total_duration(&self) -> Option<Duration> {
        let frames = self.total_samples / self.channels as usize;
        Some(Duration::from_millis(
            frames as u64 * 1000 / self.rate as u64,
        ))
    }

    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        if !self.seekable {
            return Err(rodio::source::SeekError::NotSupported {
                underlying_source: "silent-non-seekable",
            });
        }
        let frames = (position.as_millis() as u64 * self.rate as u64 / 1000) as usize;
        self.cursor = (frames * self.channels as usize).min(self.total_samples);
        Ok(())
    }
}

fn fast_cfg() -> RecoveryConfig {
    RecoveryConfig {
        flush_timeout: Duration::from_millis(200),
        stall_timeout: Duration::from_millis(120),
        healthy_reset_after: Duration::from_millis(150),
        initial_settle: Duration::from_millis(15),
        max_backoff: Duration::from_millis(30),
        max_recovery_window: Duration::from_secs(2),
        max_recovery_attempts: 4,
        end_grace: Duration::from_millis(15),
    }
}

#[derive(Clone, Default)]
struct MockCounters {
    opens: Arc<AtomicUsize>,
    plays: Arc<AtomicUsize>,
    pauses: Arc<AtomicUsize>,
    formats: Arc<Mutex<Vec<OutputFormat>>>,
    signals: Arc<Mutex<Vec<Arc<StreamSignal>>>>,
    stall_next: Arc<AtomicBool>,
    flap_immediately: Arc<AtomicBool>,
}

struct MockStream {
    playing: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
    counters: MockCounters,
    signal: Arc<StreamSignal>,
}

impl OutputStream for MockStream {
    fn play(&self) -> Result<(), BackendError> {
        self.counters.plays.fetch_add(1, SeqCst);
        self.playing.store(true, SeqCst);
        if self.counters.flap_immediately.load(SeqCst) {
            self.signal.lost.store(true, SeqCst);
        }
        Ok(())
    }

    fn pause(&self) -> Result<(), BackendError> {
        self.counters.pauses.fetch_add(1, SeqCst);
        self.playing.store(false, SeqCst);
        Ok(())
    }
}

impl Drop for MockStream {
    fn drop(&mut self) {
        self.stop.store(true, SeqCst);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

struct MockBackend {
    probes: VecDeque<Result<OutputFormat, BackendError>>,
    default_format: OutputFormat,
    accelerated: bool,
    counters: MockCounters,
}

impl MockBackend {
    fn new(default_format: OutputFormat) -> Self {
        Self {
            probes: VecDeque::new(),
            default_format,
            accelerated: false,
            counters: MockCounters::default(),
        }
    }
}

impl OutputBackend for MockBackend {
    type Stream = MockStream;

    fn probe_format(&mut self) -> Result<OutputFormat, BackendError> {
        self.probes.pop_front().unwrap_or(Ok(self.default_format))
    }

    fn open(
        &mut self,
        format: OutputFormat,
        mut rx: Consumer<f32>,
        state: &Arc<Controls>,
        signal: &Arc<StreamSignal>,
    ) -> Result<Self::Stream, BackendError> {
        self.counters.opens.fetch_add(1, SeqCst);
        self.counters.formats.lock().unwrap().push(format);
        self.counters.signals.lock().unwrap().push(signal.clone());
        let playing = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let stalled = self.counters.stall_next.swap(false, SeqCst);
        let playing_bg = playing.clone();
        let stop_bg = stop.clone();
        let state_bg = state.clone();
        let accelerated = self.accelerated;
        let chunk_samples = if accelerated { 8192 } else { (format.sample_rate as usize / 100).max(1) } * format.channels;
        let worker = thread::spawn(move || {
            let mut local_reset_gen = 0u64;
            let mut scratch = vec![0f32; chunk_samples];
            while !stop_bg.load(SeqCst) {
                if !stalled && playing_bg.load(SeqCst) {
                    render(
                        &mut scratch,
                        format.channels,
                        &mut rx,
                        &state_bg,
                        &mut local_reset_gen,
                    );
                }
                thread::sleep(Duration::from_millis(if accelerated { 1 } else { 5 }));
            }
        });
        Ok(MockStream {
            playing,
            stop,
            worker: Some(worker),
            counters: self.counters.clone(),
            signal: signal.clone(),
        })
    }
}

fn spawn_mock(
    mut backend: MockBackend,
    source: SilentSource,
    cfg: RecoveryConfig,
) -> (Player, MockCounters, JoinHandle<Result<(), ()>>) {
    let player = Player {
        pending: None,
        shared: Arc::new(Controls::default()),
    };
    player.set_volume(0.);
    let state = player.shared.clone();
    let counters = backend.counters.clone();
    let handle = thread::spawn(move || {
        let res = play_with_backend(&mut backend, &state, Arc::default(), cfg, || Ok(source));
        if res.is_err() {
            state.finish_failed();
        }
        res
    });
    (player, counters, handle)
}

fn wait_for(player: &Player, cond: impl Fn(&Snapshot) -> bool) -> Snapshot {
    let deadline = Instant::now() + Duration::from_secs(4);
    loop {
        let snap = player.snapshot();
        if cond(&snap) {
            return snap;
        }
        assert!(Instant::now() < deadline, "timeout waiting for {snap:?}");
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn hotplug_recovery_preserves_progress_and_rebuilds_for_new_format() {
    let f48 = OutputFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let f44_mono = OutputFormat {
        sample_rate: 44_100,
        channels: 1,
    };
    let mut backend = MockBackend::new(f44_mono);
    backend.probes.push_back(Ok(f48));
    backend.probes.push_back(Err(BackendError::Recoverable));
    backend.probes.push_back(Err(BackendError::Recoverable));
    backend.probes.push_back(Ok(f44_mono));

    let (player, counters, worker) = spawn_mock(
        backend,
        SilentSource::new(48_000, 2, 1800, true),
        fast_cfg(),
    );
    let before = wait_for(&player, |s| s.state == READY && s.position_ms >= 150);
    counters.signals.lock().unwrap()[0].lost.store(true, SeqCst);

    let after = wait_for(&player, |s| {
        s.state == READY
            && counters.opens.load(SeqCst) == 2
            && s.position_ms > before.position_ms + 80
    });
    assert!(after.position_ms >= before.position_ms);
    assert_eq!(
        *counters.formats.lock().unwrap(),
        vec![f48, f44_mono],
        "应按新设备采样率与声道重建输出"
    );
    let end = wait_for(&player, |s| s.state == ENDED);
    assert!(end.position_ms >= 1700, "{end:?}");
    assert_eq!(worker.join().unwrap(), Ok(()));
}

#[test]
fn sleep_wake_silent_stall_triggers_reopen_and_finishes() {
    let fmt = OutputFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let backend = MockBackend::new(fmt);
    backend.counters.stall_next.store(true, SeqCst);

    let (player, counters, worker) =
        spawn_mock(backend, SilentSource::new(48_000, 2, 500, true), fast_cfg());
    wait_for(&player, |s| s.state == ENDED);
    assert_eq!(counters.opens.load(SeqCst), 2);
    assert_eq!(worker.join().unwrap(), Ok(()));
}

#[test]
fn paused_device_loss_never_autoplays_or_wakes_on_seek() {
    let f48 = OutputFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let f16 = OutputFormat {
        sample_rate: 16_000,
        channels: 1,
    };
    let mut backend = MockBackend::new(f16);
    backend.probes.push_back(Ok(f48));

    let (player, counters, worker) = spawn_mock(
        backend,
        SilentSource::new(48_000, 2, 2000, true),
        fast_cfg(),
    );
    wait_for(&player, |s| s.state == READY && s.position_ms >= 100);
    player.set_paused(true);
    thread::sleep(Duration::from_millis(60));
    let plays_when_paused = counters.plays.load(SeqCst);

    player.seek(900);
    thread::sleep(Duration::from_millis(80));
    assert_eq!(counters.plays.load(SeqCst), plays_when_paused);
    assert_eq!(player.snapshot().position_ms, 900);

    // 暂停期间设备失效：释放旧流，但不得在未恢复播放前打开或抢占新设备。
    counters.signals.lock().unwrap()[0].lost.store(true, SeqCst);
    thread::sleep(Duration::from_millis(120));
    assert_eq!(counters.opens.load(SeqCst), 1);
    assert_eq!(counters.plays.load(SeqCst), plays_when_paused);
    assert_eq!(player.snapshot().position_ms, 900);

    player.seek(1400);
    thread::sleep(Duration::from_millis(80));
    assert_eq!(counters.opens.load(SeqCst), 1);
    assert_eq!(player.snapshot().position_ms, 1400);

    player.set_paused(false);
    let resumed = wait_for(&player, |s| s.position_ms > 1450);
    assert_eq!(counters.opens.load(SeqCst), 2);
    assert_eq!(resumed.state, READY);
    wait_for(&player, |s| s.state == ENDED);
    assert_eq!(worker.join().unwrap(), Ok(()));
}

#[test]
fn stop_intent_cancels_recovery_backoff_promptly() {
    let fmt = OutputFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let mut backend = MockBackend::new(fmt);
    backend.probes.push_back(Ok(fmt));
    for _ in 0..8 {
        backend.probes.push_back(Err(BackendError::Recoverable));
    }
    let cfg = RecoveryConfig {
        initial_settle: Duration::from_secs(2),
        max_backoff: Duration::from_secs(2),
        ..fast_cfg()
    };
    let (player, counters, worker) =
        spawn_mock(backend, SilentSource::new(48_000, 2, 1500, true), cfg);
    wait_for(&player, |s| s.state == READY && s.position_ms >= 60);
    counters.signals.lock().unwrap()[0].lost.store(true, SeqCst);
    thread::sleep(Duration::from_millis(30));
    let started_drop = Instant::now();
    drop(player);
    assert_eq!(worker.join().unwrap(), Ok(()));
    assert!(started_drop.elapsed() < Duration::from_millis(250));
    assert_eq!(counters.opens.load(SeqCst), 1);
}

#[test]
fn permanent_device_loss_and_flapping_stop_without_infinite_loop() {
    let fmt = OutputFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let mut backend = MockBackend::new(fmt);
    backend.probes.push_back(Ok(fmt));
    for _ in 0..10 {
        backend.probes.push_back(Err(BackendError::Recoverable));
    }
    let (player, counters, worker) = spawn_mock(
        backend,
        SilentSource::new(48_000, 2, 1500, true),
        fast_cfg(),
    );
    wait_for(&player, |s| s.state == READY && s.position_ms >= 60);
    counters.signals.lock().unwrap()[0].lost.store(true, SeqCst);
    assert!(worker.join().unwrap().is_err());
    assert_eq!(player.snapshot().state, FAILED);
    assert_eq!(counters.opens.load(SeqCst), 1);

    let flap = MockBackend::new(fmt);
    flap.counters.flap_immediately.store(true, SeqCst);
    let (flap_player, flap_counters, flap_worker) =
        spawn_mock(flap, SilentSource::new(48_000, 2, 1500, true), fast_cfg());
    assert!(flap_worker.join().unwrap().is_err());
    assert_eq!(flap_player.snapshot().state, FAILED);
    assert!(flap_counters.opens.load(SeqCst) <= 6);
}

#[test]
fn fatal_error_fails_fast_without_retry() {
    let fmt = OutputFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let backend = MockBackend::new(fmt);
    let (player, counters, worker) = spawn_mock(
        backend,
        SilentSource::new(48_000, 2, 1500, true),
        fast_cfg(),
    );
    wait_for(&player, |s| s.state == READY && s.position_ms >= 40);
    counters.signals.lock().unwrap()[0]
        .fatal
        .store(true, SeqCst);
    assert!(worker.join().unwrap().is_err());
    assert_eq!(player.snapshot().state, FAILED);
    assert_eq!(counters.opens.load(SeqCst), 1);
}

#[test]
fn non_seekable_source_recovers_across_format_switch() {
    let f48 = OutputFormat {
        sample_rate: 48_000,
        channels: 2,
    };
    let f44 = OutputFormat {
        sample_rate: 44_100,
        channels: 1,
    };
    let mut backend = MockBackend::new(f44);
    backend.probes.push_back(Ok(f48));
    backend.probes.push_back(Ok(f44));

    let (player, counters, worker) = spawn_mock(
        backend,
        SilentSource::new(48_000, 2, 1500, false),
        fast_cfg(),
    );
    wait_for(&player, |s| s.state == READY && s.position_ms >= 100);
    counters.signals.lock().unwrap()[0].lost.store(true, SeqCst);
    wait_for(&player, |s| s.state == ENDED);
    assert_eq!(counters.opens.load(SeqCst), 2);
    assert_eq!(worker.join().unwrap(), Ok(()));
}

#[path = "stream_tests.rs"]
mod streams;
