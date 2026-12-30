// 共享 CSV 同时驱动无设备的时间轴规则测试与回环解码测试。
use crate::timeline::{End, Issue, SeekPoint, Timeline};
use std::time::Duration;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Case {
    pub id: &'static str,
    pub rate: u32,
    pub count: usize,
    pub frames: usize,
    pub tail: usize,
    pub estimate_ms: u64,
    pub known: bool,
    pub seek: Option<u64>,
    pub fault: &'static str,
    pub initial: u64,
    pub point: SeekPoint,
    pub duration: u64,
    pub position: u64,
    pub state: &'static str,
    pub stage: &'static str,
    pub reason: &'static str,
    pub delta: Option<i64>,
}

pub(crate) fn cases() -> impl Iterator<Item = Case> {
    include_str!("../tests/fixtures/timeline.csv")
        .lines()
        .skip(1)
        .map(|line| {
            let row: Vec<_> = line.split(',').collect();
            assert_eq!(row.len(), 18);
            Case {
                id: row[0],
                rate: row[1].parse().unwrap(),
                count: row[2].parse().unwrap(),
                frames: row[3].parse().unwrap(),
                tail: row[4].parse().unwrap(),
                estimate_ms: row[5].parse().unwrap(),
                known: match row[6] {
                    "first" => false,
                    "all" => true,
                    _ => panic!("{line}"),
                },
                seek: (row[7] != "-").then(|| row[7].parse().unwrap()),
                fault: row[8],
                initial: row[9].parse().unwrap(),
                point: SeekPoint {
                    index: row[10].parse().unwrap(),
                    skip_frames: row[11].parse().unwrap(),
                },
                duration: row[12].parse().unwrap(),
                position: row[13].parse().unwrap(),
                state: row[14],
                stage: row[15],
                reason: row[16],
                delta: (row[17] != "-").then(|| row[17].parse().unwrap()),
            }
        })
}

impl Case {
    pub fn part_frames(self, i: usize) -> usize {
        if i + 1 == self.count {
            self.tail
        } else {
            self.frames
        }
    }

    fn snapshot(self, measured: &[usize]) -> Timeline {
        Timeline::new(
            (0..self.count).map(|i| {
                if self.known || i == 0 || measured.contains(&i) {
                    Duration::from_secs_f64(self.part_frames(i) as f64 / self.rate as f64)
                } else {
                    Duration::from_millis(self.estimate_ms)
                }
            }),
            true,
        )
        .unwrap()
    }
}

#[test]
fn shared_timeline_vectors() {
    for case in cases() {
        let rate = case.rate.try_into().unwrap();
        let mut timeline = case.snapshot(&[]);
        assert_eq!(
            timeline.duration(rate).as_millis() as u64,
            case.initial,
            "{}",
            case.id
        );
        let target = Duration::from_millis(case.seek.unwrap_or_default());
        let mut measured = vec![timeline.locate(target, rate).index];
        timeline.refresh(case.snapshot(&measured)).unwrap();
        assert_eq!(timeline.locate(target, rate), case.point, "{}", case.id);
        let first = case.point.index;
        measured.extend(first..case.count);
        timeline.refresh(case.snapshot(&measured)).unwrap();
        let samples: usize = (first..case.count).map(|i| case.part_frames(i)).sum();
        let verify =
            |complete, n| timeline.verify(first, complete, rate, 1.try_into().unwrap(), n, 4096);
        if case.state == "ENDED" {
            assert_eq!((case.stage, case.reason), ("-", "-"));
            assert_eq!(
                timeline.duration(rate).as_millis() as u64,
                case.duration,
                "{}",
                case.id
            );
            assert_eq!(verify(true, samples as u64), Ok(End::Measured));
            assert_eq!(
                End::Measured.after_drain(false, case.position, case.initial),
                Ok(())
            );
        } else {
            assert_eq!(case.state, "FAILED");
            match case.fault {
                "FewerFrames" | "ExtraPacket" => {
                    let delta = case.delta.unwrap();
                    assert_eq!(
                        verify(true, (samples as i64 + delta) as u64),
                        Err(Issue::FrameMismatch(delta))
                    );
                }
                "Missing" | "Timeout" | "ShortRead" | "Clock" => {
                    assert_eq!(verify(false, samples as u64), Err(Issue::Incomplete));
                    assert_eq!(
                        End::Measured.after_drain(true, case.position, case.duration),
                        Err(Issue::ReadFailed)
                    );
                }
                "Manifest" => assert_eq!(
                    timeline.refresh(Timeline::new([Duration::from_secs(1); 2], false).unwrap()),
                    Err(Issue::InvalidManifest)
                ),
                "Init" | "Output" => assert_eq!(case.position, 0),
                _ => panic!("{}", case.id),
            }
        }
    }
}

#[test]
fn rejects_incomplete_or_misaligned_runs_and_keeps_estimate_guard() {
    let rate = 48000.try_into().unwrap();
    let stereo = 2.try_into().unwrap();
    let second = Duration::from_secs(1);
    assert!(Timeline::new([], true).is_err());
    assert!(Timeline::new([Duration::ZERO], true).is_err());
    assert!(Timeline::new([second; 4097], true).is_err());
    let mut timeline = Timeline::new([second], true).unwrap();
    assert!(timeline
        .refresh(Timeline::new([second; 2], true).unwrap())
        .is_err());
    assert_eq!(
        timeline.verify(0, false, rate, stereo, 96000, 2048),
        Err(Issue::Incomplete)
    );
    assert!(timeline.verify(0, true, rate, stereo, 96001, 2048).is_err());
    assert_eq!(
        timeline.verify(0, true, rate, stereo, 95998, 2048),
        Err(Issue::FrameMismatch(-1))
    );
    assert_eq!(
        End::Estimated.after_drain(false, 1000, 2501),
        Err(Issue::EarlyEnd)
    );
    assert_eq!(End::Estimated.after_drain(false, 1000, 2500), Ok(()));
    assert_eq!(End::Measured.after_drain(false, 0, 2500), Err(Issue::Empty));
}

#[test]
fn decimal_manifest_rounds_boundaries_to_source_frames() {
    // 三片合计比真实边界晚 1 ns，仍应从第 4 片首帧开始。
    let timeline = Timeline::new([Duration::from_nanos(1_002_666_667); 4], true).unwrap();
    let rate = 48_000.try_into().unwrap();
    assert_eq!(
        timeline.locate(Duration::from_millis(3008), rate),
        SeekPoint {
            index: 3,
            skip_frames: 0
        }
    );
    assert_eq!(
        timeline.locate(Duration::MAX, rate),
        SeekPoint {
            index: 3,
            skip_frames: 48128
        }
    );
    let estimated = Timeline::new([Duration::from_secs(1)], false).unwrap();
    assert_eq!(
        estimated.verify(0, true, rate, 1.try_into().unwrap(), 48000, 1024),
        Ok(End::Estimated)
    );
}

const SEED: &[u8] = include_bytes!("../tests/fixtures/silent.mp4");

fn synth_init(rate: u32) -> Vec<u8> {
    let mut init = SEED[..711].to_vec();
    for offset in [56, 272, 443, 481] {
        init[offset..offset + 4].copy_from_slice(&rate.to_be_bytes());
    }
    init
}

fn synth_fragment(index: usize, stride_packets: usize, packets: usize) -> Vec<u8> {
    let mut data = SEED[711..711 + 108 + 19 * packets].to_vec();
    data[20..24].copy_from_slice(&(index as u32 + 1).to_be_bytes());
    data[72..80].copy_from_slice(&((index * stride_packets * 4096) as u64).to_be_bytes());
    data[92..96].copy_from_slice(&(packets as u32).to_be_bytes());
    data[100..104].copy_from_slice(&((8 + 19 * packets) as u32).to_be_bytes());
    data
}

fn synth_single_sample_fragment(frames: u32) -> Vec<u8> {
    let mut data = Vec::with_capacity(76);
    for field in [
        64u32,
        u32::from_be_bytes(*b"moof"),
        56,
        u32::from_be_bytes(*b"traf"),
        24,
        u32::from_be_bytes(*b"tfhd"),
        0x020018,
        1,
        0,
        4,
        24,
        u32::from_be_bytes(*b"trun"),
        0x101,
        1,
        72,
        frames,
        12,
        u32::from_be_bytes(*b"mdat"),
        0,
    ] {
        data.extend_from_slice(&field.to_be_bytes());
    }
    data
}

#[test]
fn pure_fragment_clock_tolerance_and_hls_roundtrip() {
    use crate::failure::{classify_http_status, Reason, SegmentError, Stage};
    use crate::fragment_clock::FragmentClock;
    use std::io::Cursor;

    for (rate, pass_extra, fail_extra) in [(48_000u32, 240u32, 241u32), (44_100, 221, 222)] {
        let init = synth_init(rate);
        let clock = FragmentClock::read(&mut Cursor::new(&init), init.len() as u64).unwrap();
        assert_eq!(clock.scale(), rate);
        let ok_frag = synth_single_sample_fragment(rate + pass_extra);
        let measured = clock
            .measure(&mut Cursor::new(&ok_frag), ok_frag.len() as u64, 1.0)
            .unwrap();
        assert!((measured - (rate + pass_extra) as f64 / rate as f64).abs() < 1e-9);
        let bad_frag = synth_single_sample_fragment(rate + fail_extra);
        assert!(clock
            .measure(&mut Cursor::new(&bad_frag), bad_frag.len() as u64, 1.0)
            .is_none());
        let truncated = &ok_frag[..ok_frag.len() - 1];
        assert!(clock
            .measure(&mut Cursor::new(truncated), truncated.len() as u64, 1.0)
            .is_none());
        assert!(clock
            .measure(&mut Cursor::new(&ok_frag), ok_frag.len() as u64, f64::NAN)
            .is_none());
    }

    // 23 组 CSV 全量过纯核片时钟 + HLS 清单序列化/解析往返。
    for case in cases() {
        let init = synth_init(case.rate);
        let clock = FragmentClock::read(&mut Cursor::new(&init), init.len() as u64).unwrap();
        let initial: Vec<f64> = (0..case.count)
            .map(|i| {
                if case.known || i == 0 {
                    case.part_frames(i) as f64 / case.rate as f64
                } else {
                    case.estimate_ms as f64 / 1000.0
                }
            })
            .collect();
        let mut timeline = Timeline::from_seconds(initial, true).unwrap();
        let rate = case.rate.try_into().unwrap();
        let parsed = Timeline::parse_hls_playlist(&timeline.to_hls_playlist()).unwrap();
        assert_eq!(parsed.duration(rate).as_millis() as u64, case.initial, "{}", case.id);
        let stride = case.frames / 4096;
        let last = case.count - 1;
        let last_frag = synth_fragment(last, stride, case.tail / 4096);
        let measured = clock
            .measure(
                &mut Cursor::new(&last_frag),
                last_frag.len() as u64,
                timeline.part_seconds(last).unwrap(),
            )
            .unwrap();
        timeline.replace_part(last, measured).unwrap();
        let refreshed = Timeline::parse_hls_playlist(&timeline.to_hls_playlist()).unwrap();
        assert!(refreshed.remeasures());
        if case.fault == "ShortRead" {
            let short = &last_frag[..last_frag.len() - 1];
            assert!(clock
                .measure(&mut Cursor::new(short), short.len() as u64, case.estimate_ms as f64 / 1000.0)
                .is_none());
        }
        if case.fault == "FewerFrames" {
            let fewer = synth_fragment(last, stride, case.tail / 4096 - 1);
            assert!(clock
                .measure(&mut Cursor::new(&fewer), fewer.len() as u64, case.estimate_ms as f64 / 1000.0)
                .is_none());
        }
        if case.fault == "ExtraPacket" {
            let extra = synth_fragment(last, stride, case.tail / 4096 + 1);
            assert!(clock
                .measure(&mut Cursor::new(&extra), extra.len() as u64, case.estimate_ms as f64 / 1000.0)
                .is_none());
        }
    }

    assert_eq!(SegmentError::from_native_code("native-timeout"), SegmentError::Timeout);
    assert_eq!(SegmentError::from_native_code("native-queue-timeout"), SegmentError::Timeout);
    assert_eq!(SegmentError::from_native_code("other"), SegmentError::Fetch);
    assert_eq!(classify_http_status(502, Some("clock")), (Stage::Duration, Reason::ClockRejected));
    assert_eq!(classify_http_status(502, Some("timeout")), (Stage::Fetch, Reason::Timeout));
    assert_eq!(classify_http_status(502, Some("fetch")), (Stage::Fetch, Reason::Rejected));
    assert_eq!(classify_http_status(502, Some("noise")), (Stage::Fetch, Reason::Rejected));
    assert_eq!(classify_http_status(504, None), (Stage::Fetch, Reason::Timeout));
}
