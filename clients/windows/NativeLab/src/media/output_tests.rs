// 输出状态机与系统播放器隔离回归测试，不打开真实音频设备。
use super::*;
use crate::media::PlayMode;
use crate::model::{Action, Model};

fn opening_track() -> (Model, Arc<SystemShared>) {
    let mut m = Model::new();
    for id in ["first", "second"] {
        let mut song = crate::online::Song::default();
        song.id = id.into();
        song.source = "demo".into();
        let i = m.prepare_catalog_song(song);
        m.media.enqueue(i);
    }
    m.click(Action::Step(1));
    assert_eq!(m.media.take_pending_stream(), Some(1));
    let shared = Arc::new(SystemShared::new());
    m.media.player = Some(Output::Windows(SystemPlayer { shared: shared.clone() }));
    (m, shared)
}

#[test]
fn failure_log_contains_only_closed_fields() {
    use coda_native::audio::{Failure, Reason, Stage};
    let failure = Failure {
        stage: Stage::Decode,
        segment: Some(330),
        reason: Reason::FrameMismatch,
        frame_delta: Some(-4096),
    };
    assert_eq!(
        failure_line(failure, 451840),
        "stage=Decode segment=Some(330) reason=FrameMismatch frame_delta=Some(-4096) position_ms=451840"
    );
    assert_eq!(
        Output::TimedOut.format_failure(1200),
        "stage=Output segment=None reason=Timeout frame_delta=None position_ms=1200"
    );
    let (sys, _) = SystemPlayer::mock();
    assert_eq!(
        sys.format_failure(1200),
        "stage=Output reason=System position_ms=1200"
    );
}

#[test]
fn only_failure_arms_countdown_before_reset() {
    for state in [ENDED, FAILED] {
        let (mut m, shared) = opening_track();
        m.media.mode = PlayMode::RepeatAll;
        shared.position_ms.store(451925, Ordering::Release);
        shared.duration_ms.store(451925, Ordering::Release);
        shared.state.store(state, Ordering::Release);
        if state == ENDED {
            // 在新曲请求解析之前检查原曲终态，避免将下一曲无来源当作本次播放失败。
            m.media.poll();
            assert_eq!(m.media.take_pending_stream(), Some(0));
            assert!(m.media.take_terminal_failure().is_none());
        } else {
            m.tick(0.01);
        }
        assert_eq!(m.media.position, 0.);
        assert_eq!(m.shell.auto_skip.pending.is_some(), state == FAILED);
        assert_eq!(m.index(), if state == FAILED { 1 } else { 0 });
        if state == FAILED {
            assert!(m.shell.toast.contains("4 秒后自动切换下一首"));
        }
    }
}

#[test]
fn shuffle_only_commits_ready_outputs_and_retraces_natural_end() {
    use crate::shell::Cmd;
    let mut m = Model::new();
    for id in ["a", "b", "c", "d", "e"] {
        let mut song = crate::online::Song::default();
        song.source = "demo".into();
        song.id = id.into();
        let i = m.prepare_catalog_song(song);
        m.media.enqueue(i);
    }
    let open = |m: &mut Model| {
        assert_eq!(m.media.take_pending_stream(), Some(m.index()));
        let shared = Arc::new(SystemShared::new());
        m.media.player = Some(Output::Windows(SystemPlayer { shared: shared.clone() }));
        shared
    };
    let ready = |m: &mut Model| {
        let shared = open(m);
        shared.state.store(READY, Ordering::Release);
        m.media.poll();
        assert!(m.media.is_playback_started());
        shared
    };
    m.media.toggle_shuffle();
    m.command(Cmd::QueuePlay(3));
    let first = ready(&mut m);
    m.command(Cmd::QueuePlay(1));
    let skipped = open(&mut m);
    m.command(Cmd::QueuePlay(4));
    assert!(first.stopped.load(Ordering::Acquire) && skipped.stopped.load(Ordering::Acquire));
    skipped.state.store(READY, Ordering::Release);
    first.state.store(ENDED, Ordering::Release);
    m.media.poll();
    assert_eq!(m.index(), 4);
    assert_eq!(m.media.history, [3]);
    skipped.state.store(FAILED, Ordering::Release);
    m.media.poll();
    assert!(m.media.shuffle.failures().is_empty() && m.media.take_terminal_failure().is_none());
    ready(&mut m);
    m.click(Action::Step(-1));
    assert_eq!(m.index(), 3);
    let replay = ready(&mut m);
    replay.state.store(ENDED, Ordering::Release);
    m.media.poll();
    assert_eq!(m.index(), 4);
    let last = ready(&mut m);
    last.state.store(ENDED, Ordering::Release);
    m.media.poll();
    assert_ne!(m.index(), 4);
    m.click(Action::Step(-1));
    assert_eq!(m.index(), 4);
    assert_eq!(m.media.history, [4, 3]);
}

#[test]
fn opening_and_ready_output_obey_last_toggle_without_starting_history_early() {
    let (mut m, shared) = opening_track();
    for n in 0..101 {
        m.click(Action::Toggle);
        assert_eq!(m.playing(), n % 2 == 1);
        assert_eq!(shared.paused.load(Ordering::Acquire), !m.playing());
    }
    shared.state.store(READY, Ordering::Release);
    m.media.poll();
    assert!(!m.playing() && !m.media.is_playback_started() && m.media.history.is_empty());
    m.click(Action::Toggle);
    m.media.poll();
    assert!(m.playing() && m.media.is_playback_started());
    assert!(!shared.paused.load(Ordering::Acquire));
    assert_eq!(m.media.history, [1]);
    m.click(Action::Toggle);
    assert!(!m.playing() && shared.paused.load(Ordering::Acquire));
}

#[test]
fn paused_open_failure_never_restarts_via_cache_or_auto_skip() {
    for cached in [false, true] {
        let (mut m, shared) = opening_track();
        m.media.cached_playback = cached.then(|| (1, "cache".into()));
        m.click(Action::Toggle);
        shared.state.store(FAILED, Ordering::Release);
        m.tick(0.01);
        assert!(!m.playing() && m.media.player.is_none());
        assert!(m.shell.resolve.is_none() && m.shell.auto_skip.pending.is_none());
        assert!(shared.stopped.load(Ordering::Acquire));
        m.click(Action::Toggle);
        assert!(m.media.has_pending_stream() && m.playing());
    }
}

#[test]
fn only_unpaused_end_advances_and_sequence_stops_at_tail() {
    for (mode, paused, target) in [
        (PlayMode::RepeatAll, false, Some(0)),
        (PlayMode::RepeatOne, false, Some(1)),
        (PlayMode::Sequence, false, None),
        (PlayMode::RepeatAll, true, None),
    ] {
        let (mut m, shared) = opening_track();
        m.media.mode = mode;
        if paused {
            m.click(Action::Toggle);
        }
        shared.state.store(ENDED, Ordering::Release);
        m.media.poll();
        assert_eq!(m.playing(), target.is_some());
        assert_eq!(m.media.take_pending_stream(), target);
        assert!(shared.stopped.load(Ordering::Acquire));
    }
}

#[test]
fn system_player_handle_drop_is_non_blocking_atomic_flip() {
    let shared = Arc::new(SystemShared::new());
    let handle = SystemPlayer {
        shared: shared.clone(),
    };
    handle.set_volume(0.6);
    handle.set_paused(true);
    handle.seek(12_345);
    let snap = handle.snapshot();
    assert_eq!(snap.state, OPENING);
    assert_eq!(snap.position_ms, 12_345);
    assert!(!shared.stopped.load(Ordering::Acquire));
    let start = Instant::now();
    drop(handle);
    assert!(shared.stopped.load(Ordering::Acquire));
    assert!(start.elapsed() < Duration::from_millis(10));
}
