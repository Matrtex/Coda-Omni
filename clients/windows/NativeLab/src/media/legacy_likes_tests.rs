// 用合成临时目录验证旧版 liked.json 在线收藏的按来源显式恢复、去重、重启持久化与边界保护。

use super::*;
use serde_json::{json, Value};

fn dir_snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .filter_map(|entry| {
            let item = entry.unwrap();
            item.file_type().unwrap().is_file().then(|| {
                (
                    item.file_name().to_string_lossy().into_owned(),
                    fs::read(item.path()).unwrap(),
                )
            })
        })
        .collect()
}

fn local_song(path: &std::path::Path, id: &str) -> Value {
    json!({
        "sourceId": "local",
        "localPath": path,
        "id": id,
        "title": "本地曲目",
        "artistText": "本地歌手",
        "durationMs": 3000
    })
}

fn remote_song(source: &str, id: &str, title: &str) -> Value {
    json!({
        "sourceId": source,
        "id": id,
        "title": title,
        "artistText": "作者",
        "albumName": "专辑",
        "durationMs": 180_000,
        "coverUrl": "https://cover.invalid/img.jpg?ticket=cover-secret",
        "data": {"cookie": "old-cookie", "token": "old-token"}
    })
}

#[test]
fn production_scoped_restore_persists_handled_sources_and_leaves_legacy_untouched() {
    let dir = Fixture::new();
    let old = dir.0.join("CodaOmni");
    let new = old.join("Windows");
    fs::create_dir(&old).unwrap();
    let wav = dir.wav("本地歌");
    let payload = json!([
        local_song(&wav, "win-local-1"),
        remote_song("alpha", "101", "甲一"),
        remote_song("alpha", "101", "甲一重复"),
        remote_song("alpha", "102", "甲二"),
        remote_song("beta", "201", "乙一")
    ]);
    fs::write(old.join("liked.json"), format!("\u{feff}{payload}")).unwrap();
    let before = dir_snapshot(&old);

    let mut m = Media::default();
    m.restore_upgrading(new.clone(), Some(old.clone()));
    wait(&mut m, |m| !m.importing);

    // 绝不自动合并旧版在线收藏，仅保留已确认的本地旧收藏。
    assert_eq!(m.tracks.len(), 1);
    assert_eq!(m.favorites, [0]);
    assert_eq!(m.recoverable_likes(""), 3);
    assert_eq!(m.recoverable_likes("aggregate"), 3);
    assert_eq!(m.recoverable_likes("alpha"), 2);
    assert_eq!(m.recoverable_likes("ALPHA"), 2);
    assert_eq!(m.recoverable_likes("beta"), 1);
    assert_eq!(m.recoverable_likes("gamma"), 0);
    assert_eq!(m.recoverable_likes("local"), 0);

    // 不匹配来源时返回 0 且不影响其他待恢复来源。
    assert_eq!(m.restore_old_likes("gamma"), 0);
    assert_eq!(m.recoverable_likes(""), 3);

    // 仅恢复当前选中来源 alpha，并保持与本机收藏去重。
    assert_eq!(m.restore_old_likes("alpha"), 2);
    assert_eq!(m.recoverable_likes("alpha"), 0);
    assert_eq!(m.recoverable_likes("beta"), 1);
    assert_eq!(m.recoverable_likes(""), 1);
    assert_eq!(m.favorites.len(), 3);
    assert_eq!(m.tracks[m.favorites[0]].title, "甲一");
    assert_eq!(m.tracks[m.favorites[1]].title, "甲二");
    assert_eq!(m.tracks[m.favorites[2]].path, wav);
    assert_eq!(
        m.take_restored_streams(),
        vec![
            (1, "alpha".into(), "101".into()),
            (2, "alpha".into(), "102".into()),
        ]
    );
    assert_eq!(m.queue, [0]);
    assert!(!m.playing && m.player.is_none());
    assert_eq!(m.restore_old_likes("alpha"), 0);
    drop(m);

    // 持久化文件中不能残留任何凭据、封面或票据，且原版旧目录字节不变。
    let saved = fs::read_to_string(new.join("session.json")).unwrap();
    assert!(!saved.contains("cover-secret"));
    assert!(!saved.contains("old-cookie"));
    assert!(!saved.contains("old-token"));
    assert!(!saved.contains("乙一"));
    assert_eq!(dir_snapshot(&old), before);

    // 重启后 alpha 不再提示恢复，beta 仍可显式恢复且不重复。
    let mut again = Media::default();
    again.restore_upgrading(new.clone(), Some(old.clone()));
    wait(&mut again, |m| !m.importing);
    assert_eq!(again.favorites.len(), 3);
    assert_eq!(again.recoverable_likes("alpha"), 0);
    assert_eq!(again.recoverable_likes("beta"), 1);
    assert_eq!(again.recoverable_likes(""), 1);
    assert_eq!(again.restore_old_likes(""), 1);
    assert_eq!(again.recoverable_likes(""), 0);
    assert_eq!(again.favorites.len(), 4);
    assert_eq!(again.tracks[again.favorites[0]].title, "乙一");
    drop(again);

    let mut third = Media::default();
    third.restore_upgrading(new, Some(old.clone()));
    wait(&mut third, |m| !m.importing);
    assert_eq!(third.favorites.len(), 4);
    assert_eq!(third.recoverable_likes(""), 0);
    assert_eq!(dir_snapshot(&old), before);
}

#[test]
fn respects_liked_local_restored_sources_and_promotes_cloud_likes_without_duplicates() {
    let dir = Fixture::new();
    let old = dir.0.join("CodaOmni");
    let new = old.join("Windows");
    fs::create_dir(&old).unwrap();
    let wav = dir.wav("旧本地");
    let keep_remote = remote_song("beta", "b1", "已在本地");
    fs::write(
        old.join("liked-local.json"),
        json!({
            "Songs": [local_song(&wav, "win-1"), keep_remote],
            "RestoredSources": ["Alpha"]
        })
        .to_string(),
    )
    .unwrap();
    fs::write(
        old.join("liked.json"),
        json!([
            remote_song("alpha", "a1", "已恢复过"),
            remote_song("beta", "b1", "已在本地"),
            remote_song("beta", "b2", "仅云端同步"),
            remote_song("beta", "b3", "全新旧收藏")
        ])
        .to_string(),
    )
    .unwrap();

    let mut m = Media::default();
    m.restore_upgrading(new.clone(), Some(old.clone()));
    wait(&mut m, |m| !m.importing);

    // liked-local.json 已声明恢复的 Alpha 不得再提示；beta 仍有 3 条原始候选。
    assert_eq!(m.favorites.len(), 2);
    assert_eq!(m.recoverable_likes("alpha"), 0);
    assert_eq!(m.recoverable_likes("beta"), 3);

    // 模拟 b2 仅作为临时云端红心存在，点击恢复后应转为持久本机收藏并计入新增数。
    let cloud_idx = m.prepare_stream("4:beta:b2", restore_tests::online_item("云端版本"));
    m.favorites.push(cloud_idx);
    m.cloud_likes.insert(cloud_idx);

    assert_eq!(m.restore_old_likes("beta"), 2);
    assert_eq!(m.recoverable_likes("beta"), 0);
    assert!(!m.cloud_likes.contains(&cloud_idx));
    assert_eq!(m.favorites.len(), 4);
    assert_eq!(m.tracks[cloud_idx].title, "云端版本");
    drop(m);

    // 重启后云端晋升曲目与新恢复曲目都持久化保留，不重复提示。
    let mut restarted = Media::default();
    restarted.restore_upgrading(new, Some(old));
    wait(&mut restarted, |m| !m.importing);
    assert_eq!(restarted.favorites.len(), 4);
    assert_eq!(restarted.recoverable_likes(""), 0);
}

#[test]
fn skips_unrecoverable_sanitizes_metadata_and_keeps_original_liked_json() {
    let dir = Fixture::new();
    let old = dir.0.join("CodaOmni");
    let new = old.join("Windows");
    fs::create_dir(&old).unwrap();
    let wav = dir.wav("合法本地");
    let raw = json!([
        null,
        {"id": 999, "sourceId": "alpha", "title": "坏ID"},
        {"id": "1", "sourceId": "alpha", "title": "   "},
        {"id": "2", "sourceId": "alpha", "title": "https://evil.invalid/track"},
        {"id": "3", "sourceId": "alpha", "title": "带票据?ticket=abc"},
        {"id": "4", "sourceId": "alpha", "title": "Bearer secret"},
        {"id": "5", "sourceId": "alpha", "title": "伪装本地", "localPath": wav},
        {"id": "bad/id", "sourceId": "alpha", "title": "非法斜杠"},
        {"id": "6", "sourceId": "bad source", "title": "非法来源"},
        local_song(&wav, "win-ok"),
        {
            "id": "ok-1",
            "sourceId": "alpha",
            "title": "正常\u{0007}曲目",
            "artistText": "https://img.invalid/a.jpg",
            "albumName": "字段?ticket=123",
            "durationMs": -50,
            "coverUrl": "https://cover.invalid/x.png"
        }
    ]);
    fs::write(old.join("liked.json"), raw.to_string()).unwrap();
    let before = dir_snapshot(&old);

    let mut m = Media::default();
    m.restore_upgrading(new.clone(), Some(old.clone()));
    wait(&mut m, |m| !m.importing);

    assert_eq!(m.favorites, [0]);
    assert_eq!(m.recoverable_likes("alpha"), 1);
    assert_eq!(m.restore_old_likes("alpha"), 1);
    let restored = m.favorites[0];
    assert_eq!(m.tracks[restored].title, "正常曲目");
    assert_eq!(m.tracks[restored].artist, "");
    assert_eq!(m.tracks[restored].album, "");
    assert_eq!(m.tracks[restored].duration, 0.);
    drop(m);

    assert_eq!(dir_snapshot(&old), before);
    let session = fs::read_to_string(new.join("session.json")).unwrap();
    assert!(!session.contains("ticket="));
    assert!(!session.contains("evil.invalid"));
    assert!(!session.contains("cover.invalid"));
    assert!(!session.contains("Bearer"));
}

#[test]
fn lab_mode_corrupt_session_and_logout_never_leak_legacy_likes() {
    let dir = Fixture::new();
    let old = dir.0.join("CodaOmni");
    let lab = dir.0.join("Lab");
    let prod = old.join("Windows");
    fs::create_dir(&old).unwrap();
    let wav = dir.wav("试听");
    fs::write(
        old.join("liked.json"),
        json!([
            local_song(&wav, "win-1"),
            remote_song("alpha", "1", "旧账号曲目")
        ])
        .to_string(),
    )
    .unwrap();

    // 测试版无旧目录路径时，不得读取任何旧资料，手动本地迁移也不读取在线红心。
    let mut lab_media = Media::default();
    lab_media.restore(lab.clone());
    wait(&mut lab_media, |m| !m.importing);
    assert_eq!(lab_media.recoverable_likes(""), 0);
    lab_media.migrate_legacy(old.clone());
    wait(&mut lab_media, |m| !m.importing);
    assert_eq!(lab_media.tracks.len(), 1);
    assert_eq!(lab_media.recoverable_likes(""), 0);
    assert_eq!(lab_media.restore_old_likes(""), 0);
    drop(lab_media);

    // 损坏 session.json 时阻断写盘并屏蔽恢复入口，不覆盖坏存档。
    fs::create_dir_all(&prod).unwrap();
    fs::write(prod.join("session.json"), b"{broken").unwrap();
    let mut broken = Media::default();
    broken.restore_upgrading(prod.clone(), Some(old.clone()));
    wait(&mut broken, |m| !m.importing);
    assert!(broken.block_save);
    assert_eq!(broken.recoverable_likes(""), 0);
    assert_eq!(broken.restore_old_likes(""), 0);
    drop(broken);
    assert_eq!(fs::read(prod.join("session.json")).unwrap(), b"{broken");

    // 正常升级后恢复并注销该来源，重启不得重新弹出旧账号收藏。
    fs::remove_file(prod.join("session.json")).unwrap();
    let mut prod_media = Media::default();
    prod_media.restore_upgrading(prod.clone(), Some(old.clone()));
    wait(&mut prod_media, |m| !m.importing);
    assert_eq!(prod_media.restore_old_likes("alpha"), 1);
    prod_media.invalidate_source("alpha");
    assert_eq!(prod_media.favorites, [0]);
    drop(prod_media);

    let mut after_logout = Media::default();
    after_logout.restore_upgrading(prod, Some(old));
    wait(&mut after_logout, |m| !m.importing);
    assert_eq!(after_logout.favorites, [0]);
    assert_eq!(after_logout.recoverable_likes("alpha"), 0);
    assert_eq!(after_logout.recoverable_likes(""), 0);
}

#[test]
fn pre_existing_session_still_offers_unhandled_legacy_likes_and_respects_existing_unsaved_edits() {
    let dir = Fixture::new();
    let old = dir.0.join("CodaOmni");
    let prod = old.join("Windows");
    fs::create_dir_all(&prod).unwrap();
    let wav = dir.wav("新曲目");
    let mut initial = Media::default();
    initial.restore(prod.clone());
    initial.import(vec![wav.clone()]);
    wait(&mut initial, |m| !m.importing);
    initial.toggle_favorite(0);
    drop(initial);

    // 模拟早期版本已生成 session.json，旧目录仍有未处理的 liked.json 与 liked-local.json。
    fs::write(
        old.join("liked-local.json"),
        json!({"Songs": [], "RestoredSources": ["done"]}).to_string(),
    )
    .unwrap();
    fs::write(
        old.join("liked.json"),
        json!([
            remote_song("done", "d1", "已处理"),
            remote_song("fresh", "f1", "待恢复")
        ])
        .to_string(),
    )
    .unwrap();

    let mut m = Media::default();
    m.restore_upgrading(prod.clone(), Some(old.clone()));
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.recoverable_likes("done"), 0);
    assert_eq!(m.recoverable_likes("fresh"), 1);
    // 先产生未保存的歌单改动，再执行恢复并立即退出，确认两者一起落盘。
    m.create_playlist("临时歌单");
    assert_eq!(m.restore_old_likes("fresh"), 1);
    assert_eq!(m.favorites.len(), 2);
    drop(m);

    let mut reopened = Media::default();
    reopened.restore_upgrading(prod, Some(old));
    wait(&mut reopened, |m| !m.importing);
    assert_eq!(reopened.playlists.len(), 1);
    assert_eq!(reopened.playlists[0].name, "临时歌单");
    assert_eq!(reopened.favorites.len(), 2);
    assert_eq!(reopened.recoverable_likes(""), 0);
}

#[test]
fn corrupt_legacy_files_fail_closed_without_deleting_originals_and_all_duplicate_restore_marks_done(
) {
    let dir = Fixture::new();
    let old = dir.0.join("CodaOmni");
    let prod = old.join("Windows");
    fs::create_dir(&old).unwrap();

    // 若 liked-local.json 已存在而 liked.json 损坏，主升级仍应成功且保留损坏原件。
    let existing = remote_song("alpha", "a1", "已有收藏");
    fs::write(
        old.join("liked-local.json"),
        json!({"Songs": [existing], "RestoredSources": []}).to_string(),
    )
    .unwrap();
    fs::write(old.join("liked.json"), b"{broken").unwrap();
    let mut m = Media::default();
    m.restore_upgrading(prod.clone(), Some(old.clone()));
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.favorites.len(), 1);
    assert_eq!(m.recoverable_likes(""), 0);
    drop(m);
    assert_eq!(fs::read(old.join("liked.json")).unwrap(), b"{broken");

    // 换回仅包含已有本地收藏的合法 liked.json，点击恢复新增 0 首但应记录来源防重复提示。
    fs::write(
        old.join("liked.json"),
        json!([remote_song("alpha", "a1", "已有收藏")]).to_string(),
    )
    .unwrap();
    let mut m2 = Media::default();
    m2.restore_upgrading(prod.clone(), Some(old.clone()));
    wait(&mut m2, |m| !m.importing);
    assert_eq!(m2.recoverable_likes("alpha"), 1);
    assert_eq!(m2.restore_old_likes("alpha"), 0);
    assert_eq!(m2.favorites.len(), 1);
    assert_eq!(m2.recoverable_likes("alpha"), 0);
    drop(m2);

    let mut m3 = Media::default();
    m3.restore_upgrading(prod, Some(old));
    wait(&mut m3, |m| !m.importing);
    assert_eq!(m3.recoverable_likes("alpha"), 0);
    assert_eq!(m3.favorites.len(), 1);
}
