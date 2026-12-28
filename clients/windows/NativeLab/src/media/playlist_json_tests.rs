// 验证 Windows NativeLab 歌单 JSON 统一 v1 协议、旧格式兼容、冲突合并、坏文件保护与持久化往返。

use super::playlist_json::*;
use super::Media;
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

    // 曲目重排后再导出，顺序保持一致
    assert!(media.move_playlist_track(0, 0, 2));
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
    assert_eq!(wpf.added_playlists, 0);
    assert_eq!(wpf.merged_playlists, 1);
    assert_eq!(wpf.added_songs, 1);

    let web = media
        .import_playlists_json(&read_fixture("legacy-web-local-playlists.json"))
        .unwrap();
    assert_eq!(web.added_playlists, 0);
    assert_eq!(web.merged_playlists, 1);
    assert_eq!(web.added_songs, 1);

    let android = media
        .import_playlists_json(&read_fixture("legacy-android-array.json"))
        .unwrap();
    assert_eq!(android.added_playlists, 1);
    assert_eq!(android.added_songs, 1);

    // 冲突合并保留本地原标题与既有顺序，并按序追加去重后的新曲目
    assert_eq!(media.playlists.len(), 2);
    assert_eq!(media.playlists[0].name, "夜航混合歌单");
    let exported = media.export_all_playlists_json().unwrap();
    for forbidden in [
        "SESSION=secret",
        "SUQzAwAAAA==",
        "should-be-removed",
        "tok-123",
        "ticket=",
        "private.flac",
        "stream.mp3",
        "secret.flac",
        "content://",
    ] {
        assert!(!exported.contains(forbidden), "导出不应包含敏感内容: {forbidden}");
    }

    let decoded = decode_exchange_json(&exported, 1).unwrap();
    let main_keys: Vec<String> = decoded[0].songs.iter().map(ExchangeSong::song_key).collect();
    assert_eq!(
        main_keys,
        vec![
            "source-alpha:1001",
            "source-beta:1001",
            "local:local-track-7",
            "local:win-local-9",
            "source-delta:3003"
        ]
    );

    // 幂等性验证
    let again = media
        .import_playlists_json(&read_fixture("legacy-web-local-playlists.json"))
        .unwrap();
    assert_eq!(again, PlaylistImportSummary::default());
}

#[test]
fn rejects_all_shared_invalid_cases_without_mutating_existing_playlists() {
    let mut media = Media::default();
    media
        .import_playlists_json(&read_fixture("v1-single-mixed.json"))
        .unwrap();
    let before = media.export_all_playlists_json().unwrap();

    let invalid: Value = serde_json::from_str(&read_fixture("invalid-cases.json")).unwrap();
    for case in invalid["cases"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let raw = case["raw"].as_str().unwrap();
        assert!(
            media.import_playlists_json(raw).is_err(),
            "应拒绝损坏样例: {name}"
        );
    }
    let deep = format!("{}{}", "[".repeat(70), "]".repeat(70));
    assert!(media.import_playlists_json(&deep).is_err());

    assert_eq!(
        decode_exchange_json(&media.export_all_playlists_json().unwrap(), 1).unwrap(),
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
        std::fs::write(out, &single).expect("应能写出 Rust 单歌单结果");
    }
    if let Ok(out) = std::env::var("CODA_ROUNDTRIP_OUT_ALL") {
        std::fs::write(out, &all).expect("应能写出 Rust 全部歌单结果");
    }
    assert_eq!(decode_exchange_json(&single, 1).unwrap().len(), 1);
    assert!(!decode_exchange_json(&all, 1).unwrap().is_empty());
}
