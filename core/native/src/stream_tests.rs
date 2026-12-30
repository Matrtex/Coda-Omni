// 用自制明文单声道 ALAC 静音片验证回环取片、定位与实际输出终态。
use super::*;
use crate::audio::{Failure, Reason, Stage};
use crate::segments::Segmented;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
};

// FFmpeg anullsrc 48 kHz，单片 16 个 4096 帧包，empty_moov + default_base_moof + skip_trailer。
const SEED: &[u8] = include_bytes!("../tests/fixtures/silent.mp4");

fn fragment(index: usize, stride: usize, packets: usize) -> Vec<u8> {
    let mut data = SEED[711..108 + 711 + 19 * packets].to_vec();
    data[20..24].copy_from_slice(&(index as u32 + 1).to_be_bytes());
    data[72..80].copy_from_slice(&((index * stride * 4096) as u64).to_be_bytes());
    data[92..96].copy_from_slice(&(packets as u32).to_be_bytes());
    data[100..104].copy_from_slice(&((8 + 19 * packets) as u32).to_be_bytes());
    data
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fault {
    None,
    Missing,
    Timeout,
    Clock,
    ShortRead,
    FewerFrames,
    ExtraPacket,
    Init,
    Manifest,
    Output,
}

#[derive(Clone, Copy)]
struct Case {
    rate: u32,
    count: usize,
    packets: usize,
    estimate: f64,
    tail: usize,
    known: bool,
    fault: Fault,
}

const SHORT: Case = Case {
    rate: 48000,
    count: 2,
    packets: 12,
    estimate: 1.02,
    tail: 12,
    known: false,
    fault: Fault::None,
};

fn serve(case: Case) -> (String, JoinHandle<Vec<usize>>) {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8",
        server.local_addr().unwrap()
    );
    let peer = thread::spawn(move || {
        let mut fetched = vec![0];
        for conn in server.incoming() {
            let mut socket = conn.unwrap();
            let mut request = String::new();
            BufReader::new(&socket).read_line(&mut request).unwrap();
            if request.starts_with("DELETE ") {
                let _ = socket.write_all(b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n");
                break;
            }
            let name = request
                .split_whitespace()
                .nth(1)
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap();
            let mut missing = 0;
            let data = match name {
                "init.mp4" if case.fault == Fault::Init => Vec::new(),
                "index.m3u8" => {
                    let mut list = String::from("#EXTM3U\n#CODA-REMEASURE:1\n");
                    if case.fault == Fault::Manifest && fetched.len() > 1 {
                        list = String::from("#EXTM3U\n");
                    }
                    for i in 0..case.count {
                        let packets = if i + 1 == case.count {
                            case.tail
                        } else {
                            case.packets
                        };
                        let t = if case.known || fetched.contains(&i) {
                            (packets * 4096) as f64 / case.rate as f64
                        } else {
                            case.estimate
                        };
                        list.push_str(&format!("#EXTINF:{t:.9},\nseg/{i}.m4s\n"));
                    }
                    list.push_str("#EXT-X-ENDLIST\n");
                    list.into_bytes()
                }
                "init.mp4" => {
                    let mut init = SEED[..711].to_vec();
                    for offset in [56, 272, 443, 481] {
                        init[offset..offset + 4].copy_from_slice(&case.rate.to_be_bytes());
                    }
                    init
                }
                _ => {
                    let i = name.trim_end_matches(".m4s").parse::<usize>().unwrap();
                    fetched.push(i);
                    let mut packets = case.packets;
                    if i + 1 == case.count {
                        packets = case.tail;
                        match case.fault {
                            Fault::Missing | Fault::Clock | Fault::Timeout => {
                                let header = match case.fault {
                                    Fault::Clock => "clock",
                                    Fault::Timeout => "timeout",
                                    _ => "private-noise",
                                };
                                let _ = write!(socket, "HTTP/1.1 502 Bad Gateway\r\nx-coda-segment-error: {header}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                                continue;
                            }
                            Fault::ShortRead => missing = 1,
                            Fault::FewerFrames => packets -= 1,
                            Fault::ExtraPacket => packets += 1,
                            _ => {}
                        }
                    }
                    fragment(i, case.packets, packets)
                }
            };
            let _ = write!(
                socket,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                data.len()
            );
            let _ = socket.write_all(&data[..data.len() - missing]);
        }
        fetched.remove(0);
        fetched
    });
    (url, peer)
}

fn run(case: Case, seek: Option<u64>) -> (Snapshot, Option<Failure>, Vec<usize>) {
    let (url, peer) = serve(case);
    let player = Player::prepare(&url, 1.).unwrap();
    player.set_paused(seek.is_some());
    let state = player.shared.clone();
    let worker = thread::spawn(move || {
        let mut backend = MockBackend::new(OutputFormat {
            sample_rate: case.rate,
            channels: 1,
        });
        backend.accelerated = true;
        if case.fault == Fault::Output {
            backend.probes.push_back(Err(BackendError::Fatal));
        }
        let failed = Arc::default();
        if play_with_backend(
            &mut backend,
            &state,
            Arc::clone(&failed),
            RecoveryConfig::default(),
            || Segmented::open(&url, state.clone()),
        )
        .is_err()
        {
            state.finish_failed();
        }
    });
    if let Some(ms) = seek {
        let before = wait_for(&player, |s| s.state == READY);
        player.seek(ms);
        wait_for(&player, |_| {
            player.shared.pending_seek() == crate::audio::NO_SEEK || !player.shared.running()
        });
        let paused = player.snapshot();
        eprintln!("initial={before:?} request={ms} paused={paused:?}");
        player.set_paused(false);
        assert_eq!(paused.position_ms, ms.min(paused.duration_ms));
    }
    worker.join().unwrap();
    let end = player.snapshot();
    #[cfg(debug_assertions)]
    eprintln!("frames={}", player.shared.rendered_frames());
    let failure = player.failure();
    eprintln!("fault={:?} failure={failure:?}", case.fault);
    drop(player);
    let log = peer.join().unwrap();
    eprintln!("rate={} fetched={} end={end:?}", case.rate, log.len());
    (end, failure, log)
}

fn play(case: Case, seek: Option<u64>) -> Snapshot {
    let (end, failure, log) = run(case, seek);
    assert_eq!(failure, None);
    if seek.is_none() {
        assert_eq!(log, (0..case.count).collect::<Vec<_>>());
    }
    end
}

#[test]
fn long_stream_uses_measured_end() {
    let case = Case {
        rate: 48000,
        count: 331,
        packets: 16,
        estimate: 1.37,
        tail: 16,
        ..SHORT
    };
    let end = play(case, None);
    assert_eq!(
        (end.state, end.duration_ms, end.position_ms),
        (ENDED, 451925, 451925)
    );
}

#[test]
fn seek_past_old_estimate() {
    let end = play(SHORT, Some(2047));
    assert_eq!(
        (end.state, end.duration_ms, end.position_ms),
        (ENDED, 2048, 2048)
    );
}

#[test]
fn cold_tail_seek_and_known_boundaries() {
    for known in [false, true] {
        let case = Case {
            rate: 44100,
            estimate: 1.11,
            known,
            ..SHORT
        };
        let end = play(case, Some(2228));
        assert_eq!(
            (end.state, end.duration_ms, end.position_ms),
            (ENDED, 2229, 2229)
        );
        let end = play(SHORT, Some(5000));
        assert_eq!(
            (end.state, end.duration_ms, end.position_ms),
            (ENDED, 2048, 2048)
        );
    }
    let (end, _, log) = run(Case { count: 5, ..SHORT }, Some(4600));
    assert_eq!(log, [0, 4]);
    assert_eq!((end.state, end.duration_ms), (ENDED, 5108));
    let end = play(
        Case {
            tail: 1,
            estimate: 0.09,
            ..SHORT
        },
        None,
    );
    assert_eq!((end.state, end.duration_ms), (ENDED, 1109));
}

#[test]
fn errors_stay_failed_and_expose_only_closed_reasons() {
    for (fault, stage, reason) in [
        (Fault::Missing, Stage::Fetch, Reason::Rejected),
        (Fault::Timeout, Stage::Fetch, Reason::Timeout),
        (Fault::Clock, Stage::Duration, Reason::ClockRejected),
        (Fault::Manifest, Stage::Duration, Reason::InvalidManifest),
        (Fault::ShortRead, Stage::Fetch, Reason::ShortRead),
        (Fault::FewerFrames, Stage::Decode, Reason::FrameMismatch),
        (Fault::ExtraPacket, Stage::Decode, Reason::FrameMismatch),
        (Fault::Init, Stage::Init, Reason::InvalidLength),
        (Fault::Output, Stage::Output, Reason::Device),
    ] {
        let (end, fail, _) = run(Case { fault, ..SHORT }, None);
        assert_eq!(end.state, FAILED);
        let failure = fail.unwrap();
        assert_eq!((failure.stage, failure.reason), (stage, reason));
        if !matches!(fault, Fault::Init | Fault::Output) {
            assert_eq!(failure.segment, Some(1));
            assert!(end.position_ms >= 1024);
        }
        if fault == Fault::FewerFrames {
            assert_eq!(failure.frame_delta, Some(-4096));
        }
    }
}

#[test]
fn whole_track_keeps_duration_guard_and_seek_cap() {
    let player = Player {
        pending: None,
        shared: Arc::default(),
    };
    player.shared.set_duration_ms(3000);
    player.seek(5000);
    assert_eq!(player.snapshot().position_ms, 3000);
    player.shared.finish_seek(3000);
    player.shared.set_clock(48000, 48000, 0, false);
    assert!(player.shared.check_end(false).is_err());
    player.shared.finish_failed();
    assert_eq!(player.failure().unwrap().reason, Reason::EarlyEnd);
    let mut backend = MockBackend::new(OutputFormat {
        sample_rate: 48000,
        channels: 2,
    });
    backend.accelerated = true;
    let (whole, _, worker) =
        spawn_mock(backend, SilentSource::new(48000, 2, 1024, true), fast_cfg());
    worker.join().unwrap().unwrap();
    assert_eq!(whole.snapshot().state, ENDED);
    assert_eq!(whole.snapshot().position_ms, 1024);
}
