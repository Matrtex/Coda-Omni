// 在票据派发前后交错切歌、暂停与旧回调，验证最后一次操作决定播放状态。

use super::*;
use crate::media::PlayMode;
use crate::model::{Action, Page};
use crate::online::{Plugin, Song};
use crate::shell::Cmd;

fn queued() -> Model {
    let mut m = Model::new();
    for id in ["a", "b", "c"] {
        let mut song = Song::default();
        song.source = "demo".into();
        song.id = id.into();
        song.duration = 180.;
        let i = m.prepare_catalog_song(song);
        m.media.enqueue(i);
    }
    m
}

#[test]
fn shuffle_first_pick_uses_visible_order_and_retraces_steps() {
    for (page, position) in [
        (Page::Album(1), 0.),
        (Page::Playlist(0), 3.99),
        (Page::Favorites, 4.),
        (Page::Search, 42.),
    ] {
        let mut m = queued();
        m.page = page;
        m.media.toggle_shuffle();
        m.shell.selection = vec![1, 0, 2];
        m.click(Action::Do(Cmd::Play(2)));
        assert_eq!(m.media.queue, [1, 0, 2]);
        m.media.seek(position);
        for (delta, expected) in [(-1, 0), (-1, 1), (-1, 2), (1, 1), (1, 0), (1, 2)] {
            m.click(Action::Step(delta));
            assert_eq!(m.index(), expected, "进度 {position}，方向 {delta}");
            assert!(m.media.waiting_for_stream());
        }
    }
}

#[test]
fn shuffle_remote_rows_use_track_identity_and_reject_late_results() {
    for page in [Page::Remote, Page::Search] {
        let mut m = queued();
        m.page = page;
        m.media.toggle_shuffle();
        m.command(Cmd::QueuePlay(1));
        m.dispatch_pending_stream();
        let old = response(&m, 1);
        m.online.songs = [2, 0, 1, 0].map(|id| m.shell.streams[&id].clone()).to_vec();
        m.online.songs[2].title = "神探".into();
        m.command(Cmd::Remote(2, false));
        assert_eq!(m.media.queue, [2, 0, 1]);
        assert_eq!(m.media.tracks[m.index()].title, "神探");
        m.click(Action::Step(-1));
        m.dispatch_pending_stream();
        m.accept_resolution(old);
        m.fail_resolution("4:demo:b", "旧请求".into());
        assert_eq!(m.index(), 0);
        assert_eq!(m.shell.resolve, Some((0, None)));
        assert!(m.shell.auto_skip.pending.is_none() && m.media.history.is_empty());
        m.click(Action::Step(1));
        assert_eq!(m.index(), 1);
        m.command(Cmd::Remote(0, false));
        m.click(Action::Step(-1));
        assert_eq!(m.index(), 1);
    }
}

#[test]
fn shuffle_resolution_failure_skips_without_creating_a_visit() {
    let mut m = queued();
    m.media.toggle_shuffle();
    m.command(Cmd::QueuePlay(1));
    m.dispatch_pending_stream();
    m.fail_resolution("4:demo:b", "解析失败".into());
    m.shell.auto_skip.pending.as_mut().unwrap().deadline = std::time::Instant::now();
    assert!(m.poll_auto_skip());
    let picked = m.index();
    assert_ne!(picked, 1);
    m.click(Action::Step(-1));
    assert_eq!(m.index(), 2 - picked);
    m.click(Action::Step(1));
    assert_eq!(m.index(), picked);
    assert!(m.media.history.is_empty());
}

#[test]
fn shuffle_does_not_inherit_visits_from_other_modes() {
    let mut m = queued();
    m.command(Cmd::QueuePlay(2));
    m.media.toggle_shuffle();
    m.click(Action::Step(-1));
    assert_eq!(m.index(), 1);
}

fn response(m: &Model, i: usize) -> Playback {
    Playback {
        song: m.shell.streams[&i].clone(),
        url: "http://127.0.0.1:1/api/proxy/audio?ticket=000102030405060708090a0b0c0d0e0f".into(),
        lrc: String::new(),
        quality: String::new(),
        quality_label: String::new(),
        actual_quality: String::new(),
        is_preview: false,
        lx: false,
        switching: false,
        options: Vec::new(),
    }
}

#[test]
fn paused_steps_lists_and_shuffle_request_exactly_one_play() {
    for mode in [
        PlayMode::RepeatAll,
        PlayMode::Sequence,
        PlayMode::RepeatOne,
        PlayMode::Shuffle,
    ] {
        let mut m = queued();
        m.media.mode = mode;
        for action in [
            Action::Step(1),
            Action::Step(-1),
            Action::Do(Cmd::QueuePlay(1)),
            Action::Do(Cmd::Play(2)),
            Action::Select(0),
        ] {
            let old = m.index();
            m.click(action);
            assert_ne!(m.index(), old);
            assert!(m.playing() && m.media.waiting_for_stream());
            assert!(!m.media.is_playback_started());
            m.dispatch_pending_stream();
            assert_eq!(m.shell.resolve, Some((m.index(), None)));
            assert_eq!(m.media.take_pending_stream(), None);
            m.click(Action::Toggle);
            assert!(!m.playing());
        }
    }
}

#[test]
fn pause_before_or_after_dispatch_rejects_late_success_and_failure_then_resumes() {
    for sent in [false, true] {
        let mut m = queued();
        m.click(Action::Step(1));
        if sent {
            m.dispatch_pending_stream();
            assert_eq!(m.shell.resolve, Some((1, None)));
        }
        m.media.seek(13.5);
        m.click(Action::Toggle);
        m.accept_resolution(response(&m, 1));
        m.fail_resolution("4:demo:b", "旧请求".into());
        m.update_online();
        assert!(!m.playing() && !m.media.has_pending_stream());
        assert!(m.shell.resolve.is_none() && m.shell.auto_skip.pending.is_none());
        assert!(m.shell.current.is_none() && m.media.history.is_empty());
        m.click(Action::Toggle);
        m.dispatch_pending_stream();
        assert_eq!(m.shell.resolve, Some((1, None)));
        assert!(m.playing() && !m.media.is_playback_started());
        assert_eq!(m.media.position, 13.5);
    }
}

#[test]
fn rapid_steps_ignore_old_track_and_sequence_boundary_keeps_live_request() {
    let mut m = queued();
    for _ in 0..50 {
        m.click(Action::Step(1));
        m.dispatch_pending_stream();
        m.click(Action::Toggle);
        m.click(Action::Toggle);
        m.click(Action::Step(-1));
        m.dispatch_pending_stream();
        m.accept_resolution(response(&m, 1));
        m.fail_resolution("4:demo:b", "旧请求".into());
        assert_eq!(m.shell.resolve, Some((0, None)));
        assert!(m.playing() && m.shell.auto_skip.pending.is_none());
    }
    m.media.mode = PlayMode::Sequence;
    m.command(Cmd::QueuePlay(2));
    m.dispatch_pending_stream();
    m.click(Action::Step(1));
    assert_eq!(m.shell.resolve, Some((2, None)));
    assert!(m.playing());
    m.fail_resolution("4:demo:c", "解析失败".into());
    assert!(!m.playing() && m.shell.resolve.is_none());
}

#[test]
fn unavailable_bridge_or_rejected_job_cannot_leave_a_false_playing_state() {
    for installed in [false, true] {
        let mut m = queued();
        if installed {
            m.online.ready = true;
            let mut plugin = Plugin::default();
            plugin.id = "demo".into();
            plugin.enabled = true;
            m.online.plugins.push(plugin);
        }
        m.click(Action::Step(1));
        m.update_online();
        assert!(!m.playing() && m.shell.resolve.is_none());
        assert!(m.shell.auto_skip.pending.is_some());
    }
}

#[test]
fn paged_queue_keeps_plugin_metadata() {
    let mut m = queued();
    m.page = Page::Remote;
    m.online.songs = vec![m.shell.streams[&0].clone()];
    m.network_command(Cmd::Remote(0, false));
    let data = serde_json::json!({"variants":[1,2]});
    let mut next = m.shell.streams[&1].clone();
    next.sync_data(data.as_object());
    m.online.songs.push(next);
    m.grow_queue();
    assert_eq!(m.media.queue, [0, 1]);
    assert_eq!(m.media.stream_data(1), data.as_object());
    assert_eq!(m.shell.streams[&1].stream_data(), data.as_object());
}
