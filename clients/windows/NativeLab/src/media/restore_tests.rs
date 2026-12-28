// 用独立临时目录复核 SQLite 重启恢复、队列编辑、无声续播和损坏文件保护。

use super::*;

fn paths(m: &Media, ids: &[usize]) -> Vec<PathBuf> {
    ids.iter().map(|&i| m.tracks[i].path.clone()).collect()
}

#[test]
fn favorite_command_round_trips_local_add_and_remove_without_playback() {
    use crate::{model::Model, shell::Cmd};
    let dir = Fixture::new();
    let root = dir.0.join("收藏");
    let mut m = Model::new();
    m.media.restore(root.clone());
    m.media.import(vec![dir.wav("静音收藏")]);
    wait(&mut m.media, |media| !media.importing);
    for (liked, text) in [(true, "已收藏（仅本地）"), (false, "已取消收藏（仅本地）")] {
        m.command(Cmd::Favorite(0));
        assert_eq!(m.shell.toast, text);
        assert!(m.shell.ttl > 0. && !m.playing());
        drop(m);
        m = Model::new();
        m.media.restore(root.clone());
        wait(&mut m.media, |media| !media.importing);
        assert_eq!(m.favorite_checked(0), liked);
        assert_eq!(m.media.favorite_meta.contains_key(&0), liked);
        assert!(!m.playing());
    }
    m.command(Cmd::Favorite(usize::MAX));
    assert_eq!(m.shell.toast, "曲目不可用，无法更改收藏");
    assert!(m.media.favorites.is_empty());
}

#[test]
fn resumes_with_stable_keys_after_restart_and_never_autoplays() {
    let dir = Fixture::new();
    let root = dir.0.join("配置");
    let input = vec![dir.wav("第一首"), dir.wav("第二首"), dir.wav("第三首")];
    let mut m = Media::default();
    m.restore(root.clone());
    m.import(input.clone());
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.queue, vec![0, 1, 2]);
    m.select(1);
    m.seek(1.234);
    m.play_next(0);
    m.toggle_favorite(2);
    m.toggle_favorite(1);
    m.remember();
    m.cycle_mode();
    m.set_volume(0.42);
    m.toggle_mute();
    let p = m.create_playlist("  测试收藏  ").unwrap();
    m.add_to_playlist(p, 2);
    m.add_to_playlist(p, 1);
    m.add_to_playlist(p, 2);
    m.rename_playlist(p, "离线列表");
    assert!(!m.playing);
    drop(m);
    assert!(root.join("library.sqlite3").is_file());
    let mut m = Media::default();
    m.restore(root);
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks[m.current].path, input[1]);
    assert_eq!(m.position, 1.234);
    assert!(!m.playing && m.player.is_none());
    assert_eq!(m.volume(), 0.);
    m.toggle_mute();
    assert_eq!(m.volume(), 0.42);
    assert_eq!(m.mode, PlayMode::Shuffle);
    assert_eq!(
        paths(&m, &m.queue),
        [input[1].clone(), input[0].clone(), input[2].clone()]
    );
    assert_eq!(paths(&m, &m.history), input[1..2]);
    assert_eq!(
        paths(&m, &m.favorites),
        [input[1].clone(), input[2].clone()]
    );
    assert_eq!(m.playlists[p].name, "离线列表");
    assert_eq!(
        paths(&m, &m.playlists[p].tracks),
        [input[2].clone(), input[1].clone()]
    );
}

#[test]
fn changes_to_sidecar_are_not_hidden_by_unchanged_audio_fingerprints() {
    let dir = Fixture::new();
    let root = dir.0.join("临时库");
    let item = dir.wav("重导");
    let lyric = item.with_extension("lrc");
    fs::write(&lyric, "[00:00]原文").unwrap();
    let mut m = Media::default();
    m.restore(root.clone());
    m.import(vec![item.clone()]);
    wait(&mut m, |m| !m.importing && m.lyrics_task.is_none());
    assert_eq!(m.lyrics[0].1, "原文");
    fs::write(&lyric, "[00:00.5]替换").unwrap();
    m.import(vec![item.clone()]);
    wait(&mut m, |m| !m.importing && m.lyrics_task.is_none());
    assert_eq!(m.lyrics[0], (0.5, "替换".into()));
    assert_eq!(m.tracks.len(), 1);
    drop(m);
    fs::remove_file(&item).unwrap();
    let mut m = Media::default();
    m.restore(root);
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks[0].path, item);
    assert!(!m.playing);
}

#[test]
fn refuses_concurrent_writer_and_preserves_corrupt_or_partial_session() {
    let dir = Fixture::new();
    let root = dir.0.join("配置");
    fs::create_dir(&root).unwrap();
    let json = root.join("session.json");
    fs::write(&json, b"{broken").unwrap();
    let mut first = Media::default();
    first.restore(root.clone());
    let mut second = Media::default();
    second.restore(root);
    assert!(second.profile.is_none());
    wait(&mut first, |m| !m.importing);
    assert!(first.block_save);
    drop(first);
    drop(second);
    assert_eq!(fs::read(&json).unwrap(), b"{broken");
}

#[test]
fn session_omits_network_ticket_metadata_and_lyrics() {
    let dir = Fixture::new();
    let root = dir.0.join("临时");
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.importing);
    m.tracks.push(Track {
        path: PathBuf::new(),
        title: "临时曲目".into(),
        artist: String::new(),
        album: String::new(),
        duration: 1.,
    });
    m.streams.insert(
        0,
        Stream {
            url: "临时网址".into(),
            lyrics: "[00:00]临时文本".into(),
            cover: String::new(),
            kind: String::new(),
            data: None,
            suspended: false,
        },
    );
    m.select(0);
    m.apply_lyrics("[00:01]临时文本");
    wait(&mut m, |m| m.lyrics_task.is_none());
    assert_eq!(m.lyrics[0].0, 1.);
    m.select(0);
    m.remember();
    m.toggle_favorite(0);
    drop(m);
    let json = fs::read_to_string(root.join("session.json")).unwrap();
    assert!(!json.contains("临时"));
}

#[test]
fn queue_mutation_mode_timer_and_playlists_keep_valid_indices() {
    let dir = Fixture::new();
    let input = vec![dir.wav("一"), dir.wav("二"), dir.wav("三")];
    let mut m = Media::default();
    m.import(input);
    wait(&mut m, |m| !m.importing);
    m.play_next(2);
    m.play_next(2);
    assert_eq!(m.queue, [0, 2, 1]);
    m.move_queue(0, 1);
    assert_eq!(m.queue, [2, 0, 1]);
    assert_eq!(m.current, 0);
    m.remove_queue(0);
    assert_eq!(m.current, 1);
    assert_eq!(m.queue, [2, 1]);
    assert_eq!(m.destination(1, true), Some(2));
    m.toggle_shuffle();
    assert_eq!(m.mode.label(), "随机播放");
    assert_eq!(m.destination(1, true), Some(2));
    m.cycle_mode();
    assert_eq!(m.destination(1, true), Some(1));
    assert_eq!(m.destination(1, false), Some(2));
    m.cycle_mode();
    assert_eq!(m.destination(1, true), None);
    m.step(-1);
    assert_eq!(m.current, 2);
    m.clear_queue();
    assert!(!m.playing && m.queue.is_empty());
    m.enqueue(1);
    m.enqueue(1);
    m.enqueue(4);
    assert_eq!(m.queue, [1]);
    m.remember();
    m.remember();
    assert_eq!(m.history, [1]);
    m.clear_history();
    assert!(m.history.is_empty());
    let p = m.create_playlist("列表").unwrap();
    assert_eq!(m.create_playlist("\t "), None);
    assert_eq!(m.create_playlist("列表"), None);
    m.add_to_playlist(p, 1);
    m.remove_from_playlist(p, 1);
    assert!(m.playlists[p].tracks.is_empty());
    m.delete_playlist(p);
    assert!(m.playlists.is_empty());
    m.set_sleep(30);
    assert_eq!(m.sleep_left(), 30);
    m.sleep = Some(Instant::now());
    m.poll();
    assert_eq!(m.sleep_left(), 0);
    assert!(!m.playing);
}

#[test]
fn late_restoration_does_not_replace_manual_selection() {
    let dir = Fixture::new();
    let root = dir.0.join("新配置");
    let mut m = Media::default();
    let files = (0..580)
        .map(|i| dir.wav(&format!("{i}")))
        .collect::<Vec<_>>();
    m.restore(root.clone());
    m.import(files.clone());
    wait(&mut m, |m| !m.importing);
    m.select(1);
    m.seek(1.25);
    drop(m);
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.tracks.is_empty());
    assert_eq!(m.tracks.len(), 256);
    m.select(16);
    m.seek(0.9);
    let item = m.tracks[16].path.clone();
    wait(&mut m, |m| !m.importing);
    assert_eq!(m.tracks.len(), 580);
    assert_eq!(paths(&m, &(0..580).collect::<Vec<_>>()), files);
    assert_eq!(paths(&m, &m.queue), files);
    assert_eq!(m.tracks[m.current].path, item);
    assert_eq!(m.position, 0.9);
    assert!(!m.playing);
    drop(m);
    let mut next = Media::default();
    next.restore(root.clone());
    wait(&mut next, |m| !m.importing);
    assert_eq!(paths(&next, &(0..580).collect::<Vec<_>>()), files);
    assert_eq!(paths(&next, &next.queue), files);
    assert_eq!(next.current, 16);
    drop(next);
    let persisted = fs::read(root.join("session.json")).unwrap();
    let mut interrupted = Media::default();
    interrupted.restore(root.clone());
    drop(interrupted);
    assert_eq!(fs::read(root.join("session.json")).unwrap(), persisted);
}

#[test]
#[ignore = "需要可用音频输出设备，只打开临时全零 WAV"]
fn silent_queue_auto_advance_and_sleep_timer_pause() {
    let dir = Fixture::new();
    let mut m = Media::default();
    m.import(vec![dir.wav("甲"), dir.wav("乙")]);
    wait(&mut m, |m| !m.importing);
    m.play_list(&[0, 0, 1, 999], 0);
    wait(&mut m, |m| m.started && m.position > 0.);
    assert_eq!(m.queue, [0, 1]);
    m.seek(2.8);
    wait(&mut m, |m| m.current == 1 && m.started);
    assert_eq!(m.history, [1, 0]);
    m.set_sleep(1);
    m.sleep = Some(Instant::now());
    m.poll();
    assert!(!m.playing);
    m.clear_queue();
}

#[test]
#[ignore = "需要 Windows 媒体功能，仅打开临时全零 WAV"]
fn system_fallback_decodes_local_silence_and_ignores_nonlocal_paths() {
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    let dir = Fixture::new();
    let file = dir.wav("空 白 #100% ");
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    assert!(Output::system(std::path::Path::new("https://invalid/track"), None).is_none());
    let mut out = Output::system(&file, None).unwrap();
    out.set_volume(0.);
    out.set_paused(true);
    out.seek(500);
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let s = out.snapshot().unwrap();
        if s.state == READY {
            assert_eq!(s.duration_ms, 3000);
            break;
        }
        assert_ne!(s.state, FAILED);
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    out.set_paused(false);
    while out.snapshot().unwrap().position_ms <= 600 {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(out);
    unsafe {
        CoUninitialize();
    }
}

pub(super) fn online_item(name: &str) -> Track {
    Track {
        path: PathBuf::from("忽略此路径"),
        title: name.into(),
        artist: "作者".into(),
        album: "专辑".into(),
        duration: 60.,
    }
}

#[test]
fn unresolved_streams_only_schedule_and_logout_is_scoped() {
    let dir = Fixture::new();
    let mut media = Media::default();
    media.import(vec![dir.wav("本地")]);
    wait(&mut media, |m| !m.importing);
    let first = media.prepare_stream("source-a:1", online_item("甲"));
    let other = media.prepare_stream("source-b:1", online_item("乙"));
    assert_eq!(media.prepare_stream("source-a:1", online_item("甲")), first);
    assert!(media.tracks[first].path.as_os_str().is_empty() && media.player.is_none());
    media.play_list(&[first, other, 0], first);
    assert!(media.waiting_for_stream() && !media.is_playback_started());
    assert_eq!(media.take_pending_stream(), Some(first));
    assert_eq!(media.take_pending_stream(), None);
    media.play(other);
    media.select(0);
    assert_eq!(media.take_pending_stream(), None);
    media.play(first);
    media.toggle_favorite(first);
    media.toggle_favorite(other);
    let p = media.create_playlist("保留").unwrap();
    media.add_to_playlist(p, first);
    media.add_to_playlist(p, 0);
    media.remember();
    media.apply_lyrics("[00:00]账户一歌词");
    media.invalidate_streams(&[0, first, 9999]);
    wait(&mut media, |m| m.lyrics_task.is_none());
    assert_eq!(media.take_pending_stream(), None);
    assert_eq!(media.queue, [other, 0]);
    assert_eq!(media.favorites, [other]);
    assert_eq!(media.playlists[p].tracks, [0]);
    assert!(media.history.is_empty() && media.lyrics.is_empty());
    assert!(!media.playing && media.streams.contains_key(&other));
    assert!(media.tracks[first].title.is_empty());
    media.play(first);
    assert!(!media.playing && media.take_pending_stream().is_none());
    media.clear_queue();
    media.play(other);
    media.clear_queue();
    assert!(media.take_pending_stream().is_none());
}

#[test]
#[ignore = "需要可用输出设备，遇到网络条目只排队，不发网络请求"]
fn automatic_advance_waits_for_bridge_instead_of_opening_empty_path() {
    let dir = Fixture::new();
    let mut m = Media::default();
    m.import(vec![dir.wav("静音")]);
    wait(&mut m, |m| !m.importing);
    let id = m.prepare_stream("source:next", online_item("待解析"));
    m.play_list(&[0, id], 0);
    wait(&mut m, |m| m.started);
    m.seek(2.85);
    wait(&mut m, |m| m.current == id);
    assert!(m.waiting_for_stream() && !m.is_playback_started());
    assert_eq!(m.take_pending_stream(), Some(id));
    assert_eq!(m.queue, [0, id]);
}

#[test]
fn restores_minimal_online_references_without_any_playable_credentials() {
    let dir = Fixture::new();
    let root = dir.0.join("独立");
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.importing);
    let i = m.prepare_stream("4:demo:123", online_item("远程歌名"));
    m.set_stream_cover(i, "https://img.example.test/cover/123.jpg");
    m.streams.get_mut(&i).unwrap().url = "http://127.0.0.1:1/api/proxy/audio?ticket=secret".into();
    m.streams.get_mut(&i).unwrap().lyrics = "临时歌词".into();
    m.select(i);
    m.toggle_favorite(i);
    let p = m.create_playlist("测试歌单").unwrap();
    m.add_to_playlist(p, i);
    drop(m);
    let data = fs::read_to_string(root.join("session.json")).unwrap();
    assert!(!data.contains("secret") && !data.contains("127.0.0.1") && !data.contains("临时歌词"));
    assert!(data.contains("https://img.example.test/cover/123.jpg"));
    let mut m = Media::default();
    m.restore(root.clone());
    wait(&mut m, |m| !m.importing);
    assert_eq!(
        m.take_restored_streams(),
        vec![(0, "demo".into(), "123".into())]
    );
    assert_eq!(m.stream_cover(0), "https://img.example.test/cover/123.jpg");
    assert!(m.take_restored_streams().is_empty());
    assert_eq!(m.favorites, [0]);
    assert_eq!(m.playlists[0].tracks, [0]);
    assert_eq!(m.tracks[0].title, "远程歌名");
    assert!(m.player.is_none() && !m.playing);
    m.toggle();
    assert_eq!(m.take_pending_stream(), Some(0));
    m.clear_queue();
    m.toggle();
    assert!(m.take_pending_stream().is_none() && m.queue.is_empty());
    m.invalidate_streams(&[0]);
    drop(m);
    let data = fs::read_to_string(root.join("session.json")).unwrap();
    assert!(!data.contains("远程歌名"));
}

#[test]
#[ignore = "仅回环 HTTP 200 与临时静音 WAV，需音频设备"]
fn bounded_loopback_ticket_without_ranges_stays_native() {
    let server = super::quality_tests::Server::new();
    let mut m = Media::default();
    m.set_volume(0.);
    m.play_stream("4:demo:123", online_item("静音"), &server.full, "")
        .unwrap();
    wait(&mut m, |m| !m.playing || m.position >= 0.15);
    assert!(m.started && m.playing && matches!(m.player, Some(Output::Native(..))));
    assert_eq!(server.count(), 1);
}

#[test]
#[ignore = "仅回环 HTTP 200 与临时静音 WAV，需 Windows 系统媒体引擎"]
fn loopback_ticket_without_length_falls_back_to_windows() {
    let server = super::quality_tests::Server::missing_length();
    assert!(Output::system(std::path::Path::new(""), Some("http://example.invalid")).is_none());
    let mut m = Media::default();
    m.set_volume(0.);
    m.play_stream("4:demo:123", online_item("静音"), &server.full, "")
        .unwrap();
    wait(&mut m, |m| !m.playing || m.position >= 0.15);
    assert!(
        m.position > 0.1 && matches!(m.player, Some(Output::Windows(_))),
        "{}，请求 {} 次",
        m.status,
        server.count()
    );
    assert!(server.count() >= 2);
}

#[test]
fn listening_threshold_counts_active_time_and_flushes_on_selection() {
    let dir = Fixture::new();
    let mut m = Media::default();
    m.import(vec![dir.wav("一"), dir.wav("二")]);
    wait(&mut m, |m| !m.importing);
    m.listened = Duration::from_millis(3999);
    m.select(1);
    assert!(m.records.is_empty());
    m.listened = Duration::from_secs(4);
    m.select(0);
    assert_eq!(m.records[0].track, 1);
    assert_eq!(m.records[0].listened_ms, 4000);
    assert!(!m.records[0].completed);
    m.listened = Duration::from_secs(8);
    m.finish_record(true);
    assert_eq!(m.records[0].track, 0);
    assert!(m.records[0].completed);
    m.clear_history();
    assert!(m.records.is_empty());
}
