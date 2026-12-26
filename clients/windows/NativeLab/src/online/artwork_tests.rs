// 远程封面代理白名单、内存磁盘索引预热与并发淘汰守卫测试。
use super::*;
use std::fs;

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
    let (saved_path, size, _) = store_cached(&cache_dir, &stem, data, 1).unwrap();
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

#[test]
fn size_aware_cache_keys_isolate_thumbs_and_reuse_larger_cached_images() {
    let url = "https://p2.music.126.net/abc/10995.jpg";
    assert_eq!(CoverSize::for_extent(44.0), CoverSize::Thumb160);
    assert_eq!(CoverSize::for_extent(164.0), CoverSize::Card300);
    assert_eq!(CoverSize::for_extent(240.0), CoverSize::Full);

    assert_eq!(
        route_sized(url, CoverSize::Thumb160).as_deref(),
        Some("/api/proxy/image?url=https%3A%2F%2Fp2.music.126.net%2Fabc%2F10995.jpg&size=160")
    );
    assert_eq!(
        route_sized(url, CoverSize::Card300).as_deref(),
        Some("/api/proxy/image?url=https%3A%2F%2Fp2.music.126.net%2Fabc%2F10995.jpg&size=300")
    );
    assert_eq!(
        route_sized(url, CoverSize::Full).as_deref(),
        Some("/api/proxy/image?url=https%3A%2F%2Fp2.music.126.net%2Fabc%2F10995.jpg")
    );
    assert_eq!(
        route_sized("/api/proxy/image?url=https%3A%2F%2Fa.test%2Fx.jpg&referer=https%3A%2F%2Fb.test", CoverSize::Thumb160).as_deref(),
        Some("/api/proxy/image?url=https%3A%2F%2Fa.test%2Fx.jpg&referer=https%3A%2F%2Fb.test&size=160")
    );
    assert_eq!(
        route_sized("/api/plugins/netease/icon", CoverSize::Thumb160).as_deref(),
        Some("/api/plugins/netease/icon")
    );

    let full_stem = cache_stem_for_sized(url, CoverSize::Full);
    let card_stem = cache_stem_for_sized(url, CoverSize::Card300);
    let thumb_stem = cache_stem_for_sized(url, CoverSize::Thumb160);
    assert_ne!(full_stem, thumb_stem);
    assert_ne!(full_stem, card_stem);
    assert_ne!(card_stem, thumb_stem);

    // 1. 仅存在 160 缩略图时，请求 Thumb160 命中，但请求 Full 绝不降级复用缩略图。
    let dir = std::env::temp_dir().join(format!("coda-art-size-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let cache_dir = dir.join("artwork-cache");
    let thumb_data = b"\x89PNG\r\n\x1a\nthumb160";
    let (thumb_path, _, _) = store_cached(&cache_dir, &thumb_stem, thumb_data, 1).unwrap();

    let mut online = Online {
        root: dir.clone(),
        ready: false,
        ..Default::default()
    };
    online.start_disk_cache_index();
    let deadline = Instant::now() + Duration::from_secs(2);
    while !online.images.disk_index_loaded && Instant::now() < deadline {
        let _ = online.poll();
        thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(online.cover_sized(url, CoverSize::Thumb160), Some(thumb_path.clone()));
    assert!(online.cover_ready(url));
    assert_eq!(online.cover_sized(url, CoverSize::Card300), None);
    assert_eq!(online.cover(url), None);

    // 2. 当 Full 原图落盘后，Thumb160 / Card300 / Full 均可直接复用高清原图且互不覆盖。
    let full_data = b"\x89PNG\r\n\x1a\nfull-hi-res-image";
    let (full_path, full_size, _) = store_cached(&cache_dir, &full_stem, full_data, 2).unwrap();
    online.images.disk_index.insert(full_stem, (full_path.clone(), full_size));
    assert_eq!(online.cover(url), Some(full_path.clone()));
    assert_eq!(online.cover_sized(url, CoverSize::Card300), Some(full_path.clone()));
    assert_eq!(online.cover_sized(url, CoverSize::Thumb160), Some(full_path));
    assert!(thumb_path.is_file());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn prune_disk_cache_evicts_disk_index_and_missing_path_self_heals() {
    const { assert!(MAX_DISK_CACHE_FILES >= 1024) };
    let dir = std::env::temp_dir().join(format!("coda-art-prune-sync-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let cache_dir = dir.join("artwork-cache");
    let url_a = "https://example.invalid/cover/shuixingji.jpg";
    let url_b = "https://example.invalid/cover/qimeidi.jpg";
    let url_c = "https://example.invalid/cover/meihaoshiwu.jpg";
    let stem_a = cache_stem_for_sized(url_a, CoverSize::Full);
    let stem_b = cache_stem_for_sized(url_b, CoverSize::Thumb160);
    let stem_c = cache_stem_for_sized(url_c, CoverSize::Thumb160);
    let png = b"\x89PNG\r\n\x1a\npayload-data";
    let (path_a, sz_a, _) = store_cached(&cache_dir, &stem_a, png, 1).unwrap();
    thread::sleep(Duration::from_millis(20));
    let (path_b, sz_b, _) = store_cached(&cache_dir, &stem_b, png, 2).unwrap();
    thread::sleep(Duration::from_millis(20));
    let (path_c, sz_c, _) = store_cached(&cache_dir, &stem_c, png, 3).unwrap();

    let mut online = Online {
        root: dir.clone(),
        ready: false,
        ..Default::default()
    };
    online.images.disk_index_root = cache_dir.clone();
    online.images.disk_index_loaded = true;
    online.images.disk_index.insert(stem_a.clone(), (path_a.clone(), sz_a));
    online.images.disk_index.insert(stem_b.clone(), (path_b.clone(), sz_b));
    online.images.disk_index.insert(stem_c.clone(), (path_c.clone(), sz_c));
    assert_eq!(online.cover_sized(url_a, CoverSize::Thumb160), Some(path_a.clone()));
    assert!(online.cover_ready(url_a));

    // 1. 淘汰最旧的 1 份文件后，返回被删 stem 并同步清理 disk_index 与 items。
    let removed = prune_disk_cache_with_limits(&cache_dir, 2, 1 << 20);
    assert_eq!(removed, vec![stem_a.clone()]);
    online.images.evict_pruned_stems(&removed);
    assert!(!online.images.disk_index.contains_key(&stem_a));
    assert!(!online.cover_ready(url_a));
    assert_eq!(online.cover_sized(url_a, CoverSize::Thumb160), None);
    assert!(online.images.disk_index.contains_key(&stem_b));

    // 2. 若某缓存文件被外部删除导致 WIC NotFound，自愈接口清理陈旧条目并递增 revision。
    let _ = fs::remove_file(&path_b);
    let rev_before = online.images.revision();
    assert_eq!(online.cover_sized(url_b, CoverSize::Thumb160), Some(path_b.clone()));
    assert!(online.invalidate_missing_cache_path(&path_b));
    assert!(!online.images.disk_index.contains_key(&stem_b));
    assert!(!online.cover_ready(url_b));
    assert!(online.images.revision() > rev_before);

    // 3. cover_failed 兼容尺寸后缀键，且在任一档位就绪时不误报失败。
    online.images.update(
        item_key_for(url_a, CoverSize::Thumb160),
        State::Failed(Instant::now()),
    );
    assert!(online.cover_failed(url_a));
    assert_eq!(online.cover_sized(url_c, CoverSize::Thumb160), Some(path_c));
    assert!(!online.cover_failed(url_c));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn sidebar_cover_redraw_handles_deferred_downloading_cooldown_and_invalid_urls() {
    let url = "https://img.example.test/sidebar-playlist.jpg";
    let mut online = Online {
        ready: false,
        ..Default::default()
    };
    // 服务未就绪前绝不空转重绘
    assert!(!online.cover_needs_redraw_for_sidebar(url));
    online.ready = true;
    // 无效地址不空转重绘
    assert!(!online.cover_needs_redraw_for_sidebar("file:///local/bad.png"));
    // 尚未发起下载（如启动预算延迟或切页取消）时，必须失效侧栏缓存触发拉取
    assert!(online.cover_needs_redraw_for_sidebar(url));
    // 下载进行中时保持侧栏缓存，避免冗余重绘
    online.images.update(
        item_key_for(url, CoverSize::Thumb160),
        State::Downloading { priority: true },
    );
    assert!(!online.cover_needs_redraw_for_sidebar(url));
    // 刚失败处于冷却期时不空转重绘；冷却期满后允许重新拉取
    online.inject_cover_failed_for_test(url, CoverSize::Thumb160, Duration::from_millis(100));
    assert!(!online.cover_needs_redraw_for_sidebar(url));
    online.inject_cover_failed_for_test(url, CoverSize::Thumb160, Duration::from_secs(5));
    assert!(online.cover_needs_redraw_for_sidebar(url));
}

#[test]
fn full_cover_route_strips_existing_small_size_query_param() {
    let routed = route_sized(
        "/api/proxy/image?url=https%3A%2F%2Fcdn.example%2Fa.jpg&size=160",
        CoverSize::Full,
    )
    .unwrap();
    assert_eq!(routed, "/api/proxy/image?url=https%3A%2F%2Fcdn.example%2Fa.jpg");
    let routed_with_tail = route_sized(
        "/api/proxy/image?url=https%3A%2F%2Fcdn.example%2Fa.jpg&size=300&v=2",
        CoverSize::Full,
    )
    .unwrap();
    assert_eq!(
        routed_with_tail,
        "/api/proxy/image?url=https%3A%2F%2Fcdn.example%2Fa.jpg&v=2"
    );
}
