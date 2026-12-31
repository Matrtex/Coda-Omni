// 用自制明文单声道 ALAC 静音片验证回环取片、定位与实际输出终态。
use super::*;
use crate::audio::{Failure, Reason};
use crate::segments::Segmented;
use crate::timeline_tests::{cases, Case};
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
                "init.mp4" if case.fault == "Init" => Vec::new(),
                "index.m3u8" => {
                    let mut list = String::from("#EXTM3U\n#CODA-REMEASURE:1\n");
                    if case.fault == "Manifest" && fetched.len() > 1 {
                        list = String::from("#EXTM3U\n");
                    }
                    for i in 0..case.count {
                        let t = if case.known || fetched.contains(&i) {
                            case.part_frames(i) as f64 / case.rate as f64
                        } else {
                            case.estimate_ms as f64 / 1000.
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
                    let mut packets = case.frames / 4096;
                    if i + 1 == case.count {
                        packets = case.tail / 4096;
                        match case.fault {
                            "Missing" | "Clock" | "Timeout" => {
                                let header = match case.fault {
                                    "Clock" => "clock",
                                    "Timeout" => "timeout",
                                    _ => "private-noise",
                                };
                                let _ = write!(socket, "HTTP/1.1 502 Bad Gateway\r\nx-coda-segment-error: {header}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                                continue;
                            }
                            "ShortRead" => missing = 1,
                            "FewerFrames" => packets -= 1,
                            "ExtraPacket" => packets += 1,
                            _ => {}
                        }
                    }
                    fragment(i, case.frames / 4096, packets)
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

fn run(case: Case, output_rate: u32) -> (Snapshot, Option<Failure>, Vec<usize>) {
    let (url, peer) = serve(case);
    let player = Player::prepare(&url, 1.).unwrap();
    player.set_paused(case.seek.is_some());
    let state = player.shared.clone();
    let worker = thread::spawn(move || {
        let mut backend = MockBackend::new(OutputFormat {
            sample_rate: output_rate,
            channels: 1,
        });
        backend.accelerated = true;
        if case.fault == "Output" {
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
    if let Some(ms) = case.seek {
        let before = wait_for(&player, |s| s.state == READY);
        assert_eq!(before.duration_ms, case.initial);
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
    {
        let frames = player.shared.rendered_frames();
        eprintln!("frames={frames}");
        if case.state == "ENDED" && case.rate == output_rate {
            let suffix = (case.point.index..case.count)
                .map(|i| case.part_frames(i) as u64)
                .sum::<u64>();
            let anchor_ms = case.seek.unwrap_or_default().min(case.duration);
            let anchor = (anchor_ms * output_rate as u64).div_ceil(1000);
            assert_eq!(frames - anchor, suffix - case.point.skip_frames);
        }
    }
    let failure = player.failure();
    eprintln!("fault={:?} failure={failure:?}", case.fault);
    drop(player);
    let log = peer.join().unwrap();
    eprintln!("rate={} fetched={} end={end:?}", case.rate, log.len());
    (end, failure, log)
}

#[test]
fn shared_vectors_through_decoder_and_output() {
    for case in cases() {
        eprintln!("case={}", case.id);
        let (end, failure, log) = run(case, case.rate);
        assert_eq!(
            (end.duration_ms, end.position_ms),
            (case.duration, case.position),
            "{}",
            case.id
        );
        match case.state {
            "ENDED" => {
                assert_eq!(end.state, ENDED);
                assert_eq!(failure, None);
                if case.seek.is_none() {
                    assert_eq!(log, (0..case.count).collect::<Vec<_>>());
                } else {
                    assert_eq!(log[0], 0);
                    assert!(log[1..].ends_with(&(case.point.index..case.count).collect::<Vec<_>>()));
                    if case.id == "cold_far" {
                        assert_eq!(log, [0, 4]);
                    }
                    if case.id == "reselect" {
                        assert_eq!(log, [0, 1, 2]);
                    }
                }
            }
            "FAILED" => {
                assert_eq!(end.state, FAILED);
                let failure = failure.unwrap();
                assert_eq!(format!("{:?}", failure.stage), case.stage);
                assert_eq!(format!("{:?}", failure.reason), case.reason);
                assert_eq!(failure.frame_delta, case.delta);
                if !matches!(case.fault, "Init" | "Output") {
                    assert_eq!(failure.segment, Some(case.count - 1));
                }
            }
            _ => panic!("{}", case.id),
        }
    }
}

#[test]
fn resampling_does_not_change_source_frame_validation() {
    let case = cases().find(|c| c.id == "cold_44100").unwrap();
    let (end, failure, _) = run(case, 48_000);
    assert_eq!(failure, None);
    assert_eq!(
        (end.state, end.position_ms, end.duration_ms),
        (ENDED, case.position, case.duration)
    );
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
