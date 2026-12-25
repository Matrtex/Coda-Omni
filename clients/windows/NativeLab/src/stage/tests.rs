// 用隔离的内嵌封面静音样本检查亮暗舞台、拖动消息、歌手跳转与清空队列。
use super::*;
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
