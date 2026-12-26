// 验证自动转向、触控板、纵向接力、拖拽取消、焦点遮挡和真实窄带合成。
use super::*;
use crate::online::{Plugin, QualityOption, Shelf};
use windows::{
    core::w,
    Win32::{System::Com::*, UI::WindowsAndMessaging::*},
};

#[test]
fn wheel_handoff_and_touchpad() {
    let mut c = Carousels::default();
    c.rows[0].arrange(rect(272., 28., 500., 98.), 1000.);
    c.rows[1].arrange(rect(272., 590., 500., 260.), 1000.);
    let a = (300., 60.);
    assert!(!c.wheel(a, -1., 840., false));
    assert!(c.wheel(a, 0.25, 840., false));
    c.tick(0.140, false);
    assert_eq!(c.rows[0].value, 52.5 * 15. / 16.);
    assert!(c.wheel(a, 0.75, 840., false));
    c.tick(0.280, false);
    assert_eq!(c.rows[0].value, 210.);
    c.tick(0.016, true);
    assert!(!c.wheel(a, 1., 840., false));
    assert!(c.wheel(a, 1., 840., true));
    c.vertical = Some(Instant::now() - Duration::from_millis(421));
    assert!(!c.wheel((300., 620.), 1., 840., false));
    assert!(c.wheel((300., 620.), 1., 840., true));
    assert!(c.wheel(a, 1., 840., false));
    assert!(!c.wheel(a, 1., 840., false));
    c.tick(0.29, false);
    assert_eq!(c.rows[0].value, 500.);
    assert_eq!(c.rows[1].value, 210.);
    assert!(!c.moving());
    c.begin_frame();
    assert!(!c.wheel(a, -1., 840., true));
}
#[test]
fn drag_capture_and_fade_limits() {
    let mut m = Model::new();
    let b = rect(272., 100., 500., 98.);
    m.shell.carousels.rows[0].arrange(b, 1000.);
    m.register(b, Action::Do(Cmd::Go(Page::Collection)));
    m.down(350., 130.);
    m.pointer(290., 133.);
    m.up(290., 133., false);
    assert_eq!(m.page, Page::Home);
    assert_eq!(m.shell.carousels.rows[0].value, 60.);
    m.shell.bar = Some(b);
    assert!(!m.carousel_wheel(1., 840., true));
    m.shell.bar = None;
    m.shell.panel = Some(Panel::Queue);
    assert!(!m.carousel_wheel(1., 840., true));
    assert_eq!(optics::edges(0., 2.), (false, false));
    assert_eq!(optics::edges(3., 500.), (false, true));
    assert_eq!(optics::edges(5., 500.), (true, true));
    assert_eq!(optics::edges(497., 500.), (true, false));
    assert_eq!(m.shell.carousels.rows[0].arrange(b, 490.), 0.);
}

#[test]
fn right_edge_hover_skips_or_invalidates_stale_blur_strip() {
    use crate::interactions::Kind;

    let mut m = example();
    let bounds = rect(272., 180., 960., 296.);
    let items = Row::Featured.items(&m);
    let key_of = |model: &Model| {
        shelves::strip_cache_key(
            model,
            Row::Featured,
            bounds,
            (false, true),
            0.,
            &items,
            0,
            items.len().min(6),
            96,
            1,
        )
    };

    // 第 1 帧注册一张横跨右缘区的宽卡（左半在 right_zone 外，右半伸入模糊条带）。
    let right_card = rect(bounds.right - 190., bounds.top + 8., 226., 266.);
    let card_action = Action::Do(Cmd::Play(0));
    m.shell.micro.begin();
    m.hotspots.clear();
    m.register(bounds, Action::Do(Cmd::Block));
    m.register(right_card, card_action);
    let _ = m.effect(Kind::Card, card_action, right_card);

    // 光标远离右缘时应稳定命中条带缓存键。
    m.cursor = (320., 240.);
    let idle = key_of(&m).expect("远离右缘时应生成可复用条带缓存键");

    // 模拟新一帧 frame_full：先 begin()、清空热点并仅注册行级 Cmd::Block，尚未注册卡片热点。
    m.cursor = (bounds.right - 40., bounds.top + 80.);
    m.shell.micro.begin();
    m.hotspots.clear();
    m.register(bounds, Action::Do(Cmd::Block));
    assert_eq!(
        key_of(&m),
        None,
        "光标落入右缘 120 DIP 时必须跳过条带缓存，避免卡片热点未注册命中旧条带"
    );

    // 重新注册该宽卡并从右缘 120 DIP 之外悬停其左半：过渡中跳过缓存，稳态后缓存键必须区别于未悬停态。
    m.register(right_card, card_action);
    let _ = m.effect(Kind::Card, card_action, right_card);
    m.pointer(bounds.right - 150., bounds.top + 80.);
    m.motion_tick(0.05);
    m.shell.micro.begin();
    assert_eq!(
        key_of(&m),
        None,
        "伸入右缘的卡片在悬停微动效过渡期必须跳过条带缓存"
    );

    // 推进至悬停动画收敛，重新注册后检验稳态悬停键不与空闲旧键冲突。
    for _ in 0..40 {
        m.register(right_card, card_action);
        let _ = m.effect(Kind::Card, card_action, right_card);
        m.motion_tick(0.02);
        m.shell.micro.begin();
    }
    let settled_hover = key_of(&m).expect("右缘外稳态悬停收敛后可重新缓存");
    assert_ne!(
        settled_hover, idle,
        "伸入右缘的卡片稳态悬停键不得与未悬停旧条带键相同"
    );
}

fn example() -> Model {
    let mut m = Model::fixture();
    m.light = false;
    for i in 0..3 {
        let mut p = Plugin::default();
        p.id = format!("source{i}");
        p.name = format!("声源 {}", i + 1);
        p.enabled = true;
        p.logged_in = true;
        p.nickname = format!("试听账号 {}", i + 1);
        p.version = "1.0.0".into();
        for (n, label) in ["母带", "高清", "无损", "极高", "较高", "标准"]
            .iter()
            .enumerate()
        {
            p.levels.push(QualityOption {
                id: n.to_string(),
                label: label.to_string(),
                detail: format!("{} kbps", 128 << (5 - n)),
                requires_vip: n < 3,
                available: true,
                selectable: true,
                ..Default::default()
            });
        }
        m.online.plugins.push(p);
    }
    for i in 0..35 {
        let mut item = Shelf::default();
        item.id = i.to_string();
        item.account = i < 16;
        item.source = format!("source{}", i % 3);
        item.group = "创建的歌单".into();
        item.name = format!("漫游日记 · 第{}辑 夏日与傍晚", i + 1);
        item.kind = "playlist".into();
        item.personalized = true;
        item.track_count = Some(i + 5);
        item.play_count = Some((i + 1) * 1598);
        item.cover = format!("fixture-{i}");
        m.online.shelves.push(item);
    }
    m
}

#[test]
#[ignore = "需要 Windows 图形设备与隐藏窗口，使用离线生成的测试条目"]
fn carousel_in_real_scene() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Audit"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1300,
            840,
            None,
            None,
            None,
            None,
        )?;
        let folder = std::env::var_os("CODA_QA_FRAMES").map(std::path::PathBuf::from);
        for (w, h, dpi) in [(1300, 840, 96), (1440, 980, 144)] {
            let mut scene = Scene::new(hwnd, w, h, dpi)?;
            pixel_probe(&mut scene, w, dpi)?;
            let mut m = example();
            let mut frame = |m: &mut Model, name: &str| {
                let file = folder
                    .as_ref()
                    .map(|d| d.join(format!("shelf-{name}-{dpi}.bmp")));
                scene.frame(m, file.as_deref())
            };
            frame(&mut m, "start")?;
            m.cursor = (350., 220.);
            assert!(m.carousel_wheel(1., h as f32 * 96. / dpi as f32, false));
            m.tick(0.14);
            frame(&mut m, "middle")?;
            assert_eq!(m.shell.carousels.rows[0].value, 196.875);
            assert_eq!(m.shell.carousels.rows[1].value, 0.);
            assert!(m.carousel_wheel(100., 840., true));
            m.tick(0.29);
            frame(&mut m, "end")?;
            let row = &m.shell.carousels.rows[0];
            assert_eq!(row.value, row.max);
            assert_eq!(optics::edges(row.value, row.max), (true, false));
            assert!(!m.carousel_wheel(1., 840., true));
            m.light = true;
            m.page = Page::Sources;
            m.command(Cmd::PlatformQuality(0));
            m.tick(0.3);
            frame(&mut m, "hub")?;
            m.escape();
            m.tick(0.3);
            m.page = Page::Settings;
            frame(&mut m, "settings")?;
            m.page = Page::Home;
            m.shell.carousels = Default::default();
            frame(&mut m, "light")?;
            let mut m = example();
            m.online.fixture_likes();
            m.media.favorites = (0..50).collect();
            m.page = Page::Favorites;
            frame(&mut m, "likes")?;
            assert_eq!(
                m.hit(340., 226.),
                Some(Action::Do(Cmd::FavoritesSort(
                    crate::media::FavoriteSort::AddedDesc
                )))
            );
            assert_eq!(m.hit(300., 275.), Some(Action::Do(Cmd::Play(0))));
            m.page = Page::Remote;
            let mut item = m.online.shelves[0].clone();
            item.track_count = Some(506);
            item.artist = "无名歌手".into();
            m.shell.detail = Some(item);
            m.online.songs = (0..50)
                .map(|i| {
                    let mut song = crate::online::Song::default();
                    song.id = i.to_string();
                    song.title = format!("山间的风 · 第{}章", i + 1);
                    song.artist = "无名歌手".into();
                    song.album = "漫游日记".into();
                    song.source = "source0".into();
                    song.cover = format!("fixture-{i}");
                    song.duration = 194.;
                    song
                })
                .collect();
            frame(&mut m, "playlist")?;
            assert_eq!(m.hit(300., 294.), Some(Action::Do(Cmd::Remote(0, false))));
            for kind in ["album", "artist"] {
                m.shell.detail.as_mut().unwrap().kind = kind.into();
                frame(&mut m, kind)?;
            }
            assert!(m
                .hotspots
                .iter()
                .any(|(_, a)| *a == Action::Do(Cmd::ArtistRanking)));
            m.command(Cmd::ArtistRanking);
            frame(&mut m, "ranking")?;
            assert!(
                m.shell.ranking
                    && m.hotspots
                        .iter()
                        .any(|(_, a)| *a == Action::Do(Cmd::Remote(0, false)))
            );
            m.command(Cmd::Back);
            assert_eq!(m.page, Page::Remote);
            assert!(!m.shell.ranking);
            m.online.recommend = m.online.songs.clone();
            m.online.hot_words = ["风景", "傍晚", "暖阳", "微风", "旅程"]
                .map(str::to_owned)
                .to_vec();
            m.page = Page::Discover;
            m.online
                .hot_words
                .extend((0..26).map(|i| format!("流行风格{i}")));
            frame(&mut m, "discover-start")?;
            let bar = m.shell.carousels.rows[0].bounds.unwrap();
            let y = bar.top + 15.;
            m.down(480., y);
            m.pointer(300., y);
            m.up(300., y, false);
            assert_eq!(m.page, Page::Discover);
            assert!(m.shell.carousels.rows[0].value > 0.);
            m.shell.carousels = Default::default();
            for (page, name) in [
                (Page::Discover, "discover"),
                (Page::Collection, "collection"),
                (Page::Report, "report"),
                (Page::Wall, "unfocused"),
            ] {
                m.page = page;
                frame(&mut m, name)?;
            }
            m.shell.edit = Some(crate::shell::Edit::Search);
            m.tick_search(0.07);
            frame(&mut m, "focus-mid")?;
            m.tick_search(0.07);
            frame(&mut m, "focus-end")?;
        }
        if let Some(folder) = folder {
            let mut original = Scene::new(hwnd, 1280, 827, 96)?;
            let mut m = example();
            original.frame(&mut m, Some(&folder.join("workspace-dark.bmp")))?;
            let r = m.shell.bar.unwrap();
            assert_eq!(
                (r.left, r.top, r.right - r.left, r.bottom - r.top),
                (438.5, 759., 643., 52.)
            );
            let card = |index: usize| m.shell.carousels.rows[index].bounds.unwrap().top + 8.;
            assert_eq!([card(0), card(1), card(2) + 22.], [186., 343., 703.]);
        }
        DestroyWindow(hwnd)?;
        CoUninitialize();
    }
    Ok(())
}

// 取样暗底上的白条。纯透明度渐变无法使条外的黑像素变亮，借此区分柔焦与简单遮罩。
fn pixel_probe(scene: &mut Scene, w: u32, dpi: u32) -> Result<()> {
    let scale = dpi as f32 / 96.;
    for right in [true, false] {
        let p = &scene.p;
        scene.gpu.begin();
        p.clear(0, 1.);
        let band = rect(100., 100., 800., 120.);
        optics::draw(p, band, (true, right), || {
            p.fill(rect(100., 114., 800., 24.), 0., 0xffffff, 1.);
            p.fill(rect(860., 154., 4., 50.), 0., 0xffffff, 1.);
            Ok(())
        })?;
        let bmp = scene.gpu.finish_and_readback(None, false)?;
        let blue = |x: f32, y: f32| {
            bmp[54 + 4 * ((y * scale) as usize * w as usize + (x * scale) as usize)]
        };
        assert!(blue(101., 126.) < 32 && blue(300., 126.) > 245);
        let halo = blue(866., 180.);
        if right {
            assert!(halo > 3, "右侧缺少真实高斯扩散，像素为 {halo}");
            assert!(blue(897., 126.) < 40 && blue(840., 126.) > 130);
        } else {
            assert!(halo < 2 && blue(897., 126.) > 245);
        }
        assert_eq!(blue(905., 126.), 0);
    }
    Ok(())
}
