// 远程封面代理白名单、内存磁盘索引预热与并发淘汰守卫测试。
use super::*;

#[test]
fn only_images_reach_the_proxy() {
    assert!(route("/api/auth/summary").is_none());
    assert_eq!(
        route("/api/plugins/local-pack/icon").as_deref(),
        Some("/api/plugins/local-pack/icon")
    );
    for path in [
        "/api/plugins/../icon",
        "/api/plugins/test%2fa/icon",
        "/api/plugins/x/y/icon",
        "/api/plugins/a?q/icon",
    ] {
        assert!(route(path).is_none());
    }
    assert!(route("file:///C:/test.jpg").is_none());
    assert!(route("/api/proxy/image?url=x\r\n").is_none());
    assert_eq!(
        route("https://example.invalid/a?b=1&c=2").unwrap(),
        "/api/proxy/image?url=https%3A%2F%2Fexample.invalid%2Fa%3Fb%3D1%26c%3D2"
    );
    assert_eq!(
        route("//example.invalid/u/{size}/a.jpg").unwrap(),
        "/api/proxy/image?url=https%3A%2F%2Fexample.invalid%2Fu%2F400%2Fa.jpg"
    );
}

#[test]
fn artwork_is_readable_and_removed_when_evicted() {
    let dir = std::env::temp_dir().join(format!("coda-art-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir(&dir).unwrap();
    let data = b"\x89PNG\r\n\x1a\n";
    let state = store(&dir, data, 3).unwrap();
    let State::Ready { path, .. } = &state else {
        panic!()
    };
    let path = path.clone();
    assert_eq!(fs::read(&path).unwrap(), data);
    drop(state);
    assert!(!path.exists());
    fs::remove_dir(&dir).unwrap();
}

#[test]
fn image_revision_bumps_on_completion_and_preserves_ready_over_late_failure() {
    let dir = std::env::temp_dir().join(format!("coda-art-rev-{}", std::process::id()));
    let _ = fs::create_dir(&dir);
    let mut images = Images::default();
    assert_eq!(images.revision(), 0);
    images.update("u1".into(), State::Downloading { priority: false });
    assert_eq!(images.revision(), 0);
    let ready = store(&dir, b"\x89PNG\r\n\x1a\n", 7).unwrap();
    images.update("u1".into(), ready);
    assert_eq!(images.revision(), 1);
    images.update("u1".into(), State::Failed(Instant::now()));
    assert_eq!(images.revision(), 1);
    assert!(matches!(
        images.items.get("u1").map(|e| &e.state),
        Some(State::Ready { .. })
    ));
    images.update("u2".into(), State::Downloading { priority: false });
    images.update("u3".into(), State::Downloading { priority: true });
    images.clear_downloading();
    assert!(images.items.contains_key("u1"));
    assert!(!images.items.contains_key("u2"));
    assert!(images.items.contains_key("u3"));
    images.items.clear();
    let _ = fs::remove_dir(&dir);
}

#[test]
fn startup_cover_budget_slices_normal_requests_and_marks_deferred() {
    let mut o = Online {
        ready: true,
        ..Default::default()
    };
    o.begin_cover_budget(Some(0));
    assert!(o.cover("https://example.invalid/a.jpg").is_none());
    assert!(o.has_deferred_covers());
    o.begin_cover_budget(None);
    assert!(!o.has_deferred_covers());
}

#[test]
fn disk_cache_hydrates_from_background_index_without_ui_syscalls() {
    let dir = std::env::temp_dir().join(format!("coda-art-persist-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let url = "https://example.invalid/cover/ai-bu-dan-xing.png";
    let data = b"\x89PNG\r\n\x1a\npayload";
    let cache_dir = dir.join("artwork-cache");
    let stem = cache_stem_for(url);
    let (saved_path, size) = store_cached(&cache_dir, &stem, data, 1).unwrap();
    assert!(saved_path.is_file());
    assert_eq!(size, data.len());

    // 模拟重启后桥接尚未就绪 (ready = false)，后台一次性建立内存索引后即可秒显封面。
    let mut restarted = Online {
        root: dir.clone(),
        ready: false,
        ..Default::default()
    };
    restarted.start_disk_cache_index();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !restarted.images.disk_index_loaded && Instant::now() < deadline {
        let _ = restarted.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert!(restarted.images.disk_index_loaded);
    assert_eq!(restarted.cover_priority(url), Some(saved_path.clone()));
    assert!(restarted.cover_ready(url));
    // 未命中的 URL 仅查内存表，不会写入 items 或触发文件系统扫描。
    assert!(restarted
        .cover("https://example.invalid/missing.jpg")
        .is_none());

    // 并发淘汰防重入锁在被占用时安全跳过。
    let guard = PruneGuard::try_acquire().expect("should acquire prune lock");
    assert!(PruneGuard::try_acquire().is_none());
    drop(guard);
    assert!(PruneGuard::try_acquire().is_some());
    let _ = fs::remove_dir_all(&dir);
}
