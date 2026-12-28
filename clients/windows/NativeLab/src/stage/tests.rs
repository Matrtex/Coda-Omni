// 用隔离的内嵌封面静音样本与真实状态机回归检查舞台布局、抓手拖动、音量进度、逐字歌词与切歌滚动。
#[path = "inline_tests.rs"]
mod inline_tests;
#[path = "lyrics_tests.rs"]
mod lyrics_tests;
use super::{
    controls,
    droplet::{viscous_pose, DropletState, StageDroplet},
    layout::StageLayout,
    lyrics, *,
};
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
fn stage_layout_b3_enlarges_cover_aligns_bottom_dock_and_clamps_droplets() {
    // 1. 标准桌面 (1280×720 / 1300×840)：封面放大至 408px，歌词保持 1.0x，底部进度条/三栏裸控沿统一版心对齐且与右栏零重叠。
    let hd = StageLayout::compute(1280., 720.);
    assert_eq!(hd.lyric_scale, 1.0);
    assert_eq!(hd.cover.left, hd.body_left);
    let layout = StageLayout::compute(1300., 840.);
    assert_eq!(layout.side, 408.);
    assert_eq!(layout.lyric_scale, 1.0);
    assert_eq!(layout.cover.left, layout.body_left);
    assert_eq!(layout.span, layout.side);
    assert!(layout.right_column(840.).bottom <= layout.progress_bar.top);
    assert!(layout.viewport.bottom <= layout.progress_bar.top);
    assert!(layout.progress_bar.left > layout.time_left.right);
    assert!(layout.progress_bar.right < layout.duration_rect("12:34").left);
    assert!(layout.volume_trigger.right < layout.tools_trigger.left);

    // 音质水珠浮层向上锚定在进度条时间戳上方 10 DIP；音量与工具水珠锚定在触发点上方 12 DIP，且完整位于视口内。
    let q_pop = StageLayout::quality_popover(1300., 840., 4);
    assert_eq!(q_pop.right - q_pop.left, 224.);
    assert!((q_pop.bottom - (layout.progress_y - 10.)).abs() < 0.01);
    assert!(q_pop.bottom <= layout.time_left.top - 9.5);
    assert!((q_pop.left - layout.body_left).abs() < 0.01);

    let v_pop = layout.volume_droplet(1300., 840.);
    assert_eq!(v_pop.right - v_pop.left, 52.);
    assert_eq!(v_pop.bottom - v_pop.top, 152.);
    assert!((v_pop.bottom - (layout.volume_trigger.top - 12.)).abs() < 0.01);

    let t_pop = layout.tools_droplet(1300., 840.);
    assert_eq!(t_pop.right - t_pop.left, 288.);
    assert_eq!(t_pop.bottom - t_pop.top, 132.);
    assert!((t_pop.right - layout.tools_trigger.right).abs() < 0.01);
    assert!((t_pop.bottom - (layout.tools_trigger.top - 12.)).abs() < 0.01);

    let dur = layout.duration_rect("12:34");
    assert_eq!(dur.right, layout.body_right);
    assert!(dur.left < layout.body_right);

    // 2. 紧凑窗口 (900×640) 与宽屏全屏 (1920×1080)：宽屏放宽底控与封面、收拢上栏对称视觉版心并放大歌词字号，音质浮层避开曲名区与进度条时间戳。
    let wide = StageLayout::compute(1920., 1080.);
    assert!(wide.body_right - wide.body_left > 1450. && wide.body_right - wide.body_left <= 1680.);
    assert!(wide.side > 480. && wide.side <= 540.);
    assert!(wide.lyric_scale > 1.15 && wide.lyric_scale <= 1.20);
    assert!(wide.cover.left > wide.body_left && wide.end_x < wide.body_right);
    assert!(((wide.cover.left + wide.end_x) * 0.5 - 960.).abs() < 0.5);
    let wide_qp = StageLayout::quality_popover(1920., 1080., 6);
    assert!(wide_qp.top >= wide.top + 54. + 7., "宽屏音质浮层应让开封面底缘与曲名区");
    assert!(wide_qp.bottom <= wide.time_left.top - 9.5, "音质浮层不得遮挡进度条左侧时间");
    for (w, h) in [(900., 640.), (1920., 1080.)] {
        let l = StageLayout::compute(w, h);
        assert!(l.side >= 260. && l.side <= 540.);
        let qp = StageLayout::quality_popover(w, h, 8);
        let vp = l.volume_droplet(w, h);
        let tp = l.tools_droplet(w, h);
        for pop in [qp, vp, tp] {
            assert!(pop.left >= 16. && pop.right <= w - 16.);
            assert!(pop.top >= 16. && pop.bottom <= h - 16.);
        }
    }
}

#[test]
fn droplet_state_is_mutually_exclusive_bounded_and_returns_to_idle_sleep() {
    let mut state = DropletState::default();
    assert!(!state.visible() && !state.moving());

    // 展开约 320ms 有界弹性动画，结束后 moving() 立即归零以回归 WaitMessage() 休眠。
    state.toggle(StageDroplet::Tools);
    assert_eq!(state.active, Some(StageDroplet::Tools));
    state.tick(0.016);
    assert!(state.moving() && state.progress.v > 0.);
    for _ in 0..25 {
        state.tick(0.016);
    }
    assert!(!state.moving(), "水珠完全展开后必须停止动画以保证 0% 闲置 GPU");
    assert!((state.progress.v - 1.0).abs() < 1e-4);
    assert!((state.fade.v - 1.0).abs() < 1e-4);

    // 互斥切换：点开音量水珠立即替换工具水珠并重新执行有界展开。
    state.toggle(StageDroplet::Volume);
    assert_eq!(state.active, Some(StageDroplet::Volume));
    assert!(!state.leaving);
    for _ in 0..25 {
        state.tick(0.016);
    }
    assert!(!state.moving());

    // 收起后完全归零并清空状态，不再触发任何玻璃绘制。
    state.toggle(StageDroplet::Volume);
    assert!(state.leaving);
    for _ in 0..20 {
        state.tick(0.016);
    }
    assert_eq!(state.active, None);
    assert!(!state.visible() && !state.moving());

    // 黏性平滑半径 k 仅在展开/收起过渡中段非零，静息态 (0 / 1) 严格归零。
    let layout = StageLayout::compute(1300., 840.);
    let target = layout.volume_droplet(1300., 840.);
    let mid = viscous_pose(StageDroplet::Volume, layout.volume_trigger, target, 0.5, 0.8);
    let settled = viscous_pose(StageDroplet::Volume, layout.volume_trigger, target, 1.0, 1.0);
    assert!(mid.smooth_k > 10.0);
    assert_eq!(settled.smooth_k, 0.0);
    assert!((settled.panel.top - target.top).abs() < 1e-3);
}

#[test]
fn stage_droplet_tools_volume_and_escape_priority_work_together() {
    let mut m = Model::fixture();
    m.click(Action::Stage);
    m.tick(0.5);
    assert!(m.stage.open);

    // 工具水珠可切换右栏队列/评论/歌词、桌面歌词、随机循环与歌词偏移，且不误关内联队列。
    m.command(Cmd::StageDroplet(StageDroplet::Tools));
    m.tick(0.4);
    assert_eq!(m.shell.droplet.active, Some(StageDroplet::Tools));
    m.command(Cmd::Desktop);
    assert_eq!(m.shell.pending, Some(Cmd::Desktop));
    m.shell.pending = None;
    m.command(Cmd::Offset(1));
    assert_eq!(m.shell.prefs.offset, 1);
    m.command(Cmd::Mode);
    assert_eq!(m.media.mode, PlayMode::Shuffle);
    assert_eq!(m.shell.droplet.active, Some(StageDroplet::Tools));

    // 从工具水珠切换至内联队列后自动收起水珠；再打开音量水珠时内联队列仍保留。
    m.command(Cmd::StageView(1));
    m.tick(0.3);
    assert_eq!(m.shell.panel, Some(Panel::Queue));
    assert_eq!(m.shell.droplet.active, None);
    m.command(Cmd::StageDroplet(StageDroplet::Volume));
    m.tick(0.4);
    assert_eq!(m.shell.panel, Some(Panel::Queue));
    assert_eq!(m.shell.droplet.active, Some(StageDroplet::Volume));

    // Esc 三级退出：先关水珠 → 再关内联队列 → 最后关大屏。
    m.escape();
    assert!(m.shell.droplet.leaving && m.shell.panel == Some(Panel::Queue) && m.stage.open);
    m.tick(0.3);
    assert_eq!(m.shell.droplet.active, None);
    m.escape();
    assert!(m.shell.leaving && m.stage.open);
    m.tick(0.3);
    assert_eq!(m.shell.panel, None);
    m.escape();
    assert!(!m.stage.open);
}

#[test]
fn stage_mode_glyphs_badges_and_quality_label_match_wpf() {
    assert_eq!(controls::play_mode_glyph(PlayMode::RepeatAll), "\u{e8ee}");
    assert_eq!(controls::play_mode_glyph(PlayMode::Shuffle), "\u{e8b1}");
    assert_eq!(controls::play_mode_glyph(PlayMode::RepeatOne), "\u{e8ed}");
    assert_eq!(controls::play_mode_glyph(PlayMode::Sequence), "\u{e8ab}");
    assert_eq!(PlayMode::RepeatAll.label(), "列表循环");
    assert_eq!(PlayMode::Shuffle.label(), "随机播放");
    assert_eq!(PlayMode::RepeatOne.label(), "单曲循环");
    assert_eq!(PlayMode::Sequence.label(), "顺序播放");

    assert_eq!(controls::comment_badge_text(0), None);
    assert_eq!(controls::comment_badge_text(42).as_deref(), Some("42"));
    assert_eq!(controls::comment_badge_text(1200).as_deref(), Some("999+"));

    let mut m = Model::new();
    assert_eq!(controls::quality_badge_text(&m, false).as_deref(), Some("本地播放"));
    assert!(!controls::has_quality_menu(&m, false));
    assert_eq!(controls::quality_badge_text(&m, true), None);
    assert!(!controls::has_quality_menu(&m, true));
    m.online.current_quality_id = "lossless".into();
    m.online.quality_options.push(QualityOption {
        id: "lossless".into(),
        label: "无损 FLAC".into(),
        available: true,
        selectable: true,
        ..Default::default()
    });
    assert_eq!(controls::quality_badge_text(&m, true).as_deref(), Some("无损 FLAC"));
    assert!(!controls::has_quality_menu(&m, true));
    m.online.qualities.push("lossless".into());
    m.online.supports_quality_switch = true;
    assert!(controls::has_quality_menu(&m, true));
    // 原始接口音质键（jyeffect/jymaster/sky/exhigh/flac24bit/aac-256/alac 等）无论是否已拉取目录均须中文显示。
    for (raw, expected) in [
        ("jyeffect", "高清臻音"),
        ("jymaster", "母带"),
        ("sky", "全景声"),
        ("exhigh", "极高"),
        ("flac24bit", "Hi-Res"),
        ("aac-256", "高质量"),
        ("alac", "无损"),
        ("trial", "试听"),
    ] {
        m.online.current_quality_id = raw.into();
        assert_eq!(controls::quality_badge_text(&m, true).as_deref(), Some(expected));
    }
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

    // 普通行保持实心聚焦色，逐字行等待首个可见字时不能提前整行闪亮。
    assert_eq!(lyrics::karaoke_cursor(8, 2.0, 4.0, 8.0, None), 8.0);
    assert_eq!(lyrics::karaoke_cursor(8, 4.05, 4.0, 8.0, Some(0.0)), 0.0);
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

    // 1. 舞台底部全宽进度条拖动按水滴中心可移动区间映射，端点精确贴边，松手前不提交。
    let layout = StageLayout::compute(1300., 840.);
    let seek_rect = layout.progress_bar;
    m.register(seek_rect, Action::Seek);
    let before = m.time();
    m.down(seek_rect.left + 4., seek_rect.top + 11.);
    assert_eq!(m.time(), 0.);
    m.pointer(seek_rect.right - 2., seek_rect.top + 11.);
    assert_eq!(m.time(), m.duration());
    m.up(seek_rect.right - 2., seek_rect.top + 11., true);
    assert_eq!(m.time(), before);

    // 2. 音量水珠内垂直滑杆拖动实时生效且触发 HUD，底端归零顶端满格。
    let v_pop = layout.volume_droplet(1300., 840.);
    let vol_rect = rect(v_pop.left + 9., v_pop.top + 30., 34., 112.);
    m.register(vol_rect, Action::Volume);
    m.down(vol_rect.left + 17., vol_rect.bottom - 2.);
    assert_eq!(m.media.volume(), 0.);
    m.pointer(vol_rect.left + 17., vol_rect.top + 2.);
    assert_eq!(m.media.volume(), 1.);
    m.tick(0.016);
    assert!(m.shell.micro.hud > 0.);
    m.up(vol_rect.left + 17., vol_rect.top + 2., false);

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
            WINDOW_EX_STYLE::default(), w!("STATIC"), w!("Stage"), WS_OVERLAPPEDWINDOW,
            0, 0, 1300, 840, None, None, None, None,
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
            scene.p.poll_covers(&mut m)?;
            assert!(begin.elapsed().as_secs() < 10);
            std::thread::sleep(Duration::from_millis(2));
        }
        let lum = scene.p.albums.stage_luminance(id);
        println!("{name} luminance={lum:.4}");
        assert!((lum - expected).abs() < 0.001);
        assert_eq!(scene.p.albums.stage_light(id), bright);
        if bright {
            std::thread::sleep(Duration::from_millis(335));
            scene.p.poll_covers(&mut m)?;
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
    scene.p.poll_covers(&mut m)?;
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

#[test]
#[ignore = "使用隐藏窗口真实渲染 B3 零背景舞台与三类统一液态玻璃水珠（含黏性拉丝中段）"]
fn b3_stage_and_droplets_render_cleanly_on_gpu() -> Result<()> {
    let window = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        Window(CreateWindowExW(
            WINDOW_EX_STYLE::default(), w!("STATIC"), w!("StageB3"), WS_OVERLAPPEDWINDOW,
            0, 0, 1300, 840, None, None, None, None,
        )?)
    };
    let out = std::env::var_os("CODA_STAGE_B3_OUT").map(PathBuf::from);
    let mut scene = Scene::new(window.0, 1300, 840, 96)?;
    let mut m = Model::fixture();
    m.online.supports_quality_switch = true;
    m.online.qualities = vec!["hires".into(), "lossless".into(), "high".into()];
    m.online.current_quality_id = "hires".into();
    m.online.quality_options = vec![
        QualityOption {
            id: "hires".into(),
            label: "Hi-Res 无损".into(),
            badge: "96k/24b".into(),
            available: true,
            selectable: true,
            ..Default::default()
        },
        QualityOption {
            id: "lossless".into(),
            label: "无损 FLAC".into(),
            badge: "16bit".into(),
            available: true,
            selectable: true,
            ..Default::default()
        },
        QualityOption {
            id: "high".into(),
            label: "极高 320k".into(),
            badge: "MP3".into(),
            available: true,
            selectable: true,
            ..Default::default()
        },
    ];
    m.click(Action::Stage);
    m.tick(0.5);
    assert!(m.stage.open);

    let capture = |s: &mut Scene, m: &mut Model, name: &str| {
        let p = out.as_ref().map(|d| d.join(name));
        s.frame(m, p.as_deref())
    };
    capture(&mut scene, &mut m, "b3-rest.bmp")?;
    assert!(!m.shell.droplet.visible());

    // 悬停与拖动舞台进度条，验证实心正圆滑块与无脏晕微影在真实 GPU 管线正常渲染。
    let bar = StageLayout::compute(1300., 840.).progress_bar;
    let bar_x = bar.left + (bar.right - bar.left) * 0.38;
    let bar_y = (bar.top + bar.bottom) * 0.5;
    m.pointer(bar_x, bar_y);
    m.tick(0.30);
    assert!(m.shell.thumb.v >= 0.999);
    capture(&mut scene, &mut m, "b3-slider-hover.bmp")?;

    m.down(bar_x, bar_y);
    m.tick(0.30);
    assert!(m.shell.stretch.v >= 0.999);
    capture(&mut scene, &mut m, "b3-slider-drag.bmp")?;

    m.up(bar_x, bar_y, true);
    m.pointer(0., 0.);
    m.tick(0.35);

    m.command(Cmd::StageDroplet(StageDroplet::Volume));
    m.tick(0.14);
    capture(&mut scene, &mut m, "b3-vol-mid.bmp")?;
    m.tick(0.30);
    capture(&mut scene, &mut m, "b3-vol-open.bmp")?;
    assert!(!m.shell.droplet.moving());

    m.command(Cmd::StageDroplet(StageDroplet::Tools));
    m.tick(0.40);
    capture(&mut scene, &mut m, "b3-tools-open.bmp")?;
    assert!(!m.shell.droplet.moving());

    m.command(Cmd::StageDroplet(StageDroplet::Quality));
    m.tick(0.40);
    capture(&mut scene, &mut m, "b3-quality-open.bmp")?;
    assert!(!m.shell.droplet.moving());
    Ok(())
}
