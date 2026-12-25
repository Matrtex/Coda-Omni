// 只用合成 WPF 目录验证迁移、崩溃恢复和初始数据保护，禁止读取安装版用户配置。

use super::*;
use serde_json::{json, Value};

fn snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|p| {
            let item = p.unwrap();
            (
                item.file_name().to_string_lossy().into_owned(),
                fs::read(item.path()).unwrap(),
            )
        })
        .collect()
}

fn song(path: &std::path::Path, id: &str) -> Value {
    json!({"sourceId":"local","localPath":path,"id":id,"artistText":"测试歌手","title":"临时文本","durationMs":3000})
}

#[test]
fn migration_restores_only_local_items_and_never_writes_to_legacy_directory() {
    let dir = Fixture::new();
    let source = dir.0.join("旧版 # 数据");
    let target = dir.0.join("新配置");
    let one = dir.wav("音频甲");
    let two = dir.wav("音频乙");
    let three = dir.wav("补录");
    let mut old = Media::default();
    old.restore(source.clone());
    old.import(vec![one.clone(), two.clone()]);
    wait(&mut old, |m| !m.importing);
    assert_eq!(old.tracks.len(), 2);
    let original = old.keys[&0].clone();
    drop(old);
    let a = song(&one, &original);
    let b = song(&two, "win-older");
    let c = song(&three, "win-pending");
    let remote = json!({"id":"123","sourceId":"cloud","title":"云端数据","localPath":one});
    fs::write(
        source.join("library.pending.jsonl"),
        format!("{}\n{{broken", json!({"Path":three,"Id":"win-pending"})),
    )
    .unwrap();
    fs::write(
        source.join("liked-local.json"),
        json!({"Songs":[a,remote,c],"RestoredSources":["cloud"]}).to_string(),
    )
    .unwrap();
    fs::write(source.join("liked.json"), json!([b]).to_string()).unwrap();
    fs::write(
        source.join("playlists.json"),
        json!([
            {"name":"手选","sourceId":"local","isCloud":false,"songs":[c,b,remote,a]},
            {"name":"云端","isCloud":true,"songs":[a]}
        ])
        .to_string(),
    )
    .unwrap();
    fs::write(
        source.join("history.json"),
        json!([
            {"song":b,"playedAt":301,"listenedMs":10,"completed":true},
            {"song":b,"playedAt":202,"listenedMs":75,"completed":false},
            {"song":remote,"playedAt":102,"listenedMs":800,"completed":true}
        ])
        .to_string(),
    )
    .unwrap();
    fs::write(
        source.join("settings.json"),
        json!({"Volume":0.36,"LoopMode":"one","ProxyPassword":"测试忽略字段"}).to_string(),
    )
    .unwrap();
    let before = snapshot(&source);
    let mut m = Media::default();
    m.restore(target.clone());
    wait(&mut m, |m| !m.importing);
    m.migrate_legacy(source.clone());
    assert!(m.migrating && m.importing);
    m.migrate_legacy(source.clone());
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks.len(), 3, "{}", m.status);
    assert_eq!(m.tracks[0].path, one);
    assert_eq!(m.tracks[1].path, two);
    assert_eq!(m.tracks[2].path, three);
    assert_eq!(m.keys[&0], original);
    assert_eq!(m.keys[&2], "win-pending");
    assert_eq!(m.favorites, [0, 2]);
    assert_eq!(m.playlists.len(), 1);
    assert_eq!(m.playlists[0].tracks, [2, 1, 0]);
    assert_eq!(m.history, [1]);
    assert_eq!(m.records.len(), 2);
    assert_eq!(m.records[0].track, 1);
    assert_eq!(m.records[1].played_at, 202);
    assert_eq!(m.records[1].listened_ms, 75);
    assert!(m.records[0].completed);
    assert_eq!(m.volume(), 0.36);
    assert_eq!(m.mode, PlayMode::RepeatOne);
    assert!(!m.playing && m.player.is_none());
    m.migrate_legacy(source.clone());
    assert!(!m.importing);
    drop(m);
    assert_eq!(snapshot(&source), before);
    let raw = fs::read_to_string(target.join("session.json")).unwrap();
    assert!(!raw.contains("测试忽略字段") && !raw.contains("云端"));
    let mut restarted = Media::default();
    restarted.restore(target);
    wait(&mut restarted, |m| !m.importing);
    assert_eq!(restarted.favorites, [0, 2]);
    assert_eq!(restarted.mode, PlayMode::RepeatOne);
    assert_eq!(restarted.records.len(), 2);
    assert!(!restarted.playing);
}

#[test]
fn fallback_manifest_migrates_offline_items_without_touching_network_or_credentials() {
    let dir = Fixture::new();
    let source = dir.0.join("旧");
    let target = dir.0.join("新");
    fs::create_dir(&source).unwrap();
    let file = dir.wav("第一首");
    let missing = dir.0.join("暂时离线.wav");
    let unsafe_share = json!({"Path":r"\\server.invalid\share\track.wav","Id":"win-ignore"});
    fs::write(
        source.join("library.paths.jsonl"),
        format!(
            "{}\n{}\n{}\n",
            json!({"Path":missing,"Id":"win-offline"}),
            unsafe_share,
            json!({"Path":file,"Id":"win-local"})
        ),
    )
    .unwrap();
    fs::write(
        source.join("liked.json"),
        json!([song(&file, "win-local"), song(&missing, "win-offline")]).to_string(),
    )
    .unwrap();
    fs::write(source.join("settings.json"), "{broken").unwrap();
    let mut m = Media::default();
    m.restore(target.clone());
    wait(&mut m, |m| !m.importing);
    m.migrate_legacy(source.clone());
    wait(&mut m, |m| !m.importing);
    assert!(m.tracks.is_empty());
    fs::write(source.join("settings.json"), r#"{"Volume":1.1}"#).unwrap();
    drop(m);
    // 模拟曲库提交成功、配置文件替换前退出。
    legacy::migrate(&target, &source).unwrap();
    fs::write(target.join("session.tmp"), "中断时的半份文件").unwrap();
    let mut m = Media::default();
    m.restore(target);
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks.len(), 2, "{}", m.status);
    assert_eq!(m.tracks[0].path, missing);
    assert_eq!(m.volume(), 1.);
    assert_eq!(m.favorites, [1, 0]);
    assert!(!m.playing);
}

#[test]
fn refuses_import_into_preexisting_or_busy_experimental_profile() {
    let dir = Fixture::new();
    let source = dir.0.join("旧");
    let target = dir.0.join("新");
    fs::create_dir(&source).unwrap();
    let file = dir.wav("唯一");
    fs::write(
        source.join("liked.json"),
        json!([song(&file, "win-1")]).to_string(),
    )
    .unwrap();
    let mut m = Media::default();
    m.restore(target);
    m.migrate_legacy(source.clone());
    assert!(!m.migrating);
    wait(&mut m, |m| !m.importing);
    m.create_playlist("已有歌单");
    m.migrate_legacy(source);
    assert!(!m.migrating && m.tracks.is_empty());
    assert_eq!(m.playlists[0].name, "已有歌单");
}
