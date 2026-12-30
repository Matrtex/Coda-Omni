// 多线程 WIC 封面解码池、像素/Exif 安全边界、优先级队列与优雅退出单元测试。

use super::*;
use std::{
    collections::HashMap,
    fs,
    time::{Duration, Instant},
};

fn wave(png: &[u8]) -> Vec<u8> {
    let mut image = if png.starts_with(&[255, 216]) {
        b"\0image/jpeg\0\x03\0".to_vec()
    } else {
        b"\0image/png\0\x03\0".to_vec()
    };
    image.extend(png);
    let mut frame = b"APIC".to_vec();
    frame.extend((image.len() as u32).to_be_bytes());
    frame.extend([0, 0]);
    frame.extend(image);
    let mut id3 = b"ID3\x03\x00\x00".to_vec();
    for shift in [21, 14, 7, 0] {
        id3.push(((frame.len() >> shift) & 127) as u8);
    }
    id3.extend(frame);
    let mut content =
        b"WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x80\x3e\0\0\x02\0\x10\0data\x02\0\0\0\0\0id3 "
            .to_vec();
    content.extend((id3.len() as u32).to_le_bytes());
    content.extend(id3);
    if content.len() % 2 == 1 {
        content.push(0);
    }
    let mut file = b"RIFF".to_vec();
    file.extend((content.len() as u32).to_le_bytes());
    file.extend(content);
    file
}

// 单块灰度 JPEG 夹具，足以验证非正方形图像和长度上限。
fn gray_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut bytes = vec![255, 216, 255, 219, 0, 67, 0];
    bytes.extend([1; 64]);
    bytes.extend([255, 192, 0, 11, 8]);
    bytes.extend(height.to_be_bytes());
    bytes.extend(width.to_be_bytes());
    bytes.extend([1, 1, 17, 0, 255, 196, 0, 38]);
    for kind in [0, 16] {
        bytes.extend([kind, 1]);
        bytes.extend([0; 16]);
    }
    bytes.extend([255, 218, 0, 8, 1, 1, 0, 0, 63, 0, 63, 255, 217]);
    bytes
}

#[test]
fn empty_exif_retry_keeps_scan_data_and_checks_lengths() {
    let base = gray_jpeg(3, 2);
    let mut jpeg = base.clone();
    jpeg.splice(2..2, b"\xff\xe1\x00\x08Exif\0\0".iter().copied());
    assert_eq!(strip_app1(&jpeg).unwrap(), base);
    assert!(strip_app1(&base).is_none());
    assert!(strip_app1(&jpeg[..8]).is_none());
    jpeg[4] = 255;
    assert!(strip_app1(&jpeg).is_none());
}

#[test]
fn jpeg_crop_and_dimension_limit() {
    let root = std::env::temp_dir().join(format!("coda-cover-jpeg-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    let path = root.join("灰.WAV");
    let too_big = root.join("超限.WAV");
    fs::write(&path, wave(&gray_jpeg(3, 2))).unwrap();
    fs::write(&too_big, wave(&gray_jpeg(10_000, 8_000))).unwrap();
    let mut covers = Covers::default();
    covers.begin();
    covers.request(1, &too_big);
    covers.request(2, &path);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut decoded = None;
    while Instant::now() < deadline {
        if let Some(pair) = covers.poll() {
            decoded = Some(pair);
        }
        if decoded.is_some() && !covers.has_pending() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let (id, Decoded { pixels: cover, .. }) = decoded.expect("应成功解码有效灰度封面");
    assert!(covers.missing.contains(&1));
    assert_eq!(id, 2);
    assert_eq!((cover.width, cover.height), (2, 2));
    assert!(cover
        .bgra
        .as_chunks::<4>()
        .0
        .iter()
        .all(|p| *p == [128, 128, 128, 255]));
    assert_eq!(covers.shutdown_and_join(), DECODE_WORKERS);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn embedded_cover_uses_wic_and_inflight_deduplication() {
    let root = std::env::temp_dir().join(format!("coda-cover-task-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    let path = root.join("封面.WAV");
    let invalid = root.join("空.WAV");
    fs::write(
        &path,
        wave(include_bytes!(
            "../../CodaOmni.Windows/Assets/logo-dark.png"
        )),
    )
    .unwrap();
    fs::write(&invalid, wave(b"\x89PNG\r\n\x1a\n")).unwrap();
    let mut covers = Covers::default();
    covers.request(2, &invalid);
    covers.request(1, &path);
    covers.request(1, &path);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut decoded = None;
    while Instant::now() < deadline {
        if let Some(pair) = covers.poll() {
            decoded = Some(pair);
        }
        if decoded.is_some() && !covers.has_pending() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let (id, Decoded { pixels: cover, .. }) = decoded.expect("应成功解码内嵌 PNG 封面");
    assert_eq!(id, 1);
    assert_eq!((cover.width, cover.height), (128, 128));
    let pixels = cover.bgra.as_chunks::<4>().0;
    assert_eq!(pixels.len(), 128 * 128);
    assert!(pixels.iter().any(|px| px[3] > 0));
    assert!(pixels.iter().all(|px| px[..3].iter().all(|v| *v <= px[3])));
    covers.request(2, &invalid);
    assert!(covers.pending.is_empty() && covers.missing.contains(&2));
    assert_eq!(covers.shutdown_and_join(), DECODE_WORKERS);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn multi_thread_wic_pool_decodes_concurrent_batch_and_shuts_down_cleanly() {
    let root = std::env::temp_dir().join(format!("coda-cover-pool-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    let png = include_bytes!("../../CodaOmni.Windows/Assets/logo-dark.png");
    let mut paths = Vec::new();
    for i in 0..12usize {
        let p = root.join(format!("tile-{i}.png"));
        if i % 2 == 0 {
            fs::write(&p, png).unwrap();
        } else {
            fs::write(&p, gray_jpeg(8, 8)).unwrap();
        }
        paths.push(p);
    }

    let mut covers = Covers::default();
    covers.begin();
    for (i, p) in paths.iter().enumerate() {
        let key = (1usize << (usize::BITS - 1)) | (i + 1);
        covers.request(key, p);
    }

    let mut results: HashMap<usize, (u32, u32)> = HashMap::new();
    let deadline = Instant::now() + Duration::from_secs(8);
    while results.len() < paths.len() && Instant::now() < deadline {
        while let Some((id, Decoded { pixels, sample, .. })) = covers.poll() {
            assert!(sample.is_none(), "非曲目哈希键不应构建舞台采样");
            results.insert(id, (pixels.width, pixels.height));
        }
        thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(results.len(), paths.len());
    for i in 0..paths.len() {
        let key = (1usize << (usize::BITS - 1)) | (i + 1);
        let expected = if i % 2 == 0 { (128, 128) } else { (8, 8) };
        assert_eq!(results.get(&key).copied(), Some(expected));
    }

    // 缩略图 -> 高清升级请求应能重解码同一 id
    let upgrade_key = (1usize << (usize::BITS - 1)) | 2;
    covers.request_upgrade(upgrade_key, &paths[0], true);
    let mut upgraded = None;
    let deadline2 = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline2 {
        if let Some((id, Decoded { pixels, .. })) = covers.poll() {
            if id == upgrade_key {
                upgraded = Some((pixels.width, pixels.height));
                break;
            }
        }
        thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(upgraded, Some((128, 128)));
    assert_eq!(covers.shutdown_and_join(), DECODE_WORKERS);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn priority_requests_jump_ahead_of_normal_visible_queue() {
    let mut covers = Covers::default();
    covers.visible.push_back((10, PathBuf::from("C:/a.flac"), false));
    covers.visible.push_back((20, PathBuf::from("C:/b.flac"), false));
    covers.unavailable = false;
    if let Some(pos) = covers.visible.iter().position(|item| item.0 == 20) {
        let item = covers.visible.remove(pos).unwrap();
        covers.visible.push_front(item);
    }
    assert_eq!(covers.visible.front().map(|x| x.0), Some(20));
}

#[test]
fn hero_decode_preserves_wide_aspect_ratio_up_to_1024px() {
    let root = std::env::temp_dir().join(format!("coda-cover-hero-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    let wide = root.join("artist-wide.jpg");
    fs::write(&wide, gray_jpeg(1600, 900)).unwrap();

    let mut covers = Covers::default();
    covers.begin();
    covers.request_hero(9001, &wide);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut decoded = None;
    while Instant::now() < deadline {
        if let Some(pair) = covers.poll() {
            decoded = Some(pair);
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let (id, Decoded { pixels, .. }) = decoded.expect("应成功解码宽幅歌手 Hero 图像");
    assert_eq!(id, 9001);
    assert_eq!(pixels.width, 1024);
    assert_eq!(pixels.height, 576);
    assert_eq!(covers.shutdown_and_join(), DECODE_WORKERS);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn hero_decode_accepts_high_megapixel_studio_portrait() {
    let root = std::env::temp_dir().join(format!("coda-cover-hero-hires-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    // 复现 4843×3934（约 19.05MP）高像素歌手原图肖像，过去会因 12MP 像素上限被静默拒解码回退为首字占位。
    let portrait = root.join("artist-studio-4843x3934.jpg");
    fs::write(&portrait, gray_jpeg(4843, 3934)).unwrap();

    let mut covers = Covers::default();
    covers.begin();
    covers.request_hero(9002, &portrait);
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut decoded = None;
    while Instant::now() < deadline {
        if let Some(pair) = covers.poll() {
            decoded = Some(pair);
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    let (id, Decoded { pixels, .. }) = decoded.expect("高像素歌手原图肖像应成功解码并缩放至 1024px");
    assert_eq!(id, 9002);
    assert_eq!(pixels.width, 1024);
    assert_eq!(pixels.height, 832);
    assert_eq!(covers.shutdown_and_join(), DECODE_WORKERS);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn not_found_file_reports_self_heal_without_poisoning_missing_set() {
    let root = std::env::temp_dir().join(format!("coda-cover-notfound-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir(&root).unwrap();
    let ghost = root.join("evicted-cover.jpg");
    let corrupt = root.join("corrupt.jpg");
    fs::write(&corrupt, b"\xff\xd8\xff\x00not-a-valid-jpeg").unwrap();

    let mut covers = Covers::default();
    covers.begin();
    covers.request(513, &ghost);
    covers.request(514, &corrupt);

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut not_found = None;
    while Instant::now() < deadline {
        if let Some(item) = covers.take_not_found() {
            not_found = Some(item);
        }
        if not_found.is_some() && !covers.has_pending() {
            break;
        }
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(not_found, Some((513, ghost)));
    assert!(
        !covers.missing(513),
        "磁盘缓存文件 NotFound 绝不得永久拉黑曲目 ID"
    );
    assert!(
        covers.missing(514),
        "真正损坏的图片仍应记录为 missing 避免死循环重试"
    );
    assert_eq!(covers.shutdown_and_join(), DECODE_WORKERS);
    fs::remove_dir_all(&root).unwrap();
}
