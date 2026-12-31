// 路径逐级验证，拒绝伪造的分片名、相邻目录、符号链接及非连续清单。
use super::*;

#[test]
fn reject_escape_or_replaced_parts() {
    let temp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let folder = temp.join("demo");
    fs::create_dir_all(&folder).unwrap();
    let root = temp.canonicalize().unwrap();
    let seg = folder.join("seg_0.m4s");
    fs::write(folder.join("init.mp4"), b"head").unwrap();
    fs::write(&seg, b"audio").unwrap();
    let mut d = json!({"ok":true,"streamId":"demo","format":"fmp4-hls","mimeType":"audio/mp4",
    "totalDurationSec":12.5,"initPath":"demo/init.mp4","segments":[
        {"index":0,"durationSec":12.5,"ready":true,"path":"demo/seg_0.m4s"}
    ]});
    assert!(playlist(&d, &root, "demo").is_ok());
    for field in ["bitDepth", "bitrateKbps", "sampleRateHz", "isTrial"] {
        let mut bad = d.clone();
        bad[field] = json!("1");
        assert!(playlist(&bad, &root, "demo").is_err());
    }
    let mut drift = d.clone();
    drift["totalDurationSec"] = json!(12.5011);
    assert!(playlist(&drift, &root, "demo").is_err());
    d["segments"][0]["index"] = json!(1);
    assert!(playlist(&d, &root, "demo").is_err());
    for path in [
        "../demo/seg_0.m4s",
        "other/seg_0.m4s",
        "demo\\seg_0.m4s",
        "demo/seg_0.m4s:ads",
    ] {
        assert!(checked(&root, "demo", Some(0), Some(&json!(path))).is_err());
    }
    assert!(directory(&root, "..").is_err());
    fs::remove_file(&seg).unwrap();
    let source = folder.join("init.mp4");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&source, &seg).unwrap();
    #[cfg(windows)]
    if let Err(e) = std::os::windows::fs::symlink_file(&source, &seg) {
        // 普通 Windows 账户通常没有文件符号链接权限，改用无需提权的真实目录重解析点。
        assert_eq!(e.raw_os_error(), Some(1314));
        let link = temp.join("alias");
        fs::write(&seg, b"audio").unwrap();
        let status = std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command",
                "New-Item -ItemType Junction -Path $env:TEST_LINK -Target $env:TEST_TARGET -ErrorAction Stop | Out-Null"])
            .env("TEST_LINK", &link).env("TEST_TARGET", &folder).status().unwrap();
        assert!(status.success());
        assert!(checked(&root, "alias", Some(0), None).is_err());
        fs::remove_dir(link).unwrap();
        fs::remove_dir_all(temp).unwrap();
        return;
    }
    assert!(checked(&root, "demo", Some(0), None).is_err());
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn restart_keeps_live_and_unowned_streams() {
    use crate::http::media_blob::MediaBlobStore;
    let temp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    let store = MediaBlobStore::new(&temp).unwrap();
    let parent = store.stream_root().unwrap();
    let active = Workspace::new(parent.clone()).unwrap();
    let unknown = parent.join("a".repeat(32));
    let stale = parent.join("b".repeat(32));
    fs::create_dir(&unknown).unwrap();
    fs::create_dir(&stale).unwrap();
    fs::write(stale.join(".coda-owner"), "b".repeat(32)).unwrap();
    let work = store.native_work_dir("fixture").unwrap();
    let staged = store.native_staged_dir().unwrap();
    let unknown_file = staged.join("unmanaged.dll");
    fs::write(&unknown_file, b"keep").unwrap();
    let wrong = parent.join("c".repeat(32));
    fs::create_dir(&wrong).unwrap();
    fs::write(wrong.join(".coda-owner"), "d".repeat(32)).unwrap();
    let _other = MediaBlobStore::new(&temp).unwrap();
    assert!(wrong.exists() && unknown_file.exists() && work.path.exists());
    let path = work.path.clone();
    drop(store);
    assert!(path.exists());
    drop(work);
    assert!(!path.exists());
    assert!(active.path.exists() && unknown.exists() && !stale.exists());
    let path = active.path.clone();
    let reading = active.clone();
    drop(active);
    assert!(path.exists());
    drop(reading);
    assert!(!path.exists());
    fs::remove_dir_all(temp).unwrap();
}

#[test]
fn measured_parts_replace_estimates_without_accepting_damaged_tables() {
    let signal = include_bytes!("../../../../core/test/fixtures/segments.mp4");
    let tmp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&tmp).unwrap();
    let path = tmp.join("plain");
    fs::write(&path, &signal[..729]).unwrap();
    let clock = Clock::read(&path).unwrap();
    let mut part = signal[729..6932].to_vec();
    fs::write(&path, &part).unwrap();
    let value = clock.measure(&path, 1.0).unwrap();
    assert!((value - 48128.0 / 48000.).abs() < 1e-9);
    assert!(clock.measure(&path, 1.02).is_none());
    fs::write(&path, &part[..part.len() - 1]).unwrap();
    assert!(clock.measure(&path, 1.0).is_none());
    part[48..52].fill(0);
    fs::write(&path, &part).unwrap();
    assert!(clock.measure(&path, 1.0).is_none());
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn rounded_no_index_clock_corrects_seventeen_ms_even_out_of_order() {
    let signal = include_bytes!("../../../../core/test/fixtures/segments.mp4");
    let tmp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir(&tmp).unwrap();
    let path = tmp.join("plain");
    fs::write(&path, &signal[..729]).unwrap();
    let clock = Clock::read(&path).unwrap();
    let mut timeline = Timeline::new(
        Some(clock),
        vec![1.024, 1.02, 1.02, 1.02, 1.02, 1.02, 0.26],
    )
    .unwrap();
    let initial_sum: f64 = (0..7).map(|i| timeline.part_seconds(i).unwrap()).sum();
    assert!((initial_sum - 6.384).abs() < 1e-9);
    for i in [6, 3, 1, 5, 4, 2] {
        // 自制单样本表，尾片 12336 帧，其余每片 49152 帧。
        let frames: u32 = if i == 6 { 12336 } else { 49152 };
        let mut data = Vec::new();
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
        fs::write(&path, data).unwrap();
        let measured = clock.measure(&path, timeline.part_seconds(i).unwrap()).unwrap();
        assert!(timeline.replace_part(i, measured));
    }
    assert_eq!(
        timeline.playlist().matches("#EXTINF:1.024000000,").count(),
        6
    );
    let corrected_sum: f64 = (0..7).map(|i| timeline.part_seconds(i).unwrap()).sum();
    assert!((corrected_sum - 6.401).abs() < 1e-9);
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn segment_errors_only_expose_fixed_categories() {
    use coda_native::failure::{classify_http_status, Reason, SegmentError, Stage, SEGMENT_ERROR_HEADER};
    use failure::{validate, Reject};
    let timeline = Mutex::new(Timeline::new(None, vec![1.]).unwrap());
    for (code, expected, label, stage, mapped) in [
        ("native-timeout", Reject(SegmentError::Timeout), "timeout", Stage::Fetch, Reason::Timeout),
        ("invalid", Reject(SegmentError::Fetch), "fetch", Stage::Fetch, Reason::Rejected),
    ] {
        let reason = validate(Err((code, "private detail".into())), FilePath::new(""), "", 0, &timeline).unwrap_err();
        assert_eq!(reason, expected);
        let response = reason.into_response();
        assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        let header = response.headers()[SEGMENT_ERROR_HEADER].to_str().unwrap();
        assert_eq!(header, label);
        assert_eq!(classify_http_status(response.status().as_u16(), Some(header)), (stage, mapped));
    }
    let clock_resp = Reject(SegmentError::Clock).into_response();
    assert_eq!(clock_resp.status(), StatusCode::BAD_GATEWAY);
    let clock_header = clock_resp.headers()[SEGMENT_ERROR_HEADER].to_str().unwrap();
    assert_eq!(clock_header, "clock");
    assert_eq!(classify_http_status(502, Some(clock_header)), (Stage::Duration, Reason::ClockRejected));
}

const SHARED_CSV: &str = include_str!("../../../../core/native/tests/fixtures/timeline.csv");
const SHARED_SEED: &[u8] = include_bytes!("../../../../core/native/tests/fixtures/silent.mp4");

fn synth_init(rate: u32) -> Vec<u8> {
    let mut init = SHARED_SEED[..711].to_vec();
    for offset in [56, 272, 443, 481] {
        init[offset..offset + 4].copy_from_slice(&rate.to_be_bytes());
    }
    init
}

fn synth_fragment(index: usize, stride_packets: usize, packets: usize) -> Vec<u8> {
    let mut data = SHARED_SEED[711..711 + 108 + 19 * packets].to_vec();
    data[20..24].copy_from_slice(&(index as u32 + 1).to_be_bytes());
    data[72..80].copy_from_slice(&((index * stride_packets * 4096) as u64).to_be_bytes());
    data[92..96].copy_from_slice(&(packets as u32).to_be_bytes());
    data[100..104].copy_from_slice(&((8 + 19 * packets) as u32).to_be_bytes());
    data
}

#[test]
fn shared_23_csv_vectors_through_bridge_clock_and_error_contract() {
    use coda_native::failure::{classify_http_status, SegmentError, SEGMENT_ERROR_HEADER};
    use coda_native::timeline::{End, Issue, SeekPoint, Timeline as CoreTimeline, REMEASURE_TAG};
    use failure::{validate, Reject};

    let tmp = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
    fs::create_dir_all(&tmp).unwrap();
    let root = tmp.canonicalize().unwrap();

    // 44.1 / 48 kHz 精确公差边界（不得放宽坏片判定）。
    for (rate, pass_extra, fail_extra) in [(48_000u32, 240u32, 241u32), (44_100, 221, 222)] {
        let bound_dir = root.join(format!("tol_{rate}"));
        fs::create_dir_all(&bound_dir).unwrap();
        let init_path = bound_dir.join("init.mp4");
        fs::write(&init_path, synth_init(rate)).unwrap();
        let clock = Clock::read(&init_path).unwrap();
        let mk = |frames: u32| -> Vec<u8> {
            [
                64u32, u32::from_be_bytes(*b"moof"), 56, u32::from_be_bytes(*b"traf"),
                24, u32::from_be_bytes(*b"tfhd"), 0x020018, 1, 0, 4,
                24, u32::from_be_bytes(*b"trun"), 0x101, 1, 72, frames,
                12, u32::from_be_bytes(*b"mdat"), 0,
            ]
            .into_iter()
            .flat_map(u32::to_be_bytes)
            .collect()
        };
        let seg_path = bound_dir.join("seg_0.m4s");
        fs::write(&seg_path, mk(rate + pass_extra)).unwrap();
        assert!(clock.measure(&seg_path, 1.0).is_some());
        fs::write(&seg_path, mk(rate + fail_extra)).unwrap();
        assert!(clock.measure(&seg_path, 1.0).is_none());
    }

    let mut covered = 0usize;
    for line in SHARED_CSV.lines().skip(1) {
        let row: Vec<_> = line.split(',').collect();
        assert_eq!(row.len(), 18);
        let id = row[0];
        let rate_hz: u32 = row[1].parse().unwrap();
        let count: usize = row[2].parse().unwrap();
        let frames: usize = row[3].parse().unwrap();
        let tail: usize = row[4].parse().unwrap();
        let estimate_ms: u64 = row[5].parse().unwrap();
        let known = row[6] == "all";
        let seek_ms: Option<u64> = (row[7] != "-").then(|| row[7].parse().unwrap());
        let fault = row[8];
        let initial_ms: u64 = row[9].parse().unwrap();
        let exp_point = SeekPoint {
            index: row[10].parse().unwrap(),
            skip_frames: row[11].parse().unwrap(),
        };
        let exp_duration: u64 = row[12].parse().unwrap();
        let exp_stage = row[15];
        let exp_reason = row[16];
        let exp_delta: Option<i64> = (row[17] != "-").then(|| row[17].parse().unwrap());
        let rate = rate_hz.try_into().unwrap();
        let part_frames = |i: usize| if i + 1 == count { tail } else { frames };
        let stride = frames / 4096;

        let stream_id = format!("csv_{id}");
        let folder = root.join(&stream_id);
        fs::create_dir_all(&folder).unwrap();
        let init_path = folder.join("init.mp4");
        fs::write(&init_path, if fault == "Init" { Vec::new() } else { synth_init(rate_hz) }).unwrap();

        let mut segs = Vec::with_capacity(count);
        let mut total_sec = 0.0;
        for i in 0..count {
            let ready = known || i == 0;
            let dur = if ready {
                part_frames(i) as f64 / rate_hz as f64
            } else {
                estimate_ms as f64 / 1000.0
            };
            total_sec += dur;
            if ready {
                let data = synth_fragment(i, stride, part_frames(i) / 4096);
                fs::write(folder.join(format!("seg_{i}.m4s")), data).unwrap();
                segs.push(json!({
                    "index": i, "durationSec": dur, "ready": true,
                    "path": format!("{stream_id}/seg_{i}.m4s")
                }));
            } else {
                segs.push(json!({"index": i, "durationSec": dur, "ready": false}));
            }
        }
        let desc = json!({
            "ok": true, "streamId": stream_id, "format": "fmp4-hls", "mimeType": "audio/mp4",
            "totalDurationSec": total_sec, "initPath": format!("{stream_id}/init.mp4"),
            "segments": segs
        });

        if fault == "Init" {
            assert!(playlist(&desc, &root, &stream_id).is_err(), "{id}");
            covered += 1;
            continue;
        }
        let (tl, ready_flags) = playlist(&desc, &root, &stream_id).unwrap();
        let m3u8 = tl.playlist();
        assert!(m3u8.contains(REMEASURE_TAG), "{id}");
        let mut client_tl = CoreTimeline::parse_hls_playlist(&m3u8).unwrap();
        assert_eq!(client_tl.duration(rate).as_millis() as u64, initial_ms, "{id}");
        let shared_tl = Mutex::new(tl);
        let validate_ok_part = |idx: usize| {
            let data = synth_fragment(idx, stride, part_frames(idx) / 4096);
            let file_path = folder.join(format!("seg_{idx}.m4s"));
            fs::write(&file_path, &data).unwrap();
            let res = json!({
                "ok": true,
                "path": format!("{stream_id}/seg_{idx}.m4s"),
                "bytes": data.len() as u64
            });
            assert_eq!(
                validate(Ok(res), &root, &stream_id, idx, &shared_tl).unwrap(),
                data.len() as u64,
                "{id} part {idx}"
            );
        };

        if fault == "None" {
            let mut first = 0usize;
            if let Some(ms) = seek_ms {
                let target = Duration::from_millis(ms);
                let mut idx = client_tl.locate(target, rate).index;
                if !ready_flags[idx] {
                    validate_ok_part(idx);
                }
                let updated = CoreTimeline::parse_hls_playlist(&shared_tl.lock().unwrap().playlist()).unwrap();
                client_tl.refresh(updated).unwrap();
                let mut point = client_tl.locate(target, rate);
                if point.index != idx {
                    idx = point.index;
                    if !ready_flags[idx] {
                        validate_ok_part(idx);
                    }
                    let updated = CoreTimeline::parse_hls_playlist(&shared_tl.lock().unwrap().playlist()).unwrap();
                    client_tl.refresh(updated).unwrap();
                    point = client_tl.locate(target, rate);
                }
                assert_eq!(point, exp_point, "{id}");
                first = point.index;
            }
            for i in first..count {
                if !ready_flags[i] && Some(i) != seek_ms.map(|_| exp_point.index) {
                    validate_ok_part(i);
                }
            }
            let final_m3u8 = shared_tl.lock().unwrap().playlist();
            let updated = CoreTimeline::parse_hls_playlist(&final_m3u8).unwrap();
            client_tl.refresh(updated).unwrap();
            assert_eq!(client_tl.duration(rate).as_millis() as u64, exp_duration, "{id}");
            let suffix: u64 = (first..count).map(|i| part_frames(i) as u64).sum();
            assert_eq!(
                client_tl.verify(first, true, rate, 1.try_into().unwrap(), suffix, 4096),
                Ok(End::Measured),
                "{id}"
            );
        } else {
            let last = count - 1;
            let assert_reject = |err: Reject, expect_err: SegmentError| {
                assert_eq!(err, Reject(expect_err), "{id}");
                let resp = err.into_response();
                assert_eq!(resp.status(), StatusCode::BAD_GATEWAY, "{id}");
                let hdr = resp.headers()[SEGMENT_ERROR_HEADER].to_str().unwrap();
                assert_eq!(hdr, expect_err.header_value(), "{id}");
                classify_http_status(502, Some(hdr))
            };
            match fault {
                "Missing" => {
                    let err = validate(Err(("fetch-failed", "no part".into())), &root, &stream_id, last, &shared_tl).unwrap_err();
                    let (st, rs) = assert_reject(err, SegmentError::Fetch);
                    assert_eq!((format!("{st:?}"), format!("{rs:?}")), (exp_stage.into(), exp_reason.into()), "{id}");
                }
                "Timeout" => {
                    let err = validate(Err(("native-timeout", "timed out".into())), &root, &stream_id, last, &shared_tl).unwrap_err();
                    let (st, rs) = assert_reject(err, SegmentError::Timeout);
                    assert_eq!((format!("{st:?}"), format!("{rs:?}")), (exp_stage.into(), exp_reason.into()), "{id}");
                }
                "Clock" => {
                    let bad = synth_fragment(last, stride, part_frames(last) / 4096 - 1);
                    fs::write(folder.join(format!("seg_{last}.m4s")), &bad).unwrap();
                    let err = validate(
                        Ok(json!({"ok": true, "path": format!("{stream_id}/seg_{last}.m4s"), "bytes": bad.len() as u64})),
                        &root, &stream_id, last, &shared_tl,
                    ).unwrap_err();
                    let (st, rs) = assert_reject(err, SegmentError::Clock);
                    assert_eq!((format!("{st:?}"), format!("{rs:?}")), (exp_stage.into(), exp_reason.into()), "{id}");
                }
                "Manifest" => {
                    let stripped = shared_tl.lock().unwrap().playlist().replace(&format!("{REMEASURE_TAG}\n"), "");
                    let parsed = CoreTimeline::parse_hls_playlist(&stripped).unwrap();
                    let issue = client_tl.refresh(parsed).unwrap_err();
                    assert_eq!(issue, Issue::InvalidManifest, "{id}");
                    let (st, rs, _) = issue.to_stage_reason();
                    assert_eq!((format!("{st:?}"), format!("{rs:?}")), (exp_stage.into(), exp_reason.into()), "{id}");
                }
                "ShortRead" => {
                    let full = synth_fragment(last, stride, part_frames(last) / 4096);
                    let cut = &full[..full.len() - 1];
                    fs::write(folder.join(format!("seg_{last}.m4s")), cut).unwrap();
                    let err = validate(
                        Ok(json!({"ok": true, "path": format!("{stream_id}/seg_{last}.m4s"), "bytes": cut.len() as u64})),
                        &root, &stream_id, last, &shared_tl,
                    ).unwrap_err();
                    assert_reject(err, SegmentError::Clock);
                    let mismatch = validate(
                        Ok(json!({"ok": true, "path": format!("{stream_id}/seg_{last}.m4s"), "bytes": full.len() as u64})),
                        &root, &stream_id, last, &shared_tl,
                    ).unwrap_err();
                    assert_reject(mismatch, SegmentError::Fetch);
                }
                "FewerFrames" | "ExtraPacket" => {
                    let bad_packets = if fault == "FewerFrames" {
                        part_frames(last) / 4096 - 1
                    } else {
                        part_frames(last) / 4096 + 1
                    };
                    let bad = synth_fragment(last, stride, bad_packets);
                    fs::write(folder.join(format!("seg_{last}.m4s")), &bad).unwrap();
                    let err = validate(
                        Ok(json!({"ok": true, "path": format!("{stream_id}/seg_{last}.m4s"), "bytes": bad.len() as u64})),
                        &root, &stream_id, last, &shared_tl,
                    ).unwrap_err();
                    assert_reject(err, SegmentError::Clock);
                    validate_ok_part(last);
                    let refreshed = CoreTimeline::parse_hls_playlist(&shared_tl.lock().unwrap().playlist()).unwrap();
                    client_tl.refresh(refreshed).unwrap();
                    let suffix: i64 = (0..count).map(|i| part_frames(i) as i64).sum();
                    let delta = exp_delta.unwrap();
                    let issue = client_tl
                        .verify(0, true, rate, 1.try_into().unwrap(), (suffix + delta) as u64, 4096)
                        .unwrap_err();
                    assert_eq!(issue, Issue::FrameMismatch(delta), "{id}");
                }
                "Output" => {
                    // 输出设备探测失败属于播放器输出层，Bridge 仅保证初始清单与片时钟无异常。
                    assert_eq!(exp_stage, "Output");
                    assert_eq!(exp_reason, "Device");
                }
                other => panic!("unexpected fault {other}"),
            }
        }
        covered += 1;
    }
    assert_eq!(covered, 23);
    fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn urgent_queue_timeout_requeues_with_bounded_retry_and_reports_timeout() {
    use coda_native::failure::{classify_http_status, Reason, SegmentError, Stage, SEGMENT_ERROR_HEADER};
    use failure::{validate, Reject};

    let mut q = Queue {
        ready: vec![true, false, false, false, false, false],
        urgent: VecDeque::from([3]),
        failed: vec![None; 6],
        queue_timeouts: vec![0; 6],
        touched: Instant::now(),
        bytes: 0,
    };
    let mut next = 0usize;

    // 1. 首次出队紧急定位片 3，遭遇 native-queue-timeout 时必须重新放回 urgent，不能退化到后台顺序片 1。
    assert_eq!(q.next_job(&mut next), Some((3, true)));
    assert_eq!(next, 1);
    assert!(q.schedule_queue_timeout_retry(3, true));
    assert_eq!(q.urgent.front().copied(), Some(3));

    // 2. 重试期间若有更新的紧急定位片 5 插入队头，先服务 5，再继续服务片 3，仍优先于顺序片 1。
    q.urgent.push_front(5);
    assert_eq!(q.next_job(&mut next), Some((5, true)));
    q.ready[5] = true;
    assert_eq!(q.next_job(&mut next), Some((3, true)));
    assert!(q.schedule_queue_timeout_retry(3, true));

    // 3. 达到重试上限后拒绝无限重试，错误经 validate 映射为 Timeout 并写回 failed[3]。
    assert_eq!(q.next_job(&mut next), Some((3, true)));
    assert!(!q.schedule_queue_timeout_retry(3, true));
    let timeline = Mutex::new(Timeline::new(None, vec![1.; 6]).unwrap());
    let err = validate(
        Err(("native-queue-timeout", "slot busy".into())),
        FilePath::new(""),
        "",
        3,
        &timeline,
    )
    .unwrap_err();
    assert_eq!(err, Reject(SegmentError::Timeout));
    let resp = err.into_response();
    assert_eq!(resp.status(), StatusCode::BAD_GATEWAY);
    let hdr = resp.headers()[SEGMENT_ERROR_HEADER].to_str().unwrap();
    assert_eq!(hdr, "timeout");
    assert_eq!(classify_http_status(502, Some(hdr)), (Stage::Fetch, Reason::Timeout));
    q.failed[3] = Some(err);
    q.urgent.retain(|j| *j != 3);

    // 4. 后台顺序片 1 同样受有界重试保护，不会死循环；失败后 next 推进到 2。
    for _ in 0..MAX_QUEUE_TIMEOUT_RETRIES {
        assert_eq!(q.next_job(&mut next), Some((1, false)));
        assert!(q.schedule_queue_timeout_retry(1, false));
        assert!(q.urgent.is_empty());
    }
    assert_eq!(q.next_job(&mut next), Some((1, false)));
    assert!(!q.schedule_queue_timeout_retry(1, false));
    q.failed[1] = Some(err);
    assert_eq!(q.next_job(&mut next), Some((2, false)));
}
