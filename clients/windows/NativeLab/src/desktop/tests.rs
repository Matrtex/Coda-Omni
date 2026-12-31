// 桌面歌词时间轴、坐标钳制、锁定穿透与逐字水波渐变回归测试。

use super::*;

pub(super) fn select_fixture(m: &mut Model, key: &str, data: &str) {
    let id = m.media.prepare_stream(
        key,
        crate::media::Track {
            title: key.into(),
            path: Default::default(),
            artist: String::new(),
            album: String::new(),
            duration: 16.,
        },
    );
    m.media.select(id);
    assert_eq!(current(m).1, "");
    m.media.apply_lyrics(data);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !m.media.lyrics_settled() {
        m.media.poll();
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
}

pub(super) fn bilingual() -> Model {
    let mut m = Model::new();
    let packet = serde_json::json!({
        "main": concat!(
            "[2000,4000](2000,1000,0)The (3000,1000,0)teapot (4000,1000,0)counts (5000,1000,0)raindrops\n",
            "[6000,3000](6000,3000,0)One blue cup\n",
            "[9000,3000](9000,3000,0)Two green cups\n",
            "[12000,4000](12000,4000,0)雨停在第三只杯沿"),
        "credits": [[0, "作词：纸茶壶"]],
        "translation": "[00:02.24]茶壶数着一颗颗雨滴\n[00:07]未对齐\n[00:09]TWO  green cups\n[00:12]Rain stops at the rim of the third cup",
        "romanization": "[00:06]wan"
    });
    select_fixture(&mut m, "茶壶", &packet.to_string());
    m
}

#[test]
fn bilingual_follows_word_timing_scrub_cancel_seek_and_track_switch() {
    let mut m = bilingual();
    assert_eq!(current(&m).0, "作词：纸茶壶");
    m.media.seek(1.999);
    assert_eq!(current(&m).1, "");
    m.media.seek(2.);
    assert_eq!(current(&m).1, "茶壶数着一颗颗雨滴");
    m.hotspots.push((crate::paint::rect(0., 0., 160., 20.), Action::Seek));
    m.down(35., 10.);
    let line = current_line(&m);
    assert_eq!(line.text, "The teapot counts raindrops");
    let word = line.span.unwrap();
    assert_eq!((word.utf16_start, word.utf16_len, word.frac), (4, 7, 0.5));
    m.pointer(65., 10.);
    assert_eq!(current(&m).0, "One blue cup");
    assert_eq!(current(&m).1, "");
    m.pointer(95., 10.);
    assert_eq!(current(&m).1, "");
    m.pointer(135., 10.);
    assert_eq!(current(&m).1, "Rain stops at the rim of the third cup");
    m.up(135., 10., true);
    assert_eq!(current(&m).1, "茶壶数着一颗颗雨滴");
    m.down(15., 10.);
    m.up(135., 10., false);
    assert_eq!(m.media.position, 13.5);
    assert_eq!(current(&m).0, "雨停在第三只杯沿");
    m.media.seek(3.5);
    assert_eq!(current_line(&m).span, Some(word));
    assert_eq!(current(&m).1, "茶壶数着一颗颗雨滴");
    let mut placement = layout::Placement::default();
    let size = SIZE { cx: 400, cy: 98 };
    assert_eq!(placement.size(&m, size, 96).cy, 124);
    select_fixture(&mut m, "单行", "[00:00]The teapot counts raindrops");
    assert_eq!(current(&m), ("The teapot counts raindrops", "", 0.));
    assert_eq!(current_line(&m).span, None);
    assert_eq!(placement.size(&m, size, 96), size);
}

#[test]
fn follows_stage_offset_and_hides_duplicates_and_romanization_without_translation() {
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
    // 普通行级 LRC（无逐字时间戳）使用 sung_cursor 恢复平滑进度覆盖（0.6s / 1.2s = 0.5）。
    assert!((p - 0.5).abs() < 1e-5, "实际进度={p}");
    m.media.translations[1] = "   ".into();
    assert_eq!(current(&m).1, "");
    m.media.translations[1] = " 乙 ".into();
    assert_eq!(current(&m).1, "");
    m.media.translations[1] = "第二句".into();
    m.shell.prefs.show_lyrics = false;
    assert_eq!(current(&m).1, "");
    m.shell.prefs.offset = -2;
    assert_eq!(current(&m), ("甲", "", 1.));
}

#[test]
fn plain_line_lrc_sweeps_smoothly_with_sung_cursor_and_clamps_to_full() {
    let mut m = Model::new();
    m.media.lyrics = vec![(2., "一二三四".into()), (6., "五六七八".into())];
    m.media.lyric_end = vec![0., 6.];
    m.media.position = 2.0;
    let start = current_line(&m);
    assert_eq!((start.text, start.span, start.progress), ("一二三四", None, 0.0));
    m.media.position = 2.68;
    let mid = current_line(&m);
    assert_eq!((mid.text, mid.span), ("一二三四", None));
    assert!((mid.progress - 0.5).abs() < 1e-5, "中段覆盖进度应约为 0.5，实际={}", mid.progress);
    m.media.position = 4.5;
    let done = current_line(&m);
    assert_eq!(done.progress, 1.0);
}

#[test]
fn desktop_lyrics_matches_stage_lyrics_state_on_loading_and_empty() {
    use crate::{media::Track, model::LyricsState, online::Song};

    let mut m = Model::new();
    m.online.ready = true;
    let mut song = Song::default();
    song.source = "alpha".into();
    song.id = "track-45".into();
    song.title = "测试曲目".into();
    let id = m.media.prepare_stream(
        "5:alpha:track-45",
        Track {
            path: std::path::PathBuf::new(),
            title: "测试曲目".into(),
            artist: "测试歌手".into(),
            album: "测试专辑".into(),
            duration: 200.0,
        },
    );
    m.media.queue = vec![id];
    m.media.current = id;
    m.shell.streams.insert(id, song.clone());

    // 1. 歌词仍在加载/未结算时，Stage 与桌面歌词同步显示“正在加载歌词…”。
    assert!(matches!(m.lyrics_state(), LyricsState::Loading(_)));
    assert_eq!(current(&m).0, "正在加载歌词…");

    // 2. 显式结算无词后，Stage 与桌面歌词同步切换为“暂无同步歌词”。
    m.online.mark_lyrics_settled_for_test(&song);
    assert!(matches!(m.lyrics_state(), LyricsState::Empty(_)));
    assert_eq!(current(&m).0, "暂无同步歌词");

    // 3. 歌词到达后立即进入 Ready 并显示正文。
    m.media.lyrics = vec![(0.0, "第一句歌词".into())];
    assert_eq!(m.lyrics_state(), LyricsState::Ready);
    assert_eq!(current(&m).0, "第一句歌词");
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
    assert_eq!(next_progress(0.92, 1., 0.016, false, true), 1.);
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
fn toolbar_hit_test_maps_classic_six_fisheye_seven_buttons_and_resize_edges() {
    for &(cx, cmd) in &TOOLBAR_CLASSIC {
        assert_eq!(button_at(cx, 22.0), cmd);
    }
    for &(cx, cmd) in &TOOLBAR_FISHEYE {
        assert_eq!(button_at_mode(cx, 22.0, true), cmd);
    }
    // 按钮间距分隔线和主歌词区均归为拖动热区。
    assert_eq!(button_at(0.0, 22.0), DRAG_CMD);
    assert_eq!(button_at_mode(-13.5, 22.0, true), DRAG_CMD);
    assert_eq!(button_at(0.0, 62.0), DRAG_CMD);
    assert_eq!(button_at(0.0, 96.0), DRAG_CMD);
    assert!(!unlock_button_at(0.0, 96.0));
    assert_eq!(button_at(-110.0, 22.0), DRAG_CMD);

    // 边缘/四角缩放热区：仅未锁定且可缩放时生效，且不抢占顶部工具条按钮。
    assert_eq!(resize_edge_at_dip(2.0, 120.0, 400.0, 300.0, true), EDGE_LEFT);
    assert_eq!(resize_edge_at_dip(398.0, 120.0, 400.0, 300.0, true), EDGE_RIGHT);
    assert_eq!(resize_edge_at_dip(60.0, 2.0, 400.0, 300.0, true), EDGE_TOP);
    assert_eq!(resize_edge_at_dip(120.0, 298.0, 400.0, 300.0, true), EDGE_BOTTOM);
    assert_eq!(resize_edge_at_dip(392.0, 292.0, 400.0, 300.0, true), EDGE_RIGHT | EDGE_BOTTOM);
    assert_eq!(resize_edge_at_dip(4.0, 4.0, 400.0, 300.0, true), EDGE_LEFT | EDGE_TOP);
    assert_eq!(resize_edge_at_dip(200.0, 22.0, 400.0, 300.0, true), 0);
    assert_eq!(resize_edge_at_dip(398.0, 298.0, 400.0, 300.0, false), 0);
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
    assert_ne!(quantize_progress(0.9999, 300.), quantize_progress(1., 300.));
    assert_ne!(quantize_progress(0.0001, 300.), quantize_progress(0., 300.));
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
fn paused_bilingual_does_not_present_again_until_translation_toggle() -> Result<()> {
    let mut m = bilingual();
    m.media.seek(4.5);
    let mut win = Overlay::open_classic(None)?;
    let (work, dpi) = monitor_work_and_dpi(win.anchor);
    // 预建画布，跳过首次显示，只对隐藏的分层窗运行与播放时相同的更新逻辑。
    win.canvas = Some(Canvas::new(dpi, layout::width_limit(work, dpi))?);
    for enabled in [true, false, true] {
        m.shell.prefs.show_lyrics = enabled;
        win.update(&m, false, 0, 0, false, false, false)?;
        let presented = win.clock;
        assert!(matches!(win.timer_ms, 32 | contrast::IDLE_MS));
        assert_eq!(win.canvas.as_ref().unwrap().height, if enabled { 124. } else { 98. });
        std::thread::sleep(Duration::from_millis(40));
        win.update(&m, false, 0, 0, false, false, false)?;
        assert_eq!(win.clock, presented);
    }
    let paused = win.frame.progress;
    m.media.playing = true;
    m.media.position += 0.2;
    win.update(&m, false, 0, 0, false, false, false)?;
    assert!(win.frame.progress > paused);
    assert_eq!(win.timer_ms, 33);
    m.media.playing = false;
    win.update(&m, false, 0, 0, false, false, false)?;
    assert!(matches!(win.timer_ms, 32 | contrast::IDLE_MS));
    select_fixture(&mut m, "普通", "[00:00]白瓷杯");
    m.media.playing = true;
    m.media.position = 0.6;
    win.update(&m, false, 0, 0, false, false, false)?;
    assert!((0.1..0.9).contains(&win.frame.progress));
    assert_eq!(win.timer_ms, 33);
    // 唱完整句估算时长后收敛到 1.0 并降频为 120ms 静息等待，不重复重绘。
    std::thread::sleep(Duration::from_millis(40));
    m.media.position = 3.0;
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.frame.progress, 1.);
    assert_eq!(win.timer_ms, 120);
    let presented = win.clock;
    m.media.position += 0.5;
    std::thread::sleep(Duration::from_millis(40));
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.clock, presented);
    Ok(())
}

#[test]
#[ignore = "需要 Windows 分层窗和 DirectWrite，始终隐藏"]
fn layered_window_draws_both_themes_and_does_not_post_quit() -> Result<()> {
    let mut win = Overlay::open_classic(None)?;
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
                    fisheye: false,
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

#[test]
#[ignore = "需要 Windows 隐藏分层窗与 DirectWrite"]
fn theme_switch_repaints_once_without_resetting_either_overlay() -> Result<()> {
    use crate::shell::DesktopLyricsPreset;
    let mut m = bilingual();
    m.media.seek(4.5);
    for style in [DesktopLyricsStyle::Classic, DesktopLyricsStyle::LeftFisheye] {
        m.shell.prefs.desktop_style = style;
        m.shell.prefs.desktop_color_preset = DesktopLyricsPreset::Silver;
        let mut win = Overlay::open(None, style, None)?;
        let (work, dpi) = monitor_work_and_dpi(win.anchor);
        match style {
            DesktopLyricsStyle::Classic => {
                win.canvas = Some(Canvas::new(dpi, layout::width_limit(work, dpi))?);
            }
            DesktopLyricsStyle::LeftFisheye => {
                win.fisheye.canvas = Some(fisheye::render::FisheyeCanvas::new_configured(
                    dpi, work, None, 1.0,
                )?);
            }
        }
        win.update(&m, false, 0, 0, false, false, false)?;
        let progress = win.frame.progress;
        for preset in DesktopLyricsPreset::ALL.into_iter().skip(1) {
            let before = win.clock;
            m.command(Cmd::DesktopColorPreset(preset));
            win.update(&m, false, 0, 0, false, false, false)?;
            let after = win.clock;
            assert!(after > before);
            assert_eq!(win.frame.progress, progress);
            std::thread::sleep(Duration::from_millis(40));
            win.update(&m, false, 0, 0, false, false, false)?;
            assert_eq!(win.clock, after, "{style:?} {preset:?}");
        }
    }
    Ok(())
}
