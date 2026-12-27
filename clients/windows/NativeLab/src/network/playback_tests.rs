// 在票据派发前后交错切歌、暂停与旧回调，验证最后一次操作决定播放状态。

use super::*;
use crate::media::PlayMode;
use crate::model::Action;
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

fn response(m: &Model, i: usize) -> Playback {
    Playback {
        song: m.shell.streams[&i].clone(),
        url: "http://127.0.0.1:1/api/proxy/audio?ticket=000102030405060708090a0b0c0d0e0f".into(),
        lrc: String::new(),
        quality: String::new(),
        is_preview: false,
        lx: false,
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
