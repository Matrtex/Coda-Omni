// 隔离的静音设备回归，逐步检查随机导航路径、线程耗尽与真实解码失败。
use super::{wait, Duration, Fixture, Media, PathBuf};
use coda_native::audio::Player;
use std::thread::sleep;

fn loaded(dir: &Fixture) -> Media {
    let samples = std::env::var_os("CODA_SILENT_QA").map(PathBuf::from);
    let mut m = Media::default();
    m.import(
        (1..=6)
            .map(|i| match &samples {
                Some(root) => root.join(format!("QA-{i:03}.wav")),
                None => dir.wav_seconds(&format!("QA-{i:03}"), 12),
            })
            .collect(),
    );
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.queue, [0, 1, 2, 3, 4, 5]);
    m.set_volume(0.);
    m.toggle_shuffle();
    m
}

fn check(m: &Media, expected: usize) {
    assert_eq!(m.current, expected);
    assert!(m.shuffle.failures().is_empty() && m.terminal_failure.is_none());
}

#[test]
#[ignore = "需要音频设备，串行运行"]
fn burst_round_trips() {
    let dir = Fixture::new();
    for gap in [0, 10, 40] {
        for start in 0..6 {
            let mut m = loaded(&dir);
            m.play(start);
            wait(&mut m, |m| m.started);
            for (step, delta) in [-1, -1, 1, 1].into_iter().cycle().take(24).enumerate() {
                assert!(m.step(delta));
                if gap > 0 {
                    sleep(Duration::from_millis(gap));
                    m.poll();
                }
                check(&m, (start + [5, 4, 5, 6][step % 4]) % 6);
                assert!(m.playing);
            }
            m.toggle();
            m.seek(1.);
            sleep(Duration::from_millis(120));
            m.poll();
            check(&m, start);
            assert!(!m.playing && (m.position - 1.).abs() < 0.1);
            m.toggle();
            wait(&mut m, |m| m.started && m.position > 1.1);
            for (delta, id) in [(-1, (start + 5) % 6), (1, start)] {
                assert!(m.step(delta));
                wait(&mut m, |m| m.started && m.position > 0.1);
                check(&m, id);
            }
            eprintln!(
                "gap={gap}ms start={} steps=24 paused+resumed slow-back-forward={} failures=0",
                start + 1,
                m.current + 1
            );
        }
    }
}

#[test]
#[ignore = "需要独占进程内解码名额，串行运行"]
fn burst_exhaustion() {
    let dir = Fixture::new();
    let mut m = loaded(&dir);
    let path = m.tracks[0].path.to_str().unwrap().to_owned();
    let held: Vec<_> = (0..12)
        .map(|_| {
            let mut p = Player::prepare(&path, 0.).unwrap();
            p.set_paused(true);
            let until = std::time::Instant::now() + Duration::from_secs(3);
            while !p.try_start() {
                assert!(std::time::Instant::now() < until);
                sleep(Duration::from_millis(5));
            }
            p
        })
        .collect();
    assert!(Player::open(&path, 0.).is_none());
    m.play(0);
    for delta in [-1, -1, 1, 1] {
        assert!(m.step(delta));
    }
    check(&m, 0);
    assert!(m.playing && !m.started && m.history.is_empty());
    m.seek(1.);
    wait(&mut m, |m| !m.playing);
    check(&m, 0);
    assert!(m.player.is_none() && m.status.contains("资源忙") && m.position == 1.);
    eprintln!("12 slots held, timeout retained selection and seek, failures=0");
    m.toggle();
    m.toggle();
    assert!(!m.playing);
    drop(held);
    for _ in 0..60 {
        m.poll();
        sleep(Duration::from_millis(5));
    }
    assert!(!m.playing && m.history.is_empty());
    m.toggle();
    wait(&mut m, |m| m.started && m.position > 1.1);
    check(&m, 0);
    assert_eq!(m.history, [0]);
    assert!(m.step(-1));
    check(&m, 5);
    assert!(m.step(1));
    check(&m, 0);
}

#[test]
#[ignore = "需要原生音频与 Windows 媒体引擎"]
fn burst_bad_track() {
    let dir = Fixture::new();
    let mut m = Media::default();
    let bad = dir.wav("bad");
    m.import(vec![bad.clone(), dir.wav("good"), dir.wav("last")]);
    wait(&mut m, |m| !m.importing);
    let id = m.tracks.iter().position(|t| t.path == bad).unwrap();
    std::fs::write(&bad, b"corrupt PCM").unwrap();
    m.set_volume(0.);
    m.toggle_shuffle();
    m.play(id);
    wait(&mut m, |m| m.terminal_failure.is_some());
    assert_eq!(m.take_terminal_failure().unwrap().0, id);
    assert!(m.shuffle.failures().contains(&id));
    assert!(m.step(-1));
    wait(&mut m, |m| m.started);
    assert_ne!(m.current, id);
    assert!(m.step(1));
    assert_ne!(m.current, id);
    dir.wav("bad");
    m.play(id);
    wait(&mut m, |m| m.started);
    check(&m, id);
    eprintln!("corrupt WAV excluded, repaired WAV explicitly retried and confirmed");
}
