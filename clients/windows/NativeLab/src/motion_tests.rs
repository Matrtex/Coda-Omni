// 覆盖播放页的中断与回弹、手动歌词浏览和逐字游标临界状态。

use super::*;

fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.001, "{a} 与 {b} 超出容差");
}

#[test]
fn stage_uses_independent_fades_and_spring_timings() {
    let mut stage = Stage::default();
    assert!(!stage.open && !stage.moving());
    stage.set_open(true);
    close(stage.frame.y, 56.0);
    close(stage.frame.scale, 0.945);
    stage.tick(0.160);
    close(stage.frame.bar_opacity, 0.0);
    assert!(stage.frame.opacity < 1.0);
    stage.tick(0.030);
    close(stage.frame.y, 56.0 * (0.125 - 0.11 * 0.5));
    close(stage.frame.bar_y, 20.0);
    stage.tick(0.190);
    assert!(!stage.moving());
    close(stage.frame.opacity, 1.0);
    close(stage.frame.y, 0.0);
    close(stage.frame.scale, 1.0);
    stage.set_open(false);
    stage.tick(0.210);
    close(stage.frame.opacity, 0.0);
    assert!(stage.moving());
    stage.tick(0.081);
    close(stage.frame.bar_opacity, 1.0);
    close(stage.frame.bar_y, 0.0);
    assert!(!stage.moving());
}

#[test]
fn reversal_preserves_each_displayed_channel() {
    let mut stage = Stage::default();
    for _ in 0..20 {
        let before = stage.frame;
        stage.set_open(!stage.open);
        stage.tick(0.0);
        assert_eq!(before, stage.frame);
        stage.tick(0.053);
        assert!((0.0..=1.0).contains(&stage.frame.opacity));
        assert!((0.0..=1.0).contains(&stage.frame.bar_opacity));
    }
    stage.tick(1.0);
    assert!(!stage.open && !stage.moving());
    close(stage.frame.opacity, 0.0);
    close(stage.frame.bar_opacity, 1.0);
}

#[test]
fn drag_cancels_the_previous_animation_without_a_jump() {
    let mut stage = Stage::default();
    stage.set_open(true);
    stage.tick(0.090);
    let before = stage.frame;
    stage.drag(0.0);
    stage.tick(1.0);
    assert_eq!(stage.frame, before);
    stage.drag(50.0);
    close(stage.frame.y, before.y + 39.0);
    stage.release(false);
    stage.tick(0.300);
    assert!(stage.open && !stage.moving());
    close(stage.frame.radius, 0.0);
    close(stage.frame.scale, 1.0);
    stage.drag(210.0);
    close(stage.frame.y, 163.8);
    close(stage.frame.scale, 0.93);
    close(stage.frame.opacity, 0.88);
    close(stage.frame.radius, 19.0);
    stage.release(true);
    stage.tick(0.300);
    assert!(!stage.open && !stage.moving());
}

#[test]
fn follow_is_stable_across_refresh_rates_and_seek() {
    let mut results = vec![];
    for rate in [60, 120, 144] {
        let mut lyrics = Lyrics::default();
        for _ in 0..rate / 4 {
            let before = lyrics.offset;
            lyrics.tick(1.0 / rate as f32, 400.0, 500.0);
            assert!((before..=400.0).contains(&lyrics.offset));
        }
        results.push(lyrics.offset);
        lyrics.tick(1.0, 800.0, 500.0);
        close(lyrics.offset, 500.0);
        lyrics.tick(2.0, -30.0, 500.0);
        close(lyrics.offset, 0.0);
        assert!(!lyrics.moving());
    }
    close(results[0], results[1]);
    close(results[0], results[2]);
}

#[test]
fn manual_wheel_adds_steps_and_resumes_from_current_line() {
    let mut lyrics = Lyrics::default();
    lyrics.wheel(1.0, 93.6);
    lyrics.tick(0.03, 0.0, 900.0);
    assert!((0.0..93.6).contains(&lyrics.offset));
    lyrics.wheel(1.0, 93.6);
    lyrics.tick(1.0, 300.0, 900.0);
    close(lyrics.offset, 187.2);
    lyrics.tick(1.59, 450.0, 900.0);
    assert!(lyrics.manual && lyrics.moving());
    lyrics.tick(0.02, 450.0, 900.0);
    assert!(!lyrics.manual && lyrics.offset > 187.2 && lyrics.offset < 450.0);
    lyrics.tick(1.0, 450.0, 900.0);
    close(lyrics.offset, 450.0);
    assert!(!lyrics.moving());
}

#[test]
fn paused_lyrics_wait_for_resume_without_spinning() {
    let mut lyrics = Lyrics::default();
    lyrics.set_playing(false);
    lyrics.wheel(2.0, 68.0);
    for _ in 0..180 {
        lyrics.tick(1.0 / 60.0, 0.0, 300.0);
    }
    assert!(lyrics.manual && !lyrics.moving());
    close(lyrics.offset, 136.0);
    lyrics.set_playing(true);
    lyrics.tick(1.0, 0.0, 300.0);
    close(lyrics.offset, 0.0);
    assert!(!lyrics.manual);
}

#[test]
fn clicks_do_not_drag_and_dragging_never_times_out() {
    let mut lyrics = Lyrics::default();
    lyrics.start_drag(250.0);
    lyrics.drag(246.0, 0.010);
    lyrics.end_drag();
    assert!(!lyrics.manual);
    lyrics.start_drag(250.0);
    lyrics.drag(210.0, 0.020);
    lyrics.tick(4.0, 100.0, 200.0);
    close(lyrics.offset, 40.0);
    assert!(lyrics.manual);
    lyrics.end_drag();
    lyrics.tick(0.2, 100.0, 200.0);
    close(lyrics.offset, 40.0);
}

#[test]
fn repeated_flicks_stop_at_extent_and_reset_drops_capture() {
    let mut lyrics = Lyrics::default();
    lyrics.start_drag(120.0);
    lyrics.drag(90.0, 0.040);
    lyrics.drag(60.0, 0.020);
    lyrics.end_drag();
    lyrics.tick(0.030, 0.0, 100.0);
    assert!(lyrics.offset > 60.0);
    lyrics.tick(0.1, 0.0, 100.0);
    close(lyrics.offset, 100.0);
    lyrics.start_drag(180.0);
    lyrics.reset(10.0);
    lyrics.drag(230.0, 0.02);
    lyrics.end_drag();
    close(lyrics.offset, 10.0);
    assert!(!lyrics.manual && !lyrics.moving());
}

#[test]
fn force_focus_keeps_focal_line_sharp_and_distance_symmetric() {
    let mut lyrics = Lyrics::default();
    let (scale, opacity, blur) = lyrics.focus(0.0, true);
    close(scale, 1.14);
    close(opacity, 1.0);
    close(blur, 0.0);
    assert_eq!(lyrics.focus(-2.0, false), lyrics.focus(2.0, false));
    assert!(lyrics.focus(2.0, false).2 > 0.0);
    lyrics.wheel(1.0, 90.0);
    lyrics.tick(1.0, 0.0, 150.0);
    close(lyrics.focus(0.0, false).0, 1.08);
}

#[test]
fn line_time_and_character_feather_are_monotonic() {
    close(sung_cursor(0, 1.0, 1.0), 0.0);
    close(sung_cursor(5, -0.1, 1.0), 0.0);
    close(sung_cursor(5, 0.85, 13.0), 2.5);
    close(sung_cursor(5, 2.0, 13.0), 5.0);
    close(illumination(0, 0.5), 0.5);
    close(illumination(1, 1.0), 0.35 / 1.35);
    for index in 0..16 {
        let mut last = 0.0;
        for step in 0..=1600 {
            let now = illumination(index, step as f32 / 100.0);
            assert!((last..=1.0).contains(&now));
            last = now;
        }
        close(last, 1.0);
    }
}

#[test]
fn pending_gesture_anchors_to_latest_scroll_position() {
    let mut lyrics = Lyrics::default();
    lyrics.start_drag(200.0);
    lyrics.tick(0.1, 300.0, 400.0);
    let anchor = lyrics.offset;
    assert!(anchor > 0.0);
    lyrics.drag(190.0, 0.1);
    close(lyrics.offset, anchor + 10.0);
}

#[test]
fn suspended_frame_keeps_scroll_before_resume_deadline() {
    let mut lyrics = Lyrics::default();
    lyrics.wheel(1.0, 93.6);
    lyrics.tick(2.6, 300.0, 400.0);
    close(lyrics.offset, 93.6);
    assert!(!lyrics.manual);
    lyrics.tick(1.0, 300.0, 400.0);
    close(lyrics.offset, 300.0);
}
