// 只用内存中的待解析曲目验证切换来源、换票和退出时序，绝不打开播放设备。

use super::restore_tests::online_item;
use super::*;

#[test]
fn renewing_ticket_keeps_latest_seek_but_never_carries_it_to_another_song() {
    let dir = Fixture::new();
    let root = dir.0.join("恢复");
    let url = "http://127.0.0.1:1/api/proxy/audio?ticket=000102030405060708090a0b0c0d0e0f";
    let key = "4:demo:123";
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.importing);
    let i = m.prepare_stream(key, online_item("测试"));
    m.select(i);
    m.seek(23.25);
    drop(m);

    let mut m = Media::default();
    m.restore(root);
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.position, 23.25);
    assert!(!m.has_pending_stream());
    m.toggle();
    assert!(m.has_pending_stream());
    assert_eq!(m.take_pending_stream(), Some(0));
    assert!(!m.has_pending_stream());
    assert_eq!(m.bind_stream(key, online_item("测试"), url, ""), Some(0));
    assert_eq!(m.position, 23.25);
    m.seek(41.5);
    assert_eq!(m.bind_stream(key, online_item("测试"), url, ""), Some(0));
    assert_eq!(m.position, 41.5);
    let mut shorter = online_item("短版");
    shorter.duration = 35.;
    assert_eq!(m.bind_stream(key, shorter, url, ""), Some(0));
    assert_eq!(m.position, 35.);
    assert_eq!(
        m.bind_stream("4:demo:124", online_item("另一首"), url, ""),
        Some(1)
    );
    assert_eq!(m.position, 0.);
    assert!(!m.playing && m.player.is_none());
}

fn sample(root: PathBuf) {
    let mut m = Media::default();
    m.restore(root);
    wait(&mut m, |m| !m.importing);
    let i = m.prepare_stream("4:demo:123", online_item("旧账号"));
    let j = m.prepare_stream("8:demo:sub:123", online_item("其他来源"));
    m.enqueue(i);
    m.enqueue(j);
    m.toggle_favorite(i);
    m.toggle_favorite(j);
    let n = m.create_playlist("本机歌单").unwrap();
    m.add_to_playlist(n, i);
    m.add_to_playlist(n, j);
    m.remember();
    m.seek(16.);
}

#[test]
fn revoked_source_cannot_return_from_late_session_or_replace_new_account() {
    let dir = Fixture::new();
    let root = dir.0.join("会话");
    sample(root.clone());
    let mut m = Media::default();
    m.restore(root.clone());
    m.invalidate_source("demo");
    let fresh = m.prepare_stream("4:demo:123", online_item("新账号"));
    m.toggle_favorite(fresh);
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks[fresh].title, "新账号");
    assert_eq!(m.tracks.len(), 2);
    assert_eq!(
        m.take_restored_streams(),
        vec![(1, "demo:sub".into(), "123".into())]
    );
    assert_eq!(m.favorites, [fresh, 1]);
    assert_eq!(m.queue, [1]);
    assert_eq!(m.playlists[0].tracks, [1]);
    assert!(m.history.is_empty());
    assert_eq!((m.current, m.position, m.playing), (1, 0., false));
    m.select(fresh);
    m.toggle();
    assert!(m.has_pending_stream());
    m.invalidate_source("demo");
    assert_eq!((m.current, m.has_pending_stream()), (1, false));
    assert_eq!(m.favorites, [1]);
    drop(m);
    let data = fs::read_to_string(root.join("session.json")).unwrap();
    assert!(!data.contains("旧账号") && !data.contains("新账号"));
    assert!(data.contains("其他来源"));
}

#[test]
fn exit_during_restore_only_removes_revoked_references() {
    let dir = Fixture::new();
    for loaded in [false, true] {
        let root = dir.0.join(format!("退出-{loaded}"));
        sample(root.clone());
        let mut m = Media::default();
        m.restore(root.clone());
        if loaded {
            wait(&mut m, |m| m.pending.is_some());
        }
        assert!(m.restoring);
        m.invalidate_source("demo");
        drop(m);
        let data = fs::read_to_string(root.join("session.json")).unwrap();
        assert!(!data.contains("旧账号") && !data.contains("remote-0"));
        assert!(data.contains("其他来源"));
        let mut m = Media::default();
        m.restore(root);
        wait(&mut m, |m| !m.importing);
        assert_eq!(m.tracks.len(), 1);
        assert_eq!(m.queue, [0]);
        assert_eq!(m.favorites, [0]);
        assert_eq!(m.playlists[0].tracks, [0]);
        assert!(m.history.is_empty());
        assert_eq!((m.position, m.playing), (0., false));
    }
}

#[test]
fn sleep_timer_cancels_queued_resolution_before_dispatch() {
    let mut m = Media::default();
    let i = m.prepare_stream("4:demo:123", online_item("等待播放"));
    m.play(i);
    assert!(m.has_pending_stream());
    m.set_sleep(1);
    m.sleep = Some(Instant::now());
    assert!(m.poll_sleep());
    assert_eq!(m.take_pending_stream(), None);
    assert_eq!(m.queue, [i]);
    assert!(!m.playing && m.player.is_none());
}

#[test]
fn suspension_drops_tickets_and_late_lyrics_without_erasing_user_selections() {
    let dir = Fixture::new();
    let root = dir.0.join("暂停");
    sample(root.clone());
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.importing);
    m.toggle();
    assert!(m.has_pending_stream());
    m.apply_lyrics("[00:00]旧歌词");
    m.streams.get_mut(&0).unwrap().url = "旧请求".into();
    m.streams.get_mut(&1).unwrap().url = "其他请求".into();
    m.suspend_streams(&[0, 0, usize::MAX]);
    m.apply_lyrics("[00:00]延迟到达");
    wait(&mut m, |m| m.lyrics_task.is_none());
    assert!(m.lyrics.is_empty());
    assert_eq!(m.streams[&0].url, "");
    assert_eq!(m.streams[&1].url, "其他请求");
    assert!(!m.playing && m.player.is_none() && !m.has_pending_stream());
    assert_eq!((m.current, m.position), (0, 16.));
    assert_eq!(m.queue, [0, 1]);
    assert_eq!(m.favorites, [1, 0]);
    assert_eq!(m.playlists[0].tracks, [0, 1]);
    assert_eq!(m.history, [0]);
    m.toggle();
    assert_eq!(m.take_pending_stream(), Some(0));
    let url = "http://127.0.0.1:1/api/proxy/audio?ticket=000102030405060708090a0b0c0d0e0f";
    m.bind_stream("4:demo:123", online_item("重试"), url, "")
        .unwrap();
    m.apply_lyrics("[00:00]新歌词");
    wait(&mut m, |m| m.lyrics_task.is_none());
    assert_eq!(m.lyrics[0].1, "新歌词");
    assert_eq!(m.position, 16.);
    drop(m);
    let data = fs::read_to_string(root.join("session.json")).unwrap();
    assert!(data.contains("重试") && !data.contains("新歌词") && !data.contains("请求"));
}

#[test]
fn clear_queue_clears_duration_and_late_lyrics_across_refresh_and_restart() {
    let dir = Fixture::new();
    let root = dir.0.join("清空队列");
    let item = dir.wav("本机");
    fs::write(item.with_extension("lrc"), "[00:00]本机歌词").unwrap();
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.importing);
    m.import(vec![item.clone()]);
    wait(&mut m, |m| !m.importing && !m.lyrics.is_empty());
    m.request_lyrics();
    m.seek(1.5);
    m.clear_queue();
    m.seek(1.);
    m.toggle();
    m.import(vec![item]);
    wait(&mut m, |m| !m.importing && m.lyrics_task.is_none());
    assert!(m.queue.is_empty() && m.lyrics.is_empty());
    assert_eq!((m.position, m.duration), (0., 0.));
    drop(m);
    let saved = Session::read(&root).unwrap();
    assert!(saved.current.is_none() && saved.manual_queue && saved.queue.is_empty());
    let mut m = Media::default();
    m.restore(root);
    wait(&mut m, |m| {
        assert!(m.queue.is_empty() && m.lyrics.is_empty());
        assert_eq!((m.duration, m.position), (0., 0.));
        !m.importing
    });
    assert_eq!(m.tracks.len(), 1);
    m.enqueue(0);
    wait(&mut m, |m| !m.lyrics.is_empty());
    assert_eq!(m.duration, 3.);
    assert_eq!(m.lyrics[0].1, "本机歌词");
    assert!(!m.playing && m.player.is_none());
}

#[test]
fn explicitly_replaying_same_item_after_clear_reloads_metadata_without_late_callbacks() {
    let mut m = Media::default();
    let i = m.prepare_stream("4:demo:123", online_item("待重播"));
    m.play_list(&[i], i);
    m.apply_lyrics("[00:00]先到的歌词");
    m.clear_queue();
    m.apply_lyrics("[00:00]迟到的歌词");
    wait(&mut m, |m| m.lyrics_task.is_none());
    assert!(m.lyrics.is_empty() && m.queue.is_empty() && !m.has_pending_stream());
    assert_eq!(m.duration, 0.);
    m.play_list(&[i], i);
    assert_eq!(m.duration, 60.);
    assert_eq!(m.take_pending_stream(), Some(i));
    wait(&mut m, |m| m.lyrics_task.is_none());
    assert_eq!(m.lyrics[0].1, "先到的歌词");
}

#[test]
fn manual_favorites_persist_without_importing_account_cache() {
    let dir = Fixture::new();
    let root = dir.0.join("恢复");
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.importing);
    let cloud = m.prepare_stream("4:demo:cloud", online_item("账号收藏"));
    let saved = m.prepare_stream("4:demo:user", online_item("手选"));
    m.favorites.push(cloud);
    m.cloud_likes.insert(cloud);
    m.toggle_favorite(saved);
    drop(m);
    let session = fs::read_to_string(root.join("session.json")).unwrap();
    assert!(!session.contains("账号收藏"));
    let mut m = Media::default();
    m.restore(root);
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.favorites.len(), 1);
    assert_eq!(m.tracks[m.favorites[0]].title, "手选");
}
