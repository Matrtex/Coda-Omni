// 音频 Blob 全局配额（staging + ready <= total）、单文件上限与孤儿 staging 回收单测。
use super::*;

#[test]
fn lossless_blob_limits_support_512mib_single_and_1gib_total() {
    assert_eq!(MAX_SINGLE_BLOB_BYTES, 512 * 1024 * 1024);
    assert_eq!(MAX_TOTAL_BLOB_BYTES, 1024 * 1024 * 1024);
    assert!(validate_single_blob_size(0).is_err());
    assert!(validate_single_blob_size(68_724_270).is_ok());
    assert!(validate_single_blob_size(250 * 1024 * 1024).is_ok());
    assert!(validate_single_blob_size(MAX_SINGLE_BLOB_BYTES).is_ok());
    assert!(validate_single_blob_size(MAX_SINGLE_BLOB_BYTES + 1).is_err());
}

#[test]
fn concurrent_staging_enforces_total_quota_and_orphan_staging_reclaims_space() {
    // 第一段：使用宽松 TTL 验证硬配额与外部直写超限拒绝，避免高负载 CI 下活跃 staging 误过期。
    let dir_quota = std::env::temp_dir().join(format!(
        "coda-blob-quota-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let store = MediaBlobStore::with_limits(&dir_quota, 64, 100, Duration::from_secs(60)).unwrap();

    // 1. 两个并发 staging 合计达 96B（<= 100B），继续追加 10B 必须被硬限拒绝且不写盘。
    let h1 = store.create("p1", Some("audio/mp4"), Some("m4a")).unwrap();
    let h2 = store.create("p2", Some("audio/mp4"), Some("m4a")).unwrap();
    assert_eq!(store.append("p1", &h1, &[1u8; 48]).unwrap(), 48);
    assert_eq!(store.append("p2", &h2, &[2u8; 48]).unwrap(), 48);
    let over = store.append("p2", &h2, &[3u8; 10]);
    assert!(over.is_err(), "concurrent staging exceeded total quota");

    // 2. 满额后继续占满剩余 4B，新建 staging 必须被全局配额拒绝。
    assert_eq!(store.append("p2", &h2, &[4u8; 4]).unwrap(), 52);
    assert!(store.create("p3", Some("audio/mp4"), Some("m4a")).is_err());

    // 3. 释放旧句柄后，外部直写超过剩余硬限（无 ready 可淘汰）必须拒绝并删除临时文件。
    assert!(store.discard("p1", &h1));
    assert!(store.discard("p2", &h2));
    let h_hold = store.create("p4", Some("audio/mp4"), Some("m4a")).unwrap();
    assert_eq!(store.append("p4", &h_hold, &[5u8; 50]).unwrap(), 50);
    let (h_ext, p_ext) = store
        .create_staging_with_reserve("p5", Some("audio/mp4"), Some("m4a"), 10)
        .unwrap();
    fs::write(&p_ext, &[7u8; 55]).unwrap();
    let ext_err = store.finish_external("p5", &h_ext, None);
    assert!(
        ext_err.is_err(),
        "external blob pushing staging+ready > total must fail"
    );
    assert!(!p_ext.exists(), "rejected external blob file must be deleted");
    drop(store);
    let _ = fs::remove_dir_all(&dir_quota);

    // 第二段：验证孤儿 staging 过期自动删盘回收 + LRU ready 淘汰（确定性回拨时间戳，消除 CI 抖动）。
    let dir_gc = std::env::temp_dir().join(format!(
        "coda-blob-gc-{}",
        uuid::Uuid::new_v4().simple()
    ));
    let gc_store =
        MediaBlobStore::with_limits(&dir_gc, 64, 100, Duration::from_secs(5)).unwrap();
    let g1 = gc_store.create("p1", Some("audio/mp4"), Some("m4a")).unwrap();
    let g2 = gc_store.create("p2", Some("audio/mp4"), Some("m4a")).unwrap();
    assert_eq!(gc_store.append("p1", &g1, &[1u8; 48]).unwrap(), 48);
    assert_eq!(gc_store.append("p2", &g2, &[2u8; 52]).unwrap(), 52);
    let done1 = gc_store.finish("p1", &g1).unwrap();
    let orphan_path = {
        let inner = gc_store.inner.lock().unwrap();
        inner.staging.get(&g2).unwrap().path.clone()
    };
    assert!(orphan_path.is_file());
    if !gc_store.backdate_staging_for_test(&g2, Duration::from_secs(10)) {
        std::thread::sleep(Duration::from_secs(6));
    }

    let (g3, p3) = gc_store
        .create_staging_path("p3", Some("audio/mp4"), Some("m4a"))
        .unwrap();
    assert!(
        !orphan_path.is_file(),
        "orphan staging file should be removed on GC"
    );
    fs::write(&p3, &[9u8; 60]).unwrap();
    let done3 = gc_store.finish_external("p3", &g3, None).unwrap();
    assert_eq!(done3.size, 60);
    // 48 + 60 > 100，旧的 ready (done1) 已被 LRU 回收以维持 <= 100B 总配额。
    assert!(gc_store.resolve_for_plugin("p1", &done1.url).is_none());
    assert!(gc_store.resolve_for_plugin("p3", &done3.url).is_some());

    drop(gc_store);
    let _ = fs::remove_dir_all(&dir_gc);
}
