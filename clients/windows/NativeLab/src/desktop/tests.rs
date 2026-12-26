// 桌面歌词时间轴、坐标钳制、锁定穿透与逐字水波渐变回归测试。

use super::*;

#[test]
fn follows_stage_offset_translation_toggle_and_romanization() {
    let mut m = Model::new();
    m.media.lyrics = vec![(2., "甲".into()), (5., "乙".into())];
    m.media.lyric_end = vec![5., 10.];
    m.media.position = 4.6;
    m.media.translations = vec!["第一句".into(), "第二句".into()];
    m.media.romanizations = vec!["jia".into(), "yi".into()];
    m.shell.prefs.offset = 2;
    m.shell.prefs.show_lyrics = true;
    let (text, translation, p) = current(&m);
    assert_eq!((text, translation), ("乙", "第二句"));
    assert!((p - 0.5).abs() < 0.001);
    m.media.translations[1] = "   ".into();
    assert_eq!(current(&m).1, "yi");
    m.media.romanizations[1] = "  \t ".into();
    assert_eq!(current(&m).1, "");
    m.media.romanizations[1] = "yi".into();
    m.shell.prefs.show_lyrics = false;
    assert_eq!(current(&m).1, "");
    m.shell.prefs.offset = -2;
    assert_eq!(current(&m), ("甲", "", 1.));
}

#[test]
fn invalid_lyric_end_falls_back_to_next_line_or_vocal_span() {
    let mut m = Model::new();
    m.media.lyrics = vec![(2., "一二三四".into()), (6., "五六七八".into())];
    m.media.lyric_end = vec![0., 6.];
    m.media.position = 2.68;
    let (text, _, p) = current(&m);
    assert_eq!(text, "一二三四");
    assert!((p - 0.5).abs() < 0.01, "异常结束时间不应被钳制为 0.3s: {p}");
}

#[test]
fn follows_wave_snaps_on_pause_or_line_change_and_keeps_completed_edge() {
    assert_eq!(follow(0.75, 0.2, 0.016), 0.2);
    assert_eq!(follow(0.0, 0.8, 0.016), 0.8);
    let progress = follow(0.4, 0.5, 0.016);
    assert!((0.4..0.5).contains(&progress));
    assert_eq!(next_progress(0.4, 0.5, 0.016, false, false), 0.5);
    assert_eq!(next_progress(0.8, 0.1, 0.016, true, true), 0.1);
    assert!((next_progress(0.4, 0.5, 0.016, false, true) - progress).abs() < 1e-6);

    for p in [0.01_f32, 0.5, 0.92, 0.96, 0.99, 1.0] {
        let stops = render::body_stops(p);
        for pair in stops.windows(2) {
            assert!(pair[0].0.clamp(0., 1.) <= pair[1].0.clamp(0., 1.));
        }
    }
    let almost = render::body_stops(0.95);
    assert!(
        (almost[5].1 >> 24) > 0x40 && (almost[5].1 >> 24) < 0xFF,
        "接近句末时尾部透明度应平滑过渡"
    );
    let done = render::body_stops(1.0);
    assert_eq!(done[5].1 >> 24, 0xFF, "唱完的歌词末尾不应出现透明截断");
}

#[test]
fn clamps_and_resolves_anchor_across_negative_and_disconnected_screens() {
    let work = RECT {
        left: -1920,
        top: -100,
        right: 0,
        bottom: 980,
    };
    let pos = clamp(
        POINT { x: -3000, y: 2000 },
        SIZE { cx: 420, cy: 124 },
        work,
        144,
    );
    assert_eq!((pos.x, pos.y), (-1908, 844));
    let default_anchor = resolve_anchor(None, work, 144);
    assert_eq!(default_anchor, POINT { x: -960, y: 782 });
    let clamped_saved = resolve_anchor(Some((5000, -400)), work, 144);
    assert_eq!(clamped_saved, POINT { x: 0, y: -100 });
    assert_eq!(
        anchor_from_rect(RECT {
            left: -1000,
            top: 200,
            right: -600,
            bottom: 298,
        }),
        POINT { x: -800, y: 200 }
    );
    assert_eq!(
        clamp_anchor_to_work(
            POINT { x: -2400, y: 1200 },
            SIZE { cx: 420, cy: 124 },
            work,
            144,
        ),
        POINT { x: -1908, y: 844 }
    );
}

#[test]
fn toolbar_hit_test_maps_all_five_buttons_and_drag_surface() {
    for (idx, &cx) in CENTERS.iter().enumerate() {
        assert_eq!(button_at(cx, 22.0), (idx + 1) as u8);
    }
    // 按钮间距分隔线和主歌词区均归为拖动热区。
    assert_eq!(button_at(13.5, 22.0), 6);
    assert_eq!(button_at(0.0, 62.0), 6);
    assert_eq!(button_at(-90.0, 22.0), 6);
}

#[test]
fn desktop_lock_stays_active_when_requested_and_toolbar_lock_sets_notice() {
    let mut d = Desktop::default();
    assert!(!d.locked());
    assert!(d.toggle_lock());
    assert!(d.locked());
    d.set_locked(true);
    assert!(d.locked());
    d.set_locked(false);
    assert!(!d.locked());
}

#[test]
fn quantized_progress_and_adaptive_timer_skip_empty_repaints() {
    // 极微小子像素抖动归入同一量化桶，避免无意义 60fps 空重绘。
    assert_eq!(quantize_progress(0.5000, 300.), quantize_progress(0.5004, 300.));
    assert_ne!(quantize_progress(0.50, 300.), quantize_progress(0.51, 300.));
    // 悬停过渡 16ms，稳态逐字推进 33ms，句末/句首静止间歇 120ms，暂停停表 0ms。
    assert_eq!(timer_interval_ms(true, true, 0.5, 0.5), 16);
    assert_eq!(timer_interval_ms(false, true, 0.4, 0.45), 33);
    assert_eq!(timer_interval_ms(false, true, 1.0, 1.0), 120);
    assert_eq!(timer_interval_ms(false, true, 0.0, 0.0), 120);
    assert_eq!(timer_interval_ms(false, false, 0.5, 0.5), 0);
}

#[test]
fn cursor_pos_failure_degrades_to_unhovered_without_error() {
    let denied = Err(Error::from(E_ACCESSDENIED));
    assert!(!hover_from_cursor(denied, 0, |_| true));
    assert!(!hover_from_cursor(Err(Error::from(E_ACCESSDENIED)), 2, |_| true));
    assert!(hover_from_cursor(Ok(POINT { x: 10, y: 20 }), 0, |_| true));
    assert!(!hover_from_cursor(Ok(POINT { x: 10, y: 20 }), 0, |_| false));
    assert!(hover_from_cursor(Ok(POINT { x: 10, y: 20 }), 6, |_| false));
}

#[test]
#[ignore = "需要 Windows 分层窗和 DirectWrite，始终隐藏"]
fn layered_window_draws_both_themes_and_does_not_post_quit() -> Result<()> {
    let mut win = Overlay::open(None)?;
    for dpi in [96, 144, 192] {
        let mut c = Canvas::new(dpi, 820.)?;
        assert!(c.measure("短句", "")?);
        assert_eq!((c.width, c.height), (232., 98.));
        assert!(c.measure("测试桌面歌词波峰", "测试翻译")?);
        assert_eq!(c.height, 124.);
        for light in [true, false] {
            for progress in [0., 0.01, 0.5, 1.] {
                let f = Frame {
                    progress,
                    hover: 1.,
                    unlock_alpha: 0.,
                    unlock_hover: false,
                    unlock_press: false,
                    playing: true,
                    light,
                    pressed: 2,
                    hovered: 3,
                };
                c.present(win.hwnd, POINT::default(), &f)?;
            }
        }
    }
    win.lock(true);
    assert_ne!(
        unsafe { GetWindowLongPtrW(win.hwnd, GWL_EXSTYLE) } & WS_EX_TRANSPARENT.0 as isize,
        0
    );
    win.lock(false);
    assert_eq!(
        unsafe { GetWindowLongPtrW(win.hwnd, GWL_EXSTYLE) } & WS_EX_TRANSPARENT.0 as isize,
        0
    );
    drop(win);
    let mut msg = MSG::default();
    assert!(!unsafe { PeekMessageW(&mut msg, None, WM_QUIT, WM_QUIT, PM_REMOVE) }.as_bool());
    Ok(())
}

#[test]
fn locked_dwell_shows_unlock_icon_after_400ms_and_hides_immediately_on_leave() {
    let mut dwell = LockedDwell::default();
    let t0 = Instant::now();
    // 指针在窗外时彻底静止，零显隐。
    assert!(!dwell.step(false, t0));
    assert_eq!(dwell.alpha, 0.);
    assert!(!dwell.dwelling_or_visible());

    // 指针移入后前 250ms 仍保持隐藏，等待 400ms 驻留阈值。
    assert!(dwell.step(true, t0));
    assert!(dwell.step(true, t0 + Duration::from_millis(250)));
    assert!(!dwell.shown && dwell.alpha == 0.);

    // 达到 400ms 后触发解锁图标平滑淡入并在 200ms 后完全清晰。
    assert!(dwell.step(true, t0 + Duration::from_millis(LOCKED_DWELL_MS)));
    assert!(dwell.shown);
    assert!(!dwell.step(true, t0 + Duration::from_millis(LOCKED_DWELL_MS + 200)));
    assert_eq!(dwell.alpha, 1.0);

    // 指针移出后平滑隐藏并彻底归零，恢复静止态。
    assert!(dwell.step(false, t0 + Duration::from_millis(LOCKED_DWELL_MS + 250)));
    assert!(!dwell.shown);
    assert!(!dwell.step(false, t0 + Duration::from_millis(LOCKED_DWELL_MS + 450)));
    assert_eq!(dwell.alpha, 0.0);
    assert!(!dwell.dwelling_or_visible());

    // 解锁按钮热区仅覆盖顶部居中圆形图标，其余区域保持穿透。
    assert!(unlock_button_at(0., 22.));
    assert!(unlock_button_at(14., 22.));
    assert!(!unlock_button_at(24., 22.));
    assert!(!unlock_button_at(0., 60.));
}
