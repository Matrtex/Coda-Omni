// 验证封面流 3D 构图、短距轻雾倒影、弹簧滑轨、拖拽惯性、微动画、元信息与设备渲染。
use super::*;

#[test]
fn camera_keeps_deck_handedness_and_mirror_contact() {
    let area = rect(240., 0., 1060., 648.);
    for delta in [-5., -1., 0., 1., 5.] {
        let front = camera(area, delta, false);
        let back = camera(area, delta, true);
        for x in [14., 192., 370.] {
            let (u, v) = project(&front, x, 370.);
            let (a, b) = project(&back, x, 370.);
            assert!((a - u).abs() < 0.6 && (b - v).abs() < 0.6);
            assert!(project(&front, x, 15.).1 < v && project(&back, x, 245.).1 > b);
        }
        let (x, _) = project(&front, 192., 192.);
        if delta == 0. {
            assert!((x - 770.).abs() < 0.01);
        } else {
            assert_eq!((x - 770.).signum(), delta.signum());
        }
    }
}

#[test]
fn workspace_1040x882_matches_wpf_composition_metrics() {
    // 对应右侧工作区 1040×882（总窗口 1280×882）：正面唱片顶 131、底 481、宽 350、叠片间距约 98，
    // 底部标题中心 y=696，控制按钮中心 y=761。
    let layout = page_layout(1280., 882.);
    let front = camera(layout.stage, 0., false);
    let (left, top) = project(&front, 14., 14.);
    let (right, bottom) = project(&front, 370., 370.);
    assert!((top - 131.4).abs() < 1.0, "front top={top}");
    assert!((bottom - 481.7).abs() < 1.0, "front bottom={bottom}");
    assert!(
        ((right - left) - 350.4).abs() < 1.2,
        "front width={}",
        right - left
    );

    let side1 = project(&camera(layout.stage, 1., false), 192., 192.).0;
    let side2 = project(&camera(layout.stage, 2., false), 192., 192.).0;
    let spacing = side2 - side1;
    assert!((spacing - 97.3).abs() < 2.0, "side spacing={spacing}");

    let title_cy = (layout.title.top + layout.title.bottom) * 0.5;
    let controls_cy = (layout.controls.play.top + layout.controls.play.bottom) * 0.5;
    assert!((title_cy - 696.).abs() < 0.5, "title_cy={title_cy}");
    assert!(
        (controls_cy - 761.).abs() < 0.5,
        "controls_cy={controls_cy}"
    );
    assert!((layout.controls.play.left - layout.controls.prev.right - 10.).abs() < 0.1);
    assert!((layout.controls.flip.left - layout.controls.play.right - 10.).abs() < 0.1);
    assert!((layout.controls.next.left - layout.controls.flip.right - 10.).abs() < 0.1);
}

#[test]
fn moving_clamps_and_detaches_pending_open() {
    let mut m = Model::fixture();
    m.reset_flow();
    let f = &mut m.shell.flow;
    assert_eq!(f.active, 3);
    f.pending = true;
    f.change(-9);
    assert_eq!(f.active, 0);
    assert!(!f.pending);
    for _ in 0..180 {
        f.tick(1. / 144.);
    }
    assert!(!f.moving());
    f.drag(-465.);
    assert!(f.dragging);
    f.release();
    assert_eq!(f.active, 5);
    f.suspend();
    assert!(!f.moving());
    m.reset_flow();
    assert_eq!(m.shell.flow.active, 5);
}

#[test]
fn rapid_wheel_spring_boundary_rebound_and_drag_inertia_work() {
    let mut m = Model::fixture();
    m.reset_flow();
    let f = &mut m.shell.flow;
    f.width = 1040.;
    f.active = 0;
    f.visual = 0.;

    // 边界处继续向越界方向滚动应触发轻柔橡胶回弹并最终归零。
    f.change(-1);
    assert_eq!(f.active, 0);
    assert!(f.moving());
    let mut min_visual = 0.0f32;
    for _ in 0..90 {
        f.tick(1. / 120.);
        min_visual = min_visual.min(f.visual);
    }
    assert!(
        min_visual < -0.04 && min_visual > -0.35,
        "min_visual={min_visual}"
    );
    assert!((f.visual - 0.).abs() < 0.01 && !f.moving());

    // 连续快速滚轮步进应积累动量并产生柔和的末段缓震回弹。
    f.change(1);
    f.tick(0.03);
    f.change(1);
    f.tick(0.03);
    f.change(1);
    assert_eq!(f.active, 3);
    assert!(f.motion.velocity > 3.0);
    let mut peak = 0.0f32;
    for _ in 0..120 {
        f.tick(1. / 120.);
        peak = peak.max(f.visual);
    }
    assert!(peak > 3.005 && peak < 3.25, "spring settle peak={peak}");
    assert!(!f.moving());

    // 多帧拖拽抛滑释放后应沿抛滑方向惯性落点，拖过边界应产生橡胶阻尼并回弹。
    for _ in 0..5 {
        f.drag(-45.);
        f.tick(1. / 120.);
    }
    f.release();
    assert!(f.active >= 4);
    for _ in 0..140 {
        f.tick(1. / 120.);
    }
    assert!(!f.moving());
    let max_idx = (f.items.len() - 1) as f32;
    f.active = f.items.len() - 1;
    f.visual = max_idx;
    f.drag(-300.);
    assert!(f.visual > max_idx && f.visual <= max_idx + 0.35);
    f.release();
    for _ in 0..120 {
        f.tick(1. / 120.);
    }
    assert_eq!(f.active, f.items.len() - 1);
    assert!((f.visual - max_idx).abs() < 0.005);
}

#[test]
fn button_card_and_text_micro_animations_settle_cleanly() {
    let mut m = Model::fixture();
    m.reset_flow();
    let f = &mut m.shell.flow;
    f.motion.sync_buttons([
        (false, false),
        (true, false),
        (false, false),
        (false, false),
    ]);
    assert!(f.moving());
    let mut max_scale = 1.0f32;
    for _ in 0..45 {
        f.tick(1. / 120.);
        max_scale = max_scale.max(f.motion.buttons[1].pose(true).scale);
    }
    // BackEase 悬停放大应略微超过目标 1.035 后回落至 1.035。
    assert!(max_scale > 1.035, "max_scale={max_scale}");
    let settled = f.motion.buttons[1].pose(true);
    assert!((settled.scale - 1.035).abs() < 0.002);
    assert!((settled.dy + 1.5).abs() < 0.05);

    // 按压态轻缩至约 0.96。
    f.motion
        .sync_buttons([(false, false), (true, true), (false, false), (false, false)]);
    for _ in 0..24 {
        f.tick(1. / 120.);
    }
    assert!(f.motion.buttons[1].pose(true).scale < 0.97);

    // 卡片悬停微动效和切卡文字淡滑过渡均能在短时间内稳定收敛。
    f.motion.sync_card_pointer(Some(3), None);
    f.change(1);
    assert!(f.motion.text.active());
    for _ in 0..120 {
        f.tick(1. / 120.);
    }
    assert!(!f.motion.text.active());
    assert!(f.motion.card_pose(3).hover > 0.98);
    assert!(!f.moving());

    // 卡片按压保持与释放后均须完全停止渲染，不残留空转动画。
    f.motion.sync_card_pointer(Some(3), Some(3));
    assert!(f.moving());
    for _ in 0..30 {
        f.tick(1. / 120.);
    }
    assert!(!f.moving(), "卡片按压稳定后应停止渲染");
    f.motion.sync_card_pointer(None, None);
    f.motion.sync_buttons([
        (false, false),
        (false, false),
        (false, false),
        (false, false),
    ]);
    assert!(f.moving());
    for _ in 0..45 {
        f.tick(1. / 120.);
    }
    assert!(!f.moving(), "释放悬停与按压后应彻底停止渲染");
}

#[test]
fn album_playback_stays_on_one_source_and_preserves_motion() {
    use crate::model::Page;
    use crate::online::Song;
    let mut m = Model::new();
    for (id, source, album) in [
        ("1", "a", "X"),
        ("2", "b", "X"),
        ("3", "a", "Y"),
        ("4", "a", "X"),
    ] {
        let mut song = Song::default();
        song.id = id.into();
        song.source = source.into();
        song.album = album.into();
        song.title = format!("第{id}首");
        m.online.recommend.push(song);
    }
    m.navigate(Page::Flow);
    m.reset_flow();
    assert_eq!(m.shell.flow.recommendation(), Some([0, 3].as_slice()));
    m.shell.flow.change(1);
    m.shell.flow.tick(0.032);
    let visual = m.shell.flow.visual;
    m.reset_flow();
    assert_eq!(m.shell.flow.visual, visual);
    m.shell.flow.change(-1);
    m.play_flow();
    assert_eq!(m.media.queue.len(), 2);
    assert_eq!(m.media.tracks.len(), 2);
    assert_eq!(m.media.tracks[1].title, "第4首");
}

#[test]
fn stage_and_fallback_materials_follow_light_and_dark_themes() {
    let light_stage = materials::stage_palette(true);
    let dark_stage = materials::stage_palette(false);
    assert_eq!(light_stage.floor_rgb, 0x141518);
    assert_eq!(dark_stage.floor_rgb, 0xffffff);
    assert_eq!(light_stage.horizon_alpha, 0.);
    assert_eq!(dark_stage.horizon_alpha, 0.);
    assert!(light_stage.glow_opacity < dark_stage.glow_opacity);
    assert_eq!(light_stage.mist_rgb, 0xfafafb);
    assert_eq!(dark_stage.mist_rgb, 0x0b0b0d);

    let light_fade = materials::reflection_fade_stops(true);
    let dark_fade = materials::reflection_fade_stops(false);
    // 短距轻柔倒影：接缝处浅色低于深色，距底边约 60px 前完全归零。
    assert!(light_fade[6].1 < dark_fade[6].1 && dark_fade[6].1 <= 48);
    assert!(light_fade[1].0 >= 0.80 && light_fade[1].1 == 0);
    assert!(dark_fade[1].0 >= 0.80 && dark_fade[1].1 == 0);

    let light_card = materials::fallback_palette(true);
    let dark_card = materials::fallback_palette(false);
    assert_eq!(light_card.bg_start, 0xeceef2);
    assert_eq!(light_card.bg_end, 0xe1e4ea);
    assert_eq!(light_card.mark_rgb, 0x000000);
    assert_eq!(dark_card.bg_start, 0x181a20);
    assert_eq!(dark_card.bg_end, 0x12141a);
    assert_eq!(dark_card.mark_rgb, 0xffffff);
}

#[test]
fn deck_meta_includes_platform_group_count_and_29_card_budget() {
    use crate::online::{Plugin, Shelf};
    let mut m = Model::new();
    let mut plugin = Plugin::default();
    plugin.id = "cloud-a".into();
    plugin.name = "测试平台".into();
    plugin.enabled = true;
    m.online.plugins.push(plugin);

    let mut liked = Shelf::default();
    liked.id = "liked-1".into();
    liked.name = "我喜欢的音乐".into();
    liked.kind = "liked".into();
    liked.source = "cloud-a".into();
    liked.account = true;
    liked.track_count = Some(42);
    m.online.shelves.push(liked);

    for i in 0..10 {
        let mut s = Shelf::default();
        s.id = format!("upl-{i}");
        s.name = format!("自建歌单{i}");
        s.kind = "playlist".into();
        s.source = "cloud-a".into();
        s.account = true;
        s.group = if i == 0 {
            "创建的歌单".into()
        } else {
            String::new()
        };
        s.track_count = Some(10 + i as u64);
        m.online.shelves.push(s);
    }
    for i in 0..12 {
        let mut rpl = Shelf::default();
        rpl.id = format!("rpl-{i}");
        rpl.name = format!("推荐歌单{i}");
        rpl.kind = "playlist".into();
        rpl.source = "cloud-a".into();
        rpl.account = false;
        rpl.track_count = Some(20 + i as u64);
        m.online.shelves.push(rpl);

        let mut alb = Shelf::default();
        alb.id = format!("alb-{i}");
        alb.name = format!("推荐专辑{i}");
        alb.kind = "album".into();
        alb.source = "cloud-a".into();
        alb.artist = format!("歌手{i}");
        alb.track_count = Some(8);
        m.online.shelves.push(alb);
    }
    m.reset_flow();
    assert_eq!(m.shell.flow.items.len(), 29);
    assert_eq!(
        m.shell.flow.items[0].meta_line(0, 29),
        "测试平台 · 红心收藏 · 42 首 · 1 / 29"
    );
    assert_eq!(
        m.shell.flow.items[1].meta_line(1, 29),
        "测试平台 · 创建的歌单 · 10 首 · 2 / 29"
    );
    assert_eq!(
        m.shell.flow.items[2].meta_line(2, 29),
        "测试平台 · 创建的歌单 · 11 首 · 3 / 29"
    );
    assert_eq!(
        m.shell.flow.items[9].meta_line(9, 29),
        "测试平台 · 精选歌单 · 20 首 · 10 / 29"
    );
    assert_eq!(
        m.shell.flow.items[19].meta_line(19, 29),
        "测试平台 · 歌手0 · 8 首 · 20 / 29"
    );
}

#[test]
fn reflection_optics_controls_layout_and_cloud_liked_deck_align() {
    assert!(((REFLECTION / SIZE) - (0.78 / 2.28)).abs() < 0.0001);
    let controls = control_layout(770., 701.);
    assert!(controls.prev.right < controls.play.left);
    assert!(controls.play.right < controls.flip.left);
    assert!(controls.flip.right < controls.next.left);
    assert_eq!(flip_button_label(false), "翻转曲目");
    assert_eq!(flip_button_label(true), "返回封面");

    let mut m = Model::new();
    let mut item = crate::online::Shelf::default();
    item.name = "我喜欢的音乐".into();
    item.kind = "liked".into();
    item.source = "cloud-a".into();
    m.online.shelves.push(item);
    m.reset_flow();
    assert_eq!(m.shell.flow.items.len(), 1);
    assert_eq!(m.shell.flow.items[0].title, "我喜欢的音乐");
}

#[test]
fn deck_fingerprint_tracks_shell_covers_and_collects_fallback_artwork() {
    use crate::media::Track;
    use crate::online::{Shelf, Song};
    let mut m = Model::new();
    for i in 0..3 {
        m.media.tracks.push(Track {
            path: std::path::PathBuf::new(),
            title: format!("曲目{i}"),
            artist: "歌手".into(),
            album: "专辑".into(),
            duration: 180.,
        });
        m.media.favorites.push(i);
    }
    let mut liked = Shelf::default();
    liked.id = "liked-src".into();
    liked.name = "我喜欢的音乐".into();
    liked.kind = "liked".into();
    liked.source = "alpha".into();
    liked.account = true;
    m.online.shelves.push(liked);

    let mut s0 = Song::default();
    s0.id = "1".into();
    s0.source = "alpha".into();
    s0.title = "首曲".into();
    s0.album = "合辑A".into();
    let mut s1 = s0.clone();
    s1.id = "2".into();
    s1.cover = "https://example.invalid/rec-2.jpg".into();
    m.online.recommend.push(s0.clone());
    m.online.recommend.push(s1.clone());
    m.shell.streams.insert(1, s1);

    m.reset_flow();
    assert_eq!(m.shell.flow.items[0].cover, "https://example.invalid/rec-2.jpg");
    // 推荐曲首曲无封面时应回退到同专辑后续曲目的封面。
    let rec_card = m
        .shell
        .flow
        .items
        .iter()
        .find(|it| it.key.starts_with("rec:"))
        .expect("fallback recommendation card");
    assert_eq!(rec_card.cover, "https://example.invalid/rec-2.jpg");
    // 云端红心歌单无封面时应从同源红心曲目或推荐补齐封面。
    let cloud_liked = m
        .shell
        .flow
        .items
        .iter()
        .find(|it| it.key.starts_with("liked:"))
        .expect("cloud liked card");
    assert_eq!(cloud_liked.cover, "https://example.invalid/rec-2.jpg");

    // shell.covers 异步到达后，sync_flow 必须检测到指纹变化并刷新主封面与候选回退列表。
    m.shell.set_cover(0, "https://example.invalid/fav-0.jpg".into());
    assert!(m.sync_flow());
    assert_eq!(m.shell.flow.items[0].cover, "https://example.invalid/fav-0.jpg");
    assert!(m.shell.flow.items[0]
        .cover_fallbacks
        .iter()
        .any(|u| u == "https://example.invalid/rec-2.jpg"));
}

#[test]
#[ignore = "需要可创建 Direct2D 交换链的隐藏窗口"]
fn projected_textures_and_flip_on_device() -> Result<()> {
    use crate::{model::Page, shell::Panel};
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
    let window = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        Window(CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Coda"),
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
    let out = std::env::var_os("CODA_GLASS_CAPTURE");
    let mut model = Model::fixture();
    model.navigate(Page::Flow);
    let mut scene = Scene::new(window.0, 1300, 840, 96)?;
    let frame = |s: &mut Scene, m: &mut Model, name: &str| {
        let path = out.as_ref().map(|dir| std::path::Path::new(dir).join(name));
        s.frame(m, path.as_deref())
    };
    frame(&mut scene, &mut model, "coverflow.bmp")?;
    assert_eq!(model.hit(770., 300.), Some(Action::Do(Cmd::Flow(0))));
    // 验证真实渲染管线下的悬停、按压、拖拽、松手均能完全停止渲染。
    model.pointer(770., 300.);
    frame(&mut scene, &mut model, "hover.bmp")?;
    for _ in 0..45 {
        model.tick(1. / 120.);
    }
    assert!(!model.shell.flow.moving(), "悬停收敛后应停止渲染");
    model.down(770., 300.);
    frame(&mut scene, &mut model, "press.bmp")?;
    for _ in 0..24 {
        model.tick(1. / 120.);
    }
    assert!(!model.shell.flow.moving(), "按压收敛后应停止渲染");
    model.pointer(650., 300.);
    model.tick(1. / 120.);
    model.pointer(560., 300.);
    model.up(560., 300., false);
    model.pointer(-1., -1.);
    frame(&mut scene, &mut model, "after-drag.bmp")?;
    for _ in 0..150 {
        model.tick(1. / 120.);
    }
    assert!(!model.shell.flow.moving(), "拖拽释放后应停止渲染");
    assert!(!model.animated(), "封面流静止后整窗不应空转渲染");
    model.shell.flow.active = 3;
    model.shell.flow.visual = 3.;
    model.shell.flow.suspend();

    model.command(Cmd::Flow(1));
    model.tick(0.05);
    frame(&mut scene, &mut model, "moving.bmp")?;
    for _ in 0..100 {
        model.tick(1. / 120.);
    }
    assert_eq!(model.shell.flow.active, 4);
    assert!(!model.shell.flow.moving(), "滚轮切换收敛后应停止渲染");
    model.command(Cmd::Flow(0));
    for _ in 0..45 {
        model.tick(1. / 120.);
    }
    assert_eq!(model.shell.panel, Some(Panel::Flip));
    frame(&mut scene, &mut model, "flipped.bmp")?;
    assert_eq!(model.hit(695., 221.), Some(Action::Do(Cmd::Play(4))));
    for (x, cmd) in [
        (628., Cmd::Flow(-1)),
        (714., Cmd::FlowPlay),
        (836., Cmd::Dismiss),
        (912., Cmd::Flow(1)),
    ] {
        assert_eq!(model.hit(x, 717.), Some(Action::Do(cmd)));
    }
    model.command(Cmd::Dismiss);
    for _ in 0..45 {
        model.tick(1. / 120.);
    }
    assert!(!model.animated(), "翻转关闭后应停止渲染");
    drop(scene);
    let mut resized = Scene::new(window.0, 1950, 1260, 144)?;
    model.light = false;
    frame(&mut resized, &mut model, "coverflow-144.bmp")?;
    assert_eq!(model.hit(770., 300.), Some(Action::Do(Cmd::Flow(0))));
    model.navigate(Page::Wall);
    frame(&mut resized, &mut model, "wall-144.bmp")?;
    let album = model.hit(460., 305.);
    assert!(matches!(album, Some(Action::WallAlbum(_))));
    model.pointer(460., 305.);
    frame(&mut resized, &mut model, "wall-hover-start.bmp")?;
    for _ in 0..36 {
        model.tick(1. / 120.);
    }
    frame(&mut resized, &mut model, "wall-hover-144.bmp")?;
    assert_eq!(model.hit(460., 305.), album);
    model.down(460., 305.);
    model.pointer(467., 313.);
    model.pointer(460., 305.);
    model.up(460., 305., false);
    assert_eq!(model.page, Page::Wall);
    Ok(())
}

#[test]
fn cover_projection_clears_title_and_controls_on_short_and_wide_screens() {
    for (w,h) in [(920.,520.), (1260.,660.), (1346.,708.), (1920.,1040.), (3840.,640.), (5120.,2784.)] {
        let page = page_layout(w,h);
        let t = camera(page.stage,0.,false);
        let (left, top) = project(&t,14.,14.);
        let (right, bottom) = project(&t,370.,370.);
        assert!(left >= page.stage.left && right <= w && top >= 0. && bottom < page.title.top);
        assert!(page.meta.bottom <= page.controls.play.top);
        assert!(page.controls.play.bottom < crate::widgets::bar_rect(w,h).top);
    }
}
