// 用临时生成的 PCM 样本验证真实解码和可选设备回归，不依赖用户媒体或在线插件。

use crate::{audio::Player, input};
use rodio::Source;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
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
    let mut samples = input::decoder(file.0.to_str().unwrap(), Arc::default(), Arc::default()).unwrap();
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
#[ignore = "需要可用的默认输出设备，测试全程静音"]
fn device_pause_seek_resume_and_end() {
    let file = TestWave::new("device");
    let player = Player::open(file.0.to_str().unwrap(), 0.).unwrap();
    let wait_until = |ready: fn(&crate::audio::Snapshot) -> bool| {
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
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    wait_until(|s| s.state == 1 && s.position_ms >= 50 && s.duration_ms == 3000);
    player.set_paused(true);
    std::thread::sleep(Duration::from_millis(80));
    let paused_at = player.snapshot().position_ms;
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(player.snapshot().position_ms, paused_at);
    player.seek(2400);
    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(player.snapshot().position_ms, 2400);
    player.set_paused(false);
    wait_until(|s| s.position_ms > 2400 && s.state == 1);
    wait_until(|s| s.state == 2);
    assert!(player.snapshot().position_ms.abs_diff(3000) < 50);
}
