// 音频磁盘 LRU 缓存淘汰顺序、试听跳过、损坏自愈与偏好兼容性单元测试。
use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};

#[test]
fn lru_eviction_removes_oldest_accessed_entries_first() {
    let mut idx = CacheIndex {
        entries: HashMap::new(),
        last_quality: HashMap::new(),
        actual_quality: HashMap::new(),
        total_bytes: 0,
        enabled: true,
        max_bytes: 200,
    };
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

    // 试听/预览片段绝不进入磁盘缓存。
    cache.schedule_download("apple", "preview-1", "standard", true, &ticket);
    thread::sleep(Duration::from_millis(60));
    assert!(cache.lookup("apple", "preview-1", "standard").is_none());

    // 完整音轨后台原子下载并重命名入库，重播立即命中本地路径。
    cache.schedule_download("alpha", "track-9", "lossless", false, &ticket);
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
fn actual_quality_metadata_persists_across_cache_restart() {
    let dir = std::env::temp_dir().join(format!("coda-acache-meta-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let key = cache_key("itunes", "song-42", "alac");
    fs::write(dir.join(format!("{key}.m4a")), vec![0x11u8; 512]).unwrap();

    let cache = AudioCache::start(dir.clone(), true, 256);
    cache.record_actual_quality("itunes", "song-42", "alac", "aac-256");
    assert_eq!(cache.lookup_actual_quality(&key), "aac-256");
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline && !dir.join("actual_quality.json").exists() {
        thread::sleep(Duration::from_millis(15));
    }
    assert!(dir.join("actual_quality.json").exists());
    drop(cache);

    // 模拟重开应用：scan_existing 应在后台线程恢复磁盘上的 actual_quality 映射。
    let reopened = AudioCache::start(dir.clone(), true, 256);
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while std::time::Instant::now() < deadline && reopened.lookup_actual_quality(&key).is_empty() {
        thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(reopened.lookup_actual_quality(&key), "aac-256");
    let _ = fs::remove_dir_all(&dir);
}
