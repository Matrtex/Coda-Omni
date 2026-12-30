// 用临时生成的静音 PCM 样本验证真实解码、实时回调约束与可选设备回归，不依赖用户媒体或在线插件。

use crate::audio::{render, Controls, DecodedPcm, Player, Snapshot, ENDED, READY};
use crate::backend::{classify_cpal_error, ErrorAction};
use crate::input;
use rodio::source::UniformSourceIterator;
use rodio::Source;
use rtrb::RingBuffer;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

struct TestWave(PathBuf);

impl TestWave {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("coda-音频-{}-{name}.wav", std::process::id()));
        let mut file = std::fs::File::create_new(&path).unwrap();
        const RATE: u32 = 44_100;
        const SIZE: u32 = RATE * 2 * 3;
        let mut bytes = Vec::with_capacity(SIZE as usize + 44);
        bytes.extend(b"RIFF");
        bytes.extend((SIZE + 36).to_le_bytes());
        bytes.extend(b"WAVEfmt ");
        bytes.extend(16u32.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(RATE.to_le_bytes());
        bytes.extend((RATE * 2).to_le_bytes());
        bytes.extend(2u16.to_le_bytes());
        bytes.extend(16u16.to_le_bytes());
        bytes.extend(b"data");
        bytes.extend(SIZE.to_le_bytes());
        for i in 0..SIZE / 2 {
            bytes.extend(if i < RATE { 8192i16 } else { 0i16 }.to_le_bytes());
        }
        file.write_all(&bytes).unwrap();
        Self(path)
    }
}

impl Drop for TestWave {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn decodes_and_seeks_local_pcm() {
    let file = TestWave::new("decode");
    let mut samples =
        input::decoder(file.0.to_str().unwrap(), Arc::default(), Arc::default()).unwrap();
    assert_eq!(samples.channels().get(), 1);
    assert_eq!(samples.sample_rate().get(), 44_100);
    assert_eq!(samples.total_duration(), Some(Duration::from_secs(3)));
    assert_eq!(samples.next(), Some(0.25));
    samples.try_seek(Duration::from_secs(2)).unwrap();
    assert_eq!(samples.next(), Some(0.));
    samples.try_seek(Duration::from_millis(20)).unwrap();
    assert_eq!(samples.next(), Some(0.25));
}

#[test]
fn rejects_invalid_ffi_inputs() {
    use crate::ffi::*;
    unsafe {
        assert!(coda_audio_open(std::ptr::null(), 10, 1.).is_null());
        assert!(coda_audio_open([0xffu8].as_ptr(), 1, 1.).is_null());
        assert!(coda_audio_open(b"foo".as_ptr(), 3, 1.).is_null());
        coda_audio_close(std::ptr::null_mut());
    }
}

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
fn render_only_counts_played_frames_clamps_nan_and_acks_reset() {
    let player = Player {
        pending: None,
        shared: Arc::new(Controls::default()),
    };
    let state = &player.shared;
    state.set_clock(1000, 0, u64::MAX, false);
    let mut local_reset_gen = 0u64;
    let (mut tx, mut rx) = RingBuffer::<f32>::new(8);
    tx.push_entire_slice(&[0.5, f32::NAN, f32::INFINITY, -0.2])
        .unwrap();
    player.set_volume(0.5);
    player.set_paused(true);
    let mut buf = [1f32; 6];
    render(&mut buf, 2, &mut rx, state, &mut local_reset_gen);
    assert_eq!(buf, [0.; 6]);
    assert_eq!(rx.slots(), 4);
    player.set_paused(false);
    render(&mut buf, 2, &mut rx, state, &mut local_reset_gen);
    assert_eq!(buf, [0.25, 0., 0., -0.1, 0., 0.]);
    assert_eq!(player.snapshot().position_ms, 2);
    tx.push_entire_slice(&[1., 1.]).unwrap();
    player.seek(99);
    let target_gen = state.begin_reset();
    render(&mut buf, 2, &mut rx, state, &mut local_reset_gen);
    assert_eq!(rx.slots(), 0);
    assert_eq!(state.acked_reset(), target_gen);
    assert_eq!(player.snapshot().position_ms, 99);
    assert_eq!(buf, [0.; 6]);
    render(&mut buf, 0, &mut rx, state, &mut local_reset_gen);
    assert_eq!(buf, [0.; 6]);
}

#[test]
fn ended_is_not_overwritten_by_late_device_error() {
    let state = Controls::default();
    state.state.store(READY, SeqCst);
    state.finish_ended();
    assert_eq!(state.state.load(SeqCst), ENDED);
    state.finish_failed();
    assert_eq!(state.state.load(SeqCst), ENDED);
    let stopped = Controls::default();
    stopped.stopped.store(true, SeqCst);
    stopped.finish_failed();
    assert_eq!(stopped.state.load(SeqCst), 0);
}

#[test]
fn classify_cpal_error_distinguishes_transient_recoverable_and_fatal() {
    use cpal::ErrorKind;
    assert_eq!(classify_cpal_error(ErrorKind::Xrun), ErrorAction::Ignore);
    assert_eq!(
        classify_cpal_error(ErrorKind::RealtimeDenied),
        ErrorAction::Ignore
    );
    assert_eq!(
        classify_cpal_error(ErrorKind::DeviceChanged),
        ErrorAction::Ignore
    );
    assert_eq!(
        classify_cpal_error(ErrorKind::StreamInvalidated),
        ErrorAction::Recoverable
    );
    assert_eq!(
        classify_cpal_error(ErrorKind::DeviceNotAvailable),
        ErrorAction::Recoverable
    );
    assert_eq!(
        classify_cpal_error(ErrorKind::HostUnavailable),
        ErrorAction::Recoverable
    );
    assert_eq!(
        classify_cpal_error(ErrorKind::DeviceBusy),
        ErrorAction::Recoverable
    );
    assert_eq!(
        classify_cpal_error(ErrorKind::PermissionDenied),
        ErrorAction::Fatal
    );
    assert_eq!(
        classify_cpal_error(ErrorKind::UnsupportedOperation),
        ErrorAction::Fatal
    );
}

#[cfg(target_os = "windows")]
#[test]
fn windows_rt_priority_guard_promotes_and_reverts_on_owner_thread() {
    crate::rt::prefetch_rt_api();
    thread::spawn(|| {
        let mut guard = crate::rt::RtPriorityGuard::new();
        guard.promote_once();
        assert!(guard.attempted());
        let _mmcss = guard.has_mmcss_handle();
        guard.promote_once();
        drop(guard);
    })
    .join()
    .unwrap();
}

#[test]
#[ignore = "需要可用的默认输出设备，测试全程静音"]
fn device_pause_seek_resume_and_end() {
    let file = TestWave::new("device");
    let player = Player::open(file.0.to_str().unwrap(), 0.).unwrap();
    let wait_until = |ready: fn(&Snapshot) -> bool| {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let current = player.snapshot();
            if ready(&current) {
                return;
            }
            assert!(
                current.state != 3 && Instant::now() < deadline,
                "{current:?}"
            );
            thread::sleep(Duration::from_millis(10));
        }
    };
    wait_until(|s| s.state == 1 && s.position_ms >= 50 && s.duration_ms == 3000);
    player.set_paused(true);
    thread::sleep(Duration::from_millis(80));
    let paused_at = player.snapshot().position_ms;
    thread::sleep(Duration::from_millis(100));
    assert_eq!(player.snapshot().position_ms, paused_at);
    player.seek(2400);
    thread::sleep(Duration::from_millis(120));
    assert_eq!(player.snapshot().position_ms, 2400);
    player.set_paused(false);
    wait_until(|s| s.position_ms > 2400 && s.state == 1);
    wait_until(|s| s.state == 2);
    assert!(player.snapshot().position_ms.abs_diff(3000) < 50);
}

#[test]
fn ffi_audio_failure_exports_closed_stage_reason_and_first_failure() {
    use crate::audio::{Reason, Stage, FAILED};
    use crate::ffi::{coda_audio_failure, FailureSnapshot};
    use std::sync::atomic::Ordering::Release;

    let url = "http://127.0.0.1:41234/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8";
    let player = Player::prepare(url, 0.).unwrap();
    assert_eq!(coda_audio_failure(&player), FailureSnapshot::default());

    player.shared.part.store(4, Release);
    player.shared.record(Stage::Decode, Reason::FrameMismatch, Some(-4096));
    // 后续再尝试写入其他阶段不得覆盖首个失败阶段。
    player.shared.record(Stage::Output, Reason::Device, None);
    player.shared.state.store(FAILED, Release);

    let snap = coda_audio_failure(&player);
    assert_eq!(
        snap,
        FailureSnapshot {
            has_failure: 1,
            stage: Stage::Decode as u32,
            reason: Reason::FrameMismatch as u32,
            has_segment: 1,
            segment: 3,
            has_frame_delta: 1,
            frame_delta: -4096,
        }
    );
}
