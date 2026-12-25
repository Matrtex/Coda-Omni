// 验证翻阅运动、选中身份、透视方向和台面倒影接缝。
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
    assert!(light_stage.horizon_alpha > 0.);
    assert_eq!(dark_stage.horizon_alpha, 0.);
    assert!(light_stage.glow_opacity < dark_stage.glow_opacity);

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
fn reflection_optics_controls_layout_and_cloud_liked_deck_align() {
    // 90° 倒影光学高度比例与正式端 ReflectionHeight / (QuadHalfExtent * 2) 一致。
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
    model.command(Cmd::Flow(1));
    model.tick(0.05);
    frame(&mut scene, &mut model, "moving.bmp")?;
    for _ in 0..80 {
        model.tick(1. / 120.);
    }
    assert_eq!(model.shell.flow.active, 4);
    model.command(Cmd::Flow(0));
    for _ in 0..45 {
        model.tick(1. / 120.);
    }
    assert_eq!(model.shell.panel, Some(Panel::Flip));
    frame(&mut scene, &mut model, "flipped.bmp")?;
    assert_eq!(model.hit(695., 221.), Some(Action::Do(Cmd::Play(4))));
    model.command(Cmd::Dismiss);
    for _ in 0..45 {
        model.tick(1. / 120.);
    }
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
