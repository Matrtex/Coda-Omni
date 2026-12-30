// 音频磁盘 LRU 缓存淘汰顺序、试听跳过、损坏自愈与偏好兼容性单元测试。
use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};

#[test]
fn lru_eviction_removes_oldest_accessed_entries_first() {
    let mut idx = CacheIndex::new(true, 256);
    idx.max_bytes = 200;
    let k1 = cache_key("src", "1", "lossless");
    let k2 = cache_key("src", "2", "lossless");
    let k3 = cache_key("src", "3", "lossless");

    assert!(idx.insert_committed(k1.clone(), format!("{k1}.flac"), 80, 100).is_empty());
    assert!(idx.insert_committed(k2.clone(), format!("{k2}.flac"), 80, 200).is_empty());
    // 访问 k1 使其比 k2 更新，随后写入 k3 应优先淘汰最久未访问的 k2。
    assert_eq!(idx.touch(&k1, 300), Some(format!("{k1}.flac")));
    let evicted = idx.insert_committed(k3.clone(), format!("{k3}.flac"), 80, 400);
    assert_eq!(evicted, vec![format!("{k2}.flac")]);
    assert!(idx.entries.contains_key(&k1));
    assert!(!idx.entries.contains_key(&k2));
    assert!(idx.entries.contains_key(&k3));
    assert_eq!(idx.total_bytes, 160);
}

#[test]
fn skips_preview_tracks_and_commits_full_stream_atomically() {
    let dir = std::env::temp_dir().join(format!("coda-acache-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let payload = vec![0x42u8; 4096];
    let body = payload.clone();
    let srv = thread::spawn(move || {
        if let Ok((mut sock, _)) = listener.accept() {
            let mut req = [0u8; 512];
            let _ = sock.read(&mut req);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/flac\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all(head.as_bytes());
            let _ = sock.write_all(&body);
        }
    });

    let ticket = format!(
        "http://127.0.0.1:{port}/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef"
    );
    let cache = AudioCache::start(dir.clone(), true, 256);

    // 试听/预览片段绝不进入磁盘缓存，也不得提前写入 last_quality 或 actual_quality。
    cache.schedule_download("sample", "preview-1", "standard", "aac-256", true, &ticket);
    thread::sleep(Duration::from_millis(60));
    assert!(cache.lookup("sample", "preview-1", "standard").is_none());
    assert!(cache.lookup("sample", "preview-1", "").is_none());
    assert!(cache.lookup_actual_quality(&cache_key("sample", "preview-1", "standard")).is_empty());

    // 完整音轨后台原子下载并重命名入库，重播立即命中本地路径。
    cache.schedule_download("alpha", "track-9", "lossless", "pcm", false, &ticket);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut hit = None;
    while std::time::Instant::now() < deadline {
        if let Some(found) = cache.lookup("alpha", "track-9", "lossless") {
            hit = Some(found);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let _ = srv.join();
    let (key, qual, path) = hit.expect("完整曲目应写入本地 LRU 缓存");
    assert_eq!(qual, "lossless");
    assert_eq!(key, cache_key("alpha", "track-9", "lossless"));
    assert!(path.extension().and_then(|e| e.to_str()) == Some("flac"));
    assert_eq!(fs::read(&path).unwrap(), payload);
    assert!(!dir.join(format!("{key}.part")).exists());
    assert_eq!(cache.stats(), (payload.len() as u64, 1));

    // 自愈测试：损坏或外删缓存文件后调用 evict 自动剔除条目，回退在线流。
    cache.evict(&key);
    assert!(cache.lookup("alpha", "track-9", "lossless").is_none());
    assert_eq!(cache.stats(), (0, 0));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn prefs_audio_cache_fields_are_backward_compatible() {
    let legacy: crate::shell::Prefs = serde_json::from_str("{}").unwrap();
    assert!(legacy.audio_cache_enabled);
    assert_eq!(legacy.audio_cache_max_mb, DEFAULT_CACHE_MAX_MB);

    let custom: crate::shell::Prefs =
        serde_json::from_str(r#"{"audio_cache_enabled":false,"audio_cache_max_mb":1024}"#).unwrap();
    assert!(!custom.audio_cache_enabled);
    assert_eq!(custom.audio_cache_max_mb, 1024);
}

#[test]
fn first_run_missing_dir_commits_atomically_and_scan_existing_restores_last_and_actual_quality() {
    let dir = std::env::temp_dir().join(format!("coda-acache-restart-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    assert!(!dir.exists(), "首次运行缓存目录尚不存在");

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sent, failed) = std::sync::mpsc::channel();
    let payload = vec![0x33u8; 2048];
    let body = payload.clone();
    let srv = thread::spawn(move || {
        // 第 1 次返回 500 模拟下载失败；第 2 次返回 200 完整音频流。
        for attempt in 0..2 {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut req = [0u8; 512];
                let _ = sock.read(&mut req);
                if attempt == 0 {
                    let _ = sock.write_all(b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    sent.send(()).unwrap();
                } else {
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = sock.write_all(head.as_bytes());
                    let _ = sock.write_all(&body);
                }
            }
        }
    });
    let ticket = format!(
        "http://127.0.0.1:{port}/api/proxy/audio?ticket=fedcba9876543210fedcba9876543210"
    );
    let key = cache_key("demo", "song-42", "pcm");

    // 1. 禁用状态下调度不写元数据也不创建目录。
    let disabled = AudioCache::start(dir.clone(), false, 256);
    disabled.schedule_download("demo", "song-42", "pcm", "aac-256", false, &ticket);
    thread::sleep(Duration::from_millis(50));
    assert!(disabled.lookup_actual_quality(&key).is_empty());
    assert!(!dir.join("cache_meta.json").exists());
    drop(disabled);

    // 2. 开启后下载失败不写 last_quality / actual_quality。
    let cache = AudioCache::start(dir.clone(), true, 256);
    cache.schedule_download("demo", "song-42", "pcm", "aac-256", false, &ticket);
    failed.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(cache.lookup("demo", "song-42", "").is_none());
    assert!(cache.lookup_actual_quality(&key).is_empty());
    assert!(!dir.join("cache_meta.json").exists());

    // 3. 首次无目录完整下载成功：自动建目录并原子提交音频与 cache_meta.json。
    cache.schedule_download("demo", "song-42", "pcm", "aac-256", false, &ticket);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline && !dir.join("cache_meta.json").exists() {
        thread::sleep(Duration::from_millis(15));
    }
    assert!(dir.join("cache_meta.json").exists());
    srv.join().unwrap();
    assert_eq!(cache.lookup_actual_quality(&key), "aac-256");
    assert!(cache.lookup("demo", "song-42", "").is_some());
    drop(cache);

    // 4. 模拟重开应用：scan_existing 完整恢复 last_quality（无偏好可命中）与 actual_quality（aac-256，绝不误标无损）。
    let reopened = AudioCache::start(dir.clone(), true, 256);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut hit = None;
    while std::time::Instant::now() < deadline {
        if let Some(found) = reopened.lookup("demo", "song-42", "") {
            hit = Some(found);
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    let (hit_key, logical_q, path) = hit.expect("重启后无偏好应通过恢复的 last_quality 命中缓存");
    assert_eq!(hit_key, key);
    assert_eq!(logical_q, "pcm");
    assert_eq!(fs::read(&path).unwrap(), payload);
    assert_eq!(reopened.lookup_actual_quality(&hit_key), "aac-256");
    drop(reopened);
    thread::sleep(Duration::from_millis(20));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn orphan_audio_without_cache_meta_is_ignored_and_replaced_on_redownload() {
    let dir = std::env::temp_dir().join(format!("coda-acache-orphan-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();

    // 1. 磁盘预置缺少 cache_meta.json 索引条目的旧版孤儿音频文件。
    let key = cache_key("demo", "orphan-1", "pcm");
    let legacy_file = dir.join(format!("{key}.m4a"));
    fs::write(&legacy_file, vec![0x99u8; 512]).unwrap();
    assert!(!dir.join("cache_meta.json").exists());

    // 启动扫描后：孤儿旧文件不被载入可信命中，且被清理，lookup 必不命中。
    let cache = AudioCache::start(dir.clone(), true, 256);
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline && legacy_file.exists() {
        thread::sleep(Duration::from_millis(15));
    }
    assert!(!legacy_file.exists(), "缺少可信 cache_meta.json 的孤儿音频应被清理");
    assert_eq!(cache.stats(), (0, 0));
    assert!(cache.lookup("demo", "orphan-1", "pcm").is_none());
    assert!(cache.lookup("demo", "orphan-1", "").is_none());
    assert!(cache.lookup_actual_quality(&key).is_empty());

    // 2. 重播触发完整重下替换后，原子写入新音频与 cache_meta.json 并恢复命中与实际档。
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let fresh_payload = vec![0x5Au8; 1024];
    let body = fresh_payload.clone();
    let srv = thread::spawn(move || {
        if let Ok((mut sock, _)) = listener.accept() {
            let mut req = [0u8; 512];
            let _ = sock.read(&mut req);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = sock.write_all(head.as_bytes());
            let _ = sock.write_all(&body);
        }
    });
    let ticket = format!(
        "http://127.0.0.1:{port}/api/proxy/audio?ticket=00112233445566778899aabbccddeeff"
    );
    cache.schedule_download("demo", "orphan-1", "pcm", "aac-256", false, &ticket);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while std::time::Instant::now() < deadline && !dir.join("cache_meta.json").exists() {
        thread::sleep(Duration::from_millis(15));
    }
    let _ = srv.join();
    let (hit_key, logical_q, path) = cache
        .lookup("demo", "orphan-1", "pcm")
        .expect("重下替换后应补齐索引并恢复命中");
    assert_eq!(hit_key, key);
    assert_eq!(logical_q, "pcm");
    assert_eq!(fs::read(&path).unwrap(), fresh_payload);
    assert_eq!(cache.lookup_actual_quality(&hit_key), "aac-256");
    drop(cache);

    // 3. 重启后 scan_existing 凭可信 cache_meta.json 恢复无偏好命中与实际档。
    let reopened = AudioCache::start(dir.clone(), true, 256);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    let mut hit = None;
    while std::time::Instant::now() < deadline {
        if let Some(found) = reopened.lookup("demo", "orphan-1", "") {
            hit = Some(found);
            break;
        }
        thread::sleep(Duration::from_millis(15));
    }
    let (re_key, re_q, re_path) = hit.expect("重启后应凭新 cache_meta.json 恢复无偏好命中");
    assert_eq!(re_key, key);
    assert_eq!(re_q, "pcm");
    assert_eq!(fs::read(&re_path).unwrap(), fresh_payload);
    assert_eq!(reopened.lookup_actual_quality(&re_key), "aac-256");
    drop(reopened);
    thread::sleep(Duration::from_millis(20));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn segmented_cache_only_commits_completed_audio_and_never_the_playlist() {
    const AUDIO: &[u8] = include_bytes!("../../../../../core/test/fixtures/segments.mp4");
    let dir = std::env::temp_dir().join(format!("coda-archive-{}", std::process::id()));
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/api/proxy/stream/0123456789abcdef0123456789abcdef/index.m3u8", listener.local_addr().unwrap());
    let peer = thread::spawn(move || {
        for size in [1200, AUDIO.len()] {
            let (mut socket, _) = listener.accept().unwrap();
            let mut request = [0; 512];
            let n = socket.read(&mut request).unwrap();
            assert!(String::from_utf8_lossy(&request[..n]).contains("/archive.mp4 HTTP/1.1"));
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: audio/mp4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", AUDIO.len()).unwrap();
            socket.write_all(&AUDIO[..size]).unwrap();
        }
    });
    let cancel = AtomicBool::new(false);
    assert!(io_util::download_ticket_atomic(&dir, "song", &url, &cancel).is_none());
    assert!(!dir.join("song.part").exists() && !dir.join("song.m4a").exists());
    let (name, size) = io_util::download_ticket_atomic(&dir, "song", &url, &cancel).unwrap();
    assert_eq!(size as usize, AUDIO.len());
    assert_eq!(fs::read(dir.join(name)).unwrap(), AUDIO);
    peer.join().unwrap();
    fs::remove_dir_all(dir).unwrap();
}
