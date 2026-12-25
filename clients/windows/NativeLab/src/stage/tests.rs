// 用隔离的内嵌封面静音样本与真实状态机回归检查舞台布局、抓手拖动、音量进度、逐字歌词与切歌滚动。
#[path = "inline_tests.rs"]
mod inline_tests;
#[path = "lyrics_tests.rs"]
mod lyrics_tests;
use super::{controls, layout::StageLayout, lyrics, *};
use crate::{
    media::{PlayMode, Track},
    model::{Page, ROW},
    online::QualityOption,
    shell::{Cmd, Panel},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use windows::{
    core::w,
    Win32::{Foundation::HWND, System::Com::*, UI::WindowsAndMessaging::*},
};

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
            CoUninitialize();
        }
    }
}

#[test]
fn stage_layout_anchors_quality_popover_below_badge_and_aligns_duration() {
    let layout = StageLayout::compute(1300., 840.);
    assert_eq!(layout.side, 348.);
    assert!(layout.span >= 340. && layout.span <= 354.);
    assert_eq!(layout.transport_step, 75.);
    assert_eq!(layout.transport_edge, 130.);

    let badge = layout.quality_badge(96.);
    let pop = StageLayout::quality_popover(1300., 840., 4);
    assert_eq!(pop.right - pop.left, 228.);
    assert!((pop.top - (badge.bottom + 6.)).abs() < 0.01);
    assert!(((pop.left + pop.right) * 0.5 - layout.cx).abs() < 0.01);

    let dur = layout.duration_rect("12:34");
    assert_eq!(dur.right, layout.right);
    assert!(dur.left < layout.right);

    // 紧凑窗口下音质浮层仍完整保留在舞台视口内。
    let compact = StageLayout::quality_popover(1000., 660., 8);
    assert!(compact.left >= 16. && compact.right <= 984.);
    assert!(compact.top >= 16. && compact.bottom <= 646.);
}

#[test]
fn stage_mode_glyphs_badges_and_quality_label_match_wpf() {
    assert_eq!(controls::repeat_glyph(PlayMode::RepeatAll), "\u{e8ee}");
    assert_eq!(controls::repeat_glyph(PlayMode::RepeatOne), "\u{e8ed}");
    assert_eq!(controls::repeat_glyph(PlayMode::Sequence), "\u{e8ab}");
    assert_eq!(controls::repeat_glyph(PlayMode::Shuffle), "\u{e8ee}");

    assert_eq!(controls::comment_badge_text(0), None);
    assert_eq!(controls::comment_badge_text(42).as_deref(), Some("42"));
    assert_eq!(controls::comment_badge_text(1200).as_deref(), Some("999+"));

    let mut m = Model::new();
    assert_eq!(controls::quality_badge_text(&m, false), "本地播放");
    assert!(!controls::has_quality_menu(&m, false));
    assert_eq!(controls::quality_badge_text(&m, true), "自动音质");
    assert!(!controls::has_quality_menu(&m, true));
    m.online.current_quality_id = "lossless".into();
    m.online.quality_options.push(QualityOption {
        id: "lossless".into(),
        label: "无损 FLAC".into(),
        available: true,
        selectable: true,
        ..Default::default()
    });
    assert_eq!(controls::quality_badge_text(&m, true), "无损 FLAC");
    assert!(!controls::has_quality_menu(&m, true));
    m.online.qualities.push("lossless".into());
    m.online.supports_quality_switch = true;
    assert!(controls::has_quality_menu(&m, true));
}

#[test]
fn karaoke_cursor_handles_zero_end_pre_intro_word_timing_and_interlude() {
    // 回归：普通 LRC 行尾为 0.0 时必须回退下一行起点或曲目时长，绝不能阻断逐字高亮。
    assert_eq!(
        lyrics::effective_line_end(12.0, Some(0.0), Some(16.5), 180.0),
        16.5
    );
    assert_eq!(
        lyrics::effective_line_end(12.0, Some(12.0), None, 180.0),
        180.0
    );
    assert_eq!(
        lyrics::effective_line_end(12.0, Some(15.2), Some(20.0), 180.0),
        15.2
    );
    assert_eq!(lyrics::effective_line_end(10.0, None, None, 0.0), 14.2);

    // 前奏尚未到达首句、起句 200ms 内零游标、句末间奏均保持实心聚焦色（chars）。
    assert_eq!(lyrics::karaoke_cursor(8, 2.0, 4.0, 8.0, None), 8.0);
    assert_eq!(lyrics::karaoke_cursor(8, 4.05, 4.0, 8.0, Some(0.0)), 8.0);
    assert_eq!(lyrics::karaoke_cursor(8, 9.5, 4.0, 8.0, None), 8.0);

    // 逐字时间轴在句中按真实进度单调推进。
    let mid = lyrics::karaoke_cursor(10, 5.2, 4.0, 8.0, Some(0.45));
    assert!((mid - 4.5).abs() < 1e-4);
    let later = lyrics::karaoke_cursor(10, 6.2, 4.0, 8.0, Some(0.8));
    assert!(later > mid && (later - 8.0).abs() < 1e-4);
}

#[test]
fn stage_interactions_cover_drag_seek_volume_hud_lyrics_and_track_switch() {
    let mut m = Model::fixture();
    m.click(Action::Stage);
    m.tick(0.5);
    assert!(m.stage.open && !m.stage.moving());

    // 1. 舞台进度条拖动按水滴中心可移动区间映射，端点精确贴边，松手前不提交。
    let layout = StageLayout::compute(1300., 840.);
    let seek_rect = rect(layout.x, layout.top + 61., layout.span, 22.);
    m.register(seek_rect, Action::Seek);
    let before = m.time();
    m.down(seek_rect.left + 4., seek_rect.top + 11.);
    assert_eq!(m.time(), 0.);
    m.pointer(seek_rect.right - 2., seek_rect.top + 11.);
    assert_eq!(m.time(), m.duration());
    m.up(seek_rect.right - 2., seek_rect.top + 11., true);
    assert_eq!(m.time(), before);

    // 2. 舞台音量条拖动实时生效且触发 HUD，左端归零右端满格。
    let vol_rect = layout.volume_bar;
    m.register(vol_rect, Action::Volume);
    m.down(vol_rect.left + 4., vol_rect.top + 11.);
    assert_eq!(m.media.volume(), 0.);
    m.pointer(vol_rect.right - 3., vol_rect.top + 11.);
    assert_eq!(m.media.volume(), 1.);
    m.tick(0.016);
    assert!(m.shell.micro.hud > 0.);
    m.up(vol_rect.right - 3., vol_rect.top + 11., false);

    // 3. 歌词滚轮浏览、偏移微调、切歌打断与手动浏览重置。
    m.wheel(2., 840.);
    m.tick(0.2);
    assert!(m.lyrics.manual && m.lyrics.offset > 0.);
    m.command(Cmd::Offset(1));
    assert_eq!(m.shell.prefs.offset, 1);
    assert!(!m.lyrics.manual);
    m.wheel(2., 840.);
    assert!(m.lyrics.manual);
    m.click(Action::Step(1));
    assert_eq!(m.index(), 1);
    assert_eq!(m.crossfade, 0.);
    assert!(!m.lyrics.manual);
    assert_eq!(m.lyrics.offset, m.active() as f32 * ROW);

    // 4. 顶部抓手拖动未过 96px 阈值回弹保留舞台，超过阈值平滑关闭舞台。
    let handle = rect(650. - 42., 6., 84., 26.);
    m.register(handle, Action::Grab);
    m.down(650., 19.);
    m.pointer(650., 99.);
    assert!(m.stage.frame.scale < 1. && m.stage.frame.radius > 0.);
    m.up(650., 99., false);
    m.tick(0.4);
    assert!(m.stage.open && m.stage.frame.scale == 1.);

    m.down(650., 19.);
    m.pointer(650., 125.);
    m.up(650., 125., false);
    m.tick(0.4);
    assert!(!m.stage.open);
}

#[test]
fn volume_panel_auto_collapses_after_idle_and_stays_open_while_dragging() {
    let mut m = Model::fixture();
    m.shell.bar = Some(rect(322., 772., 655., 52.));
    m.command(Cmd::Pop(Panel::Volume));
    m.tick(0.3);
    assert_eq!(m.shell.panel, Some(Panel::Volume));
    assert!(!m.shell.leaving);

    // 指针移出音量区后持续拖动，不提前收起。
    let slider = rect(820., 788., 102., 20.);
    m.register(slider, Action::Volume);
    m.down(860., 798.);
    m.pointer(100., 100.);
    for _ in 0..20 {
        m.tick(0.1);
    }
    assert_eq!(m.shell.panel, Some(Panel::Volume));
    assert!(!m.shell.leaving);

    // 松手后指针在音量区外静置超过 1.65s，自动触发平滑收起。
    m.up(100., 100., false);
    for _ in 0..22 {
        m.tick(0.1);
    }
    assert!(m.shell.leaving || m.shell.panel.is_none());
}

#[test]
fn switching_tracks_cancels_seek_preview_and_clears_stale_lyrics_offset() {
    let mut m = Model::fixture();
    m.media.tracks.push(Track {
        path: "a.wav".into(),
        title: "A".into(),
        artist: "Singer".into(),
        album: "Album".into(),
        duration: 120.,
    });
    m.media.tracks.push(Track {
        path: "b.wav".into(),
        title: "B".into(),
        artist: "Singer".into(),
        album: "Album".into(),
        duration: 180.,
    });
    m.media.queue = vec![0, 1];
    m.media.current = 0;
    m.media.duration = 120.;
    m.media.lyrics = vec![(0., "第一句".into()), (10., "第二句".into())];
    m.click(Action::Stage);
    m.tick(0.4);
    let r = rect(100., 500., 300., 22.);
    m.register(r, Action::Seek);
    m.down(200., 511.);
    m.pointer(260., 511.);
    assert!(m.time() > 50.);
    m.click(Action::Step(1));
    assert_eq!(m.index(), 1);
    assert_eq!(m.time(), 0.);
    assert!(!m.captured());
}

#[test]
#[ignore = "需要本地审计用的两首静音 WAV 及隐藏交换链，始终不打开音频设备"]
fn adaptive_backdrop_on_silent_files() -> Result<()> {
    let Some(dir) = std::env::var_os("CODA_SILENT_QA") else {
        return Ok(());
    };
    let root = PathBuf::from(dir);
    let out = std::env::var_os("CODA_QA_FRAMES").map(PathBuf::from);
    let window = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        Window(CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Stage"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1300,
            840,
            None,
            None,
            None,
            None,
        )?)
    };
    let mut scene = Scene::new(window.0, 1300, 840, 96)?;
    let mut m = Model::new();
    m.media
        .import(vec![root.join("QA-003.wav"), root.join("QA-004.wav")]);
    let start = Instant::now();
    while m.media.importing || m.lines().is_empty() {
        m.tick(0.01);
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(Duration::from_millis(3));
    }
    assert_eq!(m.count(), 2);
    m.click(Action::Stage);
    m.tick(0.50);
    let frame = |s: &mut Scene, m: &mut Model, name: &str| {
        let path = out.as_ref().map(|d| d.join(name));
        s.frame(m, path.as_deref())
    };
    for (name, bright, expected) in [
        ("QA-003.wav", false, 0.162376),
        ("QA-004.wav", true, 0.762653),
    ] {
        let id = m
            .media
            .tracks
            .iter()
            .position(|t| t.path.ends_with(name))
            .unwrap();
        m.media.select(id);
        let requested = Instant::now();
        while m.lines().is_empty() {
            m.tick(0.01);
            assert!(requested.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(!m.playing());
        m.light = !bright;
        m.media.position = 3.;
        m.lyrics.reset(m.active() as f32 * ROW);
        scene.frame(&mut m, None)?;
        let begin = Instant::now();
        while scene.p.albums.bitmap(id, true).is_none() {
            scene.p.poll_covers(&m)?;
            assert!(begin.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(2));
        }
        let lum = scene.p.albums.stage_luminance(id);
        println!("{name} luminance={lum:.4}");
        assert!((lum - expected).abs() < 0.001);
        assert_eq!(scene.p.albums.stage_light(id), bright);
        if bright {
            std::thread::sleep(Duration::from_millis(335));
            scene.p.poll_covers(&m)?;
        }
        frame(
            &mut scene,
            &mut m,
            if bright {
                "stage-light.bmp"
            } else {
                "stage-dark.bmp"
            },
        )?;
        assert_eq!(m.light, !bright);
        assert!(m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::Favorite(id))));
    }
    m.down(650., 19.);
    m.pointer(650., 89.);
    frame(&mut scene, &mut m, "stage-grab.bmp")?;
    assert!((m.stage.frame.scale - (1. - 0.14 / 6.)).abs() < 1e-5);
    m.up(650., 89., false);
    m.tick(0.5);
    scene.frame(&mut m, None)?;
    assert_eq!(m.stage.frame.scale, 1.);
    let artist = Action::Do(Cmd::Go(Page::Artist(m.index())));
    let row = m.hotspots.iter().find(|(_, a)| *a == artist).unwrap().0;
    let x = row.left + 10.;
    let y = row.top + 10.;
    m.down(x, y);
    m.up(x, y, false);
    assert_eq!(m.page, Page::Artist(m.index()));
    assert!(!m.stage.open);
    m.tick(0.5);
    m.command(Cmd::Clear);
    m.click(Action::Stage);
    m.tick(0.5);
    scene.p.poll_covers(&m)?;
    frame(&mut scene, &mut m, "stage-empty.bmp")?;
    assert_eq!(m.display_index(), usize::MAX);
    assert!(!m.playing());
    assert!(!m.hotspots.iter().any(|(_, a)| matches!(
        a,
        Action::Seek
            | Action::Lyric(_)
            | Action::Do(
                Cmd::Favorite(_)
                    | Cmd::Go(Page::Artist(_))
                    | Cmd::Pop(Panel::Quality | Panel::Comments)
            )
    )));
    Ok(())
}
