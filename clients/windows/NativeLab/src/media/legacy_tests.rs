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

#[test]
fn production_upgrade_recovers_explicit_likes_mixed_playlists_and_is_idempotent() {
    let dir = Fixture::new();
    let old = dir.0.join("CodaOmni");
    let new = old.join("Windows");
    fs::create_dir(&old).unwrap();
    let local = song(&dir.wav("曲目"), "win-one");
    let remote = json!({"id":"single","sourceId":"sample","title":"自选","artistText":"作者","durationMs":125000,
        "localPath":null,"data":{"token":"never-copy"},"coverUrl":"https://example.invalid/?ticket=secret"});
    fs::write(
        old.join("liked-local.json"),
        json!({"Songs":[remote,local,remote],"RestoredSources":[]}).to_string(),
    )
    .unwrap();
    fs::write(old.join("playlists.json"),json!([{"name":"我的歌单","songs":[local,remote]},{"name":"旧云歌单","isCloud":true,"songs":[remote]}]).to_string()).unwrap();
    fs::write(
        old.join("history.json"),
        json!([{"song":remote,"playedAt":20,"listenedMs":12000,"completed":false}]).to_string(),
    )
    .unwrap();
    let mut m = Media::default();
    m.restore_upgrading(new.clone(), Some(old.clone()));
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks.len(), 2, "{}", m.status);
    assert_eq!(m.favorites, [1, 0]);
    assert_eq!(m.history, [1]);
    assert_eq!(m.playlists.len(), 1);
    assert_eq!(m.playlists[0].tracks, [0, 1]);
    assert!(!m.playing);
    m.toggle_favorite(1);
    drop(m);
    let file = fs::read_to_string(new.join("session.json")).unwrap();
    assert!(!file.contains("ticket=") && !file.contains("never-copy"));
    let mut again = Media::default();
    again.restore_upgrading(new, Some(old));
    wait(&mut again, |m| !m.importing);
    assert_eq!(again.favorites, [0]);
    assert_eq!(again.tracks.len(), 2);
}

#[test]
fn upgrade_with_only_remote_items_does_not_restore_ambiguous_cloud_likes() {
    let dir = Fixture::new();
    let old = dir.0.join("desktop");
    fs::create_dir(&old).unwrap();
    let remote = json!({"id":"one","sourceId":"sample","title":"旧云收藏"});
    fs::write(old.join("liked.json"), json!([remote]).to_string()).unwrap();
    fs::write(
        old.join("playlists.json"),
        json!([{"name":"本机自建","songs":[remote]}]).to_string(),
    )
    .unwrap();
    let mut m = Media::default();
    m.restore_upgrading(old.join("Windows"), Some(old));
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks.len(), 1, "{}", m.status);
    assert!(m.favorites.is_empty());
    assert_eq!(m.playlists[0].tracks, [0]);
    assert!(m.queue.is_empty() && !m.playing);
}

#[test]
fn rejected_first_upgrade_does_not_write_empty_profile_on_exit() {
    let fixture = Fixture::new();
    let target = fixture.0.join("native");
    let source = fixture.0.join("legacy");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("playlists.json"), b"{").unwrap();
    let mut m = Media::default();
    m.restore_upgrading(target.clone(), Some(source.clone()));
    wait(&mut m, |m| !m.importing);
    assert!(m.block_save);
    m.import(vec![fixture.wav("试用")]);
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks.len(), 1);
    drop(m);
    assert!(!target.join("session.json").exists());
    fs::write(source.join("playlists.json"), b"[]").unwrap();
    let mut m = Media::default();
    m.restore_upgrading(target.clone(), Some(source));
    wait(&mut m, |m| !m.importing);
    assert!(!m.block_save);
    drop(m);
    assert!(target.join("session.json").is_file());
}

#[test]
fn wal_only_commit_bom_and_duplicate_names_survive_first_upgrade() {
    let dir = Fixture::new();
    let old = dir.0.join("previous");
    fs::create_dir(&old).unwrap();
    let path = dir.0.join("source.sqlite3");
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA journal_mode=WAL;PRAGMA user_version=1;
        CREATE TABLE tracks (seq INTEGER PRIMARY KEY,id TEXT,path TEXT,title TEXT,artist TEXT,album TEXT,duration_ms INTEGER);
        PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    let song = dir.wav("录音");
    db.execute(
        "INSERT INTO tracks VALUES (1,'win-new',?1,'录音','','',2000)",
        [song.to_str().unwrap()],
    )
    .unwrap();
    for ext in ["sqlite3", "sqlite3-wal"] {
        fs::copy(path.with_extension(ext), old.join(format!("library.{ext}"))).unwrap();
    }
    drop(db);
    let remote = json!({"id":"音乐+1","sourceId":"demo","title":"测试"});
    let lists = json!([{"name":"歌单","songs":[remote]},{"name":"歌单","songs":[]}]);
    fs::write(old.join("playlists.json"), format!("\u{feff}{lists}")).unwrap();
    let before = snapshot(&old);
    let mut m = Media::default();
    m.restore_upgrading(dir.0.join("new"), Some(old.clone()));
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks.len(), 2, "{}", m.status);
    assert_eq!(m.tracks[0].path, song);
    assert_eq!(m.playlists[0].tracks, [1]);
    assert_eq!(m.playlists[1].name, "歌单 (2)");
    assert_eq!(before, snapshot(&old));
}
