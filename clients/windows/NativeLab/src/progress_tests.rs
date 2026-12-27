// 复现复审中的大视口封面、动画打断、搜索返回和旧请求失效。
use super::*;
use crate::{
    model::Page,
    online::Song,
    shell::{Cmd, Panel},
};
#[test]
fn drawers_converge_and_lyrics_reopen_at_playhead() {
    for hz in [60., 120., 144., 240.] {
        let mut m = Model::fixture();
        m.show_panel(Panel::Queue);
        m.shell.panel_limit = 6_400_100.;
        m.shell.offset = 6_400_000.;
        m.shell.scroll_to = 6_400_097.;
        for _ in 0..600 {
            m.tick(1. / hz);
        }
        assert_eq!(m.shell.offset, m.shell.scroll_to);
        assert!(!m.animated());
        m.hide_panel();
        m.tick(0.5);
        m.click(Action::Stage);
        m.tick(0.5);
        m.wheel(2., 840.);
        m.tick(0.18);
        m.click(Action::Stage);
        m.tick(0.4);
        m.click(Action::Stage);
        assert!(!m.lyrics.manual);
        assert_eq!(m.lyrics.offset, m.active() as f32 * model::ROW);
    }
}
#[test]
fn empty_profile_has_no_generated_songs() {
    let mut m = Model::new();
    assert_eq!(m.count(), 0);
    assert!(m.lines().is_empty());
    m.click(Action::Toggle);
    assert!(!m.playing());
    assert_eq!(m.duration(), 0.);
}
#[test]
fn quality_and_pending_removal_do_not_rewrite_playback() {
    let mut m = Model::new();
    let mut s = Song::default();
    s.source = "test".into();
    s.id = "42".into();
    s.title = "test".into();
    m.online.songs.push(s);
    m.command(Cmd::Remote(0, false));
    m.dispatch_pending_stream();
    assert!(m.shell.resolve.is_some());
    m.online.qualities.push("high".into());
    m.command(Cmd::Quality(0));
    assert!(m.shell.prefs.platform_qualities.is_empty());
    m.command(Cmd::Remove(0));
    assert!(m.shell.resolve.is_none());
    assert!(m.media.queue.is_empty());
    assert_eq!(m.info(m.display_index()).0, "未在播放");
    m.click(Action::Toggle);
    assert!(!m.playing());
}
#[test]
fn stepping_while_waiting_for_a_ticket_starts_the_new_track() {
    for sent in [false, true] {
        let mut m = Model::new();
        for id in ["aa", "bb"] {
            let mut song = Song::default();
            song.source = "test".into();
            song.id = id.into();
            song.title = id.into();
            m.online.songs.push(song);
        }
        m.command(Cmd::Remote(0, false));
        if sent {
            m.dispatch_pending_stream();
        }
        m.click(Action::Step(1));
        m.dispatch_pending_stream();
        assert_eq!(m.shell.resolve, Some((1, None)));
        assert_eq!(m.index(), 1);
    }
}
#[test]
fn search_back_restores_rows_scroll_and_source() {
    let mut m = Model::new();
    m.submit(shell::Edit::Search, "forest");
    let mut song = Song::default();
    song.title = "forest".into();
    m.online.songs.push(song);
    m.online.results.push(Default::default());
    m.scroll = 325.;
    m.command(Cmd::Shelf(0, true));
    m.online.songs.push(Song::default());
    m.command(Cmd::Back);
    assert_eq!(m.online.songs.len(), 1);
    assert_eq!(m.online.songs[0].title, "forest");
    assert_eq!(m.scroll, 325.);
}
#[test]
fn repeated_crossfade_preserves_weight() {
    let mut m = Model::fixture();
    m.click(Action::Step(1));
    m.tick(0.08);
    m.click(Action::Step(1));
    assert_eq!(m.shell.micro.blend, vec![(0, 0.75), (1, 0.25)]);
    m.tick(0.08);
    m.click(Action::Step(1));
    assert_eq!(
        m.shell.micro.blend,
        vec![(0, 0.5625), (1, 0.1875), (2, 0.25)]
    );
}
#[test]
#[ignore = "仅用指定的审计静音样本，验证全尺寸交换链的真实可见封面"]
fn four_k_covers_reach_every_requested_slot() -> Result<()> {
    let Some(dir) = std::env::var_os("CODA_SILENT_QA") else {
        return Ok(());
    };
    let mut m = Model::new();
    m.media.import(vec![PathBuf::from(dir)]);
    let start = Instant::now();
    while m.media.importing {
        m.tick(0.01);
        assert!(start.elapsed().as_secs() < 30);
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    assert_eq!(m.media.tracks.len(), 193);
    let albums = m
        .media
        .tracks
        .iter()
        .map(|t| t.album.as_str())
        .collect::<std::collections::HashSet<_>>();
    assert_eq!(
        albums.len(),
        193,
        "封面墙验收需要 193 张分别写有专辑标签的静音样本"
    );
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Audit"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            3840,
            2160,
            None,
            None,
            None,
            None,
        )?;
        for (w, h, dpi) in [(1300, 840, 96), (3840, 2160, 144), (3840, 2160, 96)] {
            let mut scene = Scene::new(hwnd, w, h, dpi)?;
            m.navigate(Page::Wall);
            m.wall = (0., 0.);
            scene.frame(&mut m, None)?;
            let (wanted, seen) = scene.p.albums.coverage();
            let start = Instant::now();
            while scene.p.albums.coverage().1 < wanted && start.elapsed().as_secs() < 22 {
                if scene.p.poll_covers(&mut m)? {
                    scene.frame(&mut m, None)?;
                }
                std::thread::sleep(std::time::Duration::from_millis(3));
            }
            let (requested, loaded) = scene.p.albums.coverage();
            println!("{w}x{h} @ {dpi} DIP, initial={seen}, loaded={loaded}/{requested}");
            assert!(requested > 0);
            assert_eq!(requested, loaded);
            if w == 1300 {
                // 先暂停所有新解码。连续往返拖拽经过预取带，屏内任何格子都不能退回占位图。
                let initial = m.mosaic.visible_local_keys(&m);
                assert!(initial.len() > 12);
                assert!(requested > initial.len(), "未在可视范围外请求封面");
                m.down(790., 400.);
                for step in [1, 2, 3, 4, 5, 6, 5, 4, 3, 2, 1, 0] {
                    m.pointer(790. - step as f32 * 40., 400. + step as f32 * 31.);
                    scene.frame(&mut m, None)?;
                    let keys = m.mosaic.visible_local_keys(&m);
                    assert!(!keys.is_empty());
                    for id in keys {
                        assert!(
                            scene.p.albums.bitmap(id, false).is_some(),
                            "连续拖拽第 {step} 步丢失封面 {id}"
                        );
                    }
                }
                m.up(790., 400., true);
                assert_eq!(m.mosaic.visible_local_keys(&m), initial);
                assert_eq!(m.page, Page::Wall);
                m.wheel(1., 840.);
                for _ in 0..12 {
                    m.tick(1. / 120.);
                    scene.frame(&mut m, None)?;
                    assert!(m.mosaic.visible_local_keys(&m).iter().all(|&id| scene
                        .p
                        .albums
                        .bitmap(id, false)
                        .is_some()));
                }
                m.down(790., 400.);
                m.up(790., 400., true);
                m.wall = (0., 0.);
            }
            if dpi == 96 && w > 3000 {
                assert!(requested > 48);
            }
            if let Some(out) = std::env::var_os("CODA_QA_FRAMES") {
                scene.frame(
                    &mut m,
                    Some(&PathBuf::from(out).join(format!("wall-{w}-{dpi}.bmp"))),
                )?;
            }
        }
        DestroyWindow(hwnd)?;
        CoUninitialize();
    }
    Ok(())
}

#[test]
fn plugin_import_waits_for_service_and_keeps_all_paths() {
    let mut m = Model::new();
    m.import_paths(vec!["first.codaplugin".into(), "second.qplug".into()]);
    m.command(Cmd::Accept);
    m.update_online();
    assert_eq!(m.shell.panel, Some(Panel::Disclaimer));
    assert!(!m.shell.leaving);
    assert_eq!(m.shell.pending_files.len(), 2);
    m.escape();
    assert!(m.shell.pending_files.is_empty());
}
