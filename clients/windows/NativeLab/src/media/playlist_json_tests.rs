// 验证 Windows NativeLab 歌单 JSON 统一 v1 协议、大整数/cloud 重启保留、敏感清洗、原子写盘与失败回滚。

use super::playlist_json::*;
use super::{tests::{wait, Fixture}, Media};
use serde_json::Value;
use std::path::PathBuf;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../core/fixtures/playlist-exchange")
        .join(name)
}

fn read_fixture(name: &str) -> String {
    std::fs::read_to_string(fixture_path(name)).expect("应能读取全端共用样例")
}

#[test]
fn roundtrip_v1_single_and_all_fixtures_in_media() {
    let mut media = Media::default();
    let summary = media
        .import_playlists_json(&read_fixture("v1-single-mixed.json"))
        .expect("应成功导入 v1 单歌单样例");
    assert_eq!(summary.added_playlists, 1);
    assert_eq!(summary.added_songs, 3);
    assert_eq!(media.playlists[0].id, "pl-mixed-001");
    assert_eq!(media.playlists[0].name, "夜航混合歌单");

    let exported_single = media.export_single_playlist_json(0).unwrap();
    let parsed: Value = serde_json::from_str(&exported_single).unwrap();
    assert_eq!(parsed["schema"], PLAYLIST_EXCHANGE_SCHEMA);
    assert_eq!(parsed["schemaVersion"], PLAYLIST_EXCHANGE_VERSION);
    assert_eq!(parsed["kind"], "playlist");
    let keys: Vec<String> = decode_exchange_json(&exported_single, 1)
        .unwrap()[0]
        .songs
        .iter()
        .map(ExchangeSong::song_key)
        .collect();
    assert_eq!(
        keys,
        vec!["source-alpha:1001", "source-beta:1001", "local:local-track-7"]
    );

    // 曲目重排、重命名、移除曲目、删除歌单行为回归
    assert!(media.move_playlist_track(0, 0, 2));
    media.rename_playlist(0, "夜航重命名");
    assert_eq!(media.playlists[0].name, "夜航重命名");
    let reordered = media.export_single_playlist_json(0).unwrap();
    let reordered_keys: Vec<String> = decode_exchange_json(&reordered, 1)
        .unwrap()[0]
        .songs
        .iter()
        .map(ExchangeSong::song_key)
        .collect();
    assert_eq!(
        reordered_keys,
        vec!["source-beta:1001", "local:local-track-7", "source-alpha:1001"]
    );
    let mid_track = media.playlists[0].tracks[1];
    media.remove_from_playlist(0, mid_track);
    assert_eq!(media.playlists[0].tracks.len(), 2);
    media.delete_playlist(0);
    assert!(media.playlists.is_empty());

    // 导出全部歌单（含空歌单）
    let mut all_media = Media::default();
    all_media
        .import_playlists_json(&read_fixture("v1-all-playlists.json"))
        .unwrap();
    assert_eq!(all_media.playlists.len(), 2);
    let exported_all = all_media.export_all_playlists_json().unwrap();
    let parsed_all: Value = serde_json::from_str(&exported_all).unwrap();
    assert_eq!(parsed_all["kind"], "playlists");
    assert_eq!(decode_exchange_json(&exported_all, 1).unwrap().len(), 2);
}

#[test]
fn imports_legacy_wpf_web_android_merges_idempotently_and_strips_secrets() {
    let mut media = Media::default();
    media
        .import_playlists_json(&read_fixture("v1-single-mixed.json"))
        .unwrap();

    let wpf = media
        .import_playlists_json(&read_fixture("legacy-wpf-playlists.json"))
        .unwrap();
    assert_eq!((wpf.added_playlists, wpf.merged_playlists, wpf.added_songs), (0, 1, 1));

    let web = media
        .import_playlists_json(&read_fixture("legacy-web-local-playlists.json"))
        .unwrap();
    assert_eq!((web.added_playlists, web.merged_playlists, web.added_songs), (0, 1, 1));

    let android = media
        .import_playlists_json(&read_fixture("legacy-android-array.json"))
        .unwrap();
    assert_eq!((android.added_playlists, android.added_songs), (1, 1));

    assert_eq!(media.playlists.len(), 2);
    assert_eq!(media.playlists[0].name, "夜航混合歌单");
    let exported = media.export_all_playlists_json().unwrap();
    for forbidden in [
        "SESSION=secret", "SUQzAwAAAA==", "should-be-removed", "tok-123",
        "ticket=", "private.flac", "stream.mp3", "secret.flac", "content://",
    ] {
        assert!(!exported.contains(forbidden), "导出不应包含敏感内容: {forbidden}");
    }

    let decoded = decode_exchange_json(&exported, 1).unwrap();
    let main_keys: Vec<String> = decoded[0].songs.iter().map(ExchangeSong::song_key).collect();
    assert_eq!(
        main_keys,
        vec![
            "source-alpha:1001", "source-beta:1001", "local:local-track-7",
            "local:win-local-9", "source-delta:3003"
        ]
    );

    let again = media
        .import_playlists_json(&read_fixture("legacy-web-local-playlists.json"))
        .unwrap();
    assert_eq!(again, PlaylistImportSummary::default());
}

#[test]
fn preserves_cloud_and_song_same_bigint_id_across_restart_and_strips_url_and_nested_leaks() {
    let dir = Fixture::new();
    let root = dir.0.join("cloud-restart");
    let mut media = Media::default();
    media.restore(root.clone());
    wait(&mut media, |m| !m.importing);

    let summary = media
        .import_playlists_json(&read_fixture("v1-cloud-bigint-edge.json"))
        .expect("应成功导入并同步落盘 cloud+大整数样例");
    assert_eq!((summary.added_playlists, summary.added_songs), (1, 3));
    assert!(root.join("session.json").is_file(), "导入返回成功前须确认 session.json 已落盘");

    // 模拟进程重启并验证 cloud 与 song 同大整数 ID 均完整保留且不合并冲突
    drop(media);
    let mut restarted = Media::default();
    restarted.restore(root.clone());
    wait(&mut restarted, |m| !m.importing);
    assert_eq!(restarted.playlists.len(), 1);
    assert_eq!(restarted.playlists[0].tracks.len(), 3);
    let exported = restarted.export_single_playlist_json(0).unwrap();
    let decoded = decode_exchange_json(&exported, 1).unwrap();
    let sigs: Vec<String> = decoded[0]
        .songs
        .iter()
        .map(|s| format!("{}:{}:{}", s.kind.as_deref().unwrap_or(""), s.source_id, s.id))
        .collect();
    assert_eq!(
        sigs,
        vec![
            "song:source-alpha:9007199254740993",
            "cloud:source-alpha:9007199254740993",
            "song:source-beta:18446744073709551615",
        ]
    );

    // 验证 URL userinfo、敏感查询与递归 extra 路径/签名/JWT 彻底清洗
    restarted
        .import_playlists_json(&read_fixture("legacy-bigint-and-leaks.json"))
        .unwrap();
    let exported_all = restarted.export_all_playlists_json().unwrap();
    for forbidden in [
        "user:pass@", "hunter2", "X-Amz-Signature", "secretvkey", "deadbeef99",
        "alice", "private.flac", "private.mp3", "abcdef123456", "signaturePayloadXYZ",
        "/api/proxy/", "D:\\Secret", "leak999", "/storage/emulated", "/tmp/hidden.flac",
        "ak-secret", "emptyAfterStrip",
    ] {
        assert!(!exported_all.contains(forbidden), "导出残留敏感泄漏: {forbidden}");
    }
    let clean_pl = decode_exchange_json(&exported_all, 1)
        .unwrap()
        .into_iter()
        .find(|p| p.id == "pl-leak-bigint-001")
        .unwrap();
    assert_eq!(clean_pl.cover_url, None);
    assert_eq!(clean_pl.songs[0].id, "9007199254740993");
    assert_eq!(clean_pl.songs[1].id, "18446744073709551615");
    assert_eq!(clean_pl.songs[0].cover_url, None);
    assert_eq!(
        clean_pl.songs[1].cover_url.as_deref(),
        Some("https://example.invalid/covers/clean.jpg?param=300y300")
    );
}

#[test]
fn rejects_invalid_cases_16mib_and_preserves_original_on_write_failure() {
    let dir = Fixture::new();
    let root = dir.0.join("write-fail");
    let mut media = Media::default();
    media.restore(root.clone());
    wait(&mut media, |m| !m.importing);
    media
        .import_playlists_json(&read_fixture("v1-single-mixed.json"))
        .unwrap();
    let before = media.export_all_playlists_json().unwrap();

    let invalid: Value = serde_json::from_str(&read_fixture("invalid-cases.json")).unwrap();
    for case in invalid["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let raw = case["raw"].as_str().unwrap();
        assert!(media.import_playlists_json(raw).is_err(), "应拒绝损坏样例: {name}");
    }
    let deep = format!("{}{}", "[".repeat(70), "]".repeat(70));
    assert!(media.import_playlists_json(&deep).is_err());

    // 16 MiB 体积上限边界保护
    let oversized = format!(
        "{}{}",
        r#"{"schema":"coda-omni.playlist-exchange","schemaVersion":1,"kind":"playlists","exportedAt":1,"playlists":[]}"#,
        " ".repeat(PLAYLIST_EXCHANGE_MAX_BYTES)
    );
    assert!(media.import_playlists_json(&oversized).is_err());

    // 导出目标为已存在目录时原子写盘失败，不破坏其他文件；目标为已有文件时原子替换成功
    let target_dir = dir.0.join("dir-target");
    std::fs::create_dir_all(&target_dir).unwrap();
    assert!(media.export_playlists_file(None, &target_dir).is_err());
    let export_file = dir.0.join("out.json");
    std::fs::write(&export_file, "old-content").unwrap();
    assert_eq!(media.export_playlists_file(None, &export_file).unwrap(), 1);
    assert!(std::fs::read_to_string(&export_file).unwrap().contains("pl-mixed-001"));

    // 模拟损坏 session 导致不可写（block_save），导入必须拒绝且不污染原文件
    drop(media);
    let orig_session = std::fs::read_to_string(root.join("session.json")).unwrap();
    std::fs::write(root.join("session.json"), "{corrupt").unwrap();
    let mut locked = Media::default();
    locked.restore(root.clone());
    wait(&mut locked, |m| !m.importing);
    assert!(locked.import_playlists_json(&read_fixture("v1-all-playlists.json")).is_err());
    assert!(locked.playlists.is_empty());
    assert_eq!(std::fs::read_to_string(root.join("session.json")).unwrap(), "{corrupt");

    // 恢复原 session 后内容完整无损
    drop(locked);
    std::fs::write(root.join("session.json"), orig_session).unwrap();
    let mut recovered = Media::default();
    recovered.restore(root);
    wait(&mut recovered, |m| !m.importing);
    assert_eq!(
        decode_exchange_json(&recovered.export_all_playlists_json().unwrap(), 1).unwrap(),
        decode_exchange_json(&before, 1).unwrap()
    );
}

#[test]
fn cross_platform_handoff_roundtrip_hook() {
    let raw = match std::env::var("CODA_ROUNDTRIP_IN") {
        Ok(p) => std::fs::read_to_string(&p).expect("应能读取跨端输入 JSON"),
        Err(_) => read_fixture("v1-single-mixed.json"),
    };
    let mut media = Media::default();
    media.import_playlists_json(&raw).expect("Rust 端应能无损导入跨端 JSON");
    let single = media.export_single_playlist_json(0).expect("Rust 端应能导出单歌单 JSON");
    let all = media.export_all_playlists_json().expect("Rust 端应能导出全部歌单 JSON");
    if let Ok(out) = std::env::var("CODA_ROUNDTRIP_OUT_SINGLE") {
        write_atomic_file_synced(std::path::Path::new(&out), single.as_bytes()).expect("应能写出 Rust 单歌单结果");
    }
    if let Ok(out) = std::env::var("CODA_ROUNDTRIP_OUT_ALL") {
        write_atomic_file_synced(std::path::Path::new(&out), all.as_bytes()).expect("应能写出 Rust 全部歌单结果");
    }
    assert_eq!(decode_exchange_json(&single, 1).unwrap().len(), 1);
    assert!(!decode_exchange_json(&all, 1).unwrap().is_empty());
}
