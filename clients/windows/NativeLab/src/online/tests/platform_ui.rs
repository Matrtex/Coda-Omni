// 在独立目录加载合成插件，用实际窗口消息模型和 D2D 像素验证平台、音质与扫码流程。
#[path = "favorite.rs"]
mod favorite;
#[path = "login.rs"]
mod login;
use super::*;
use crate::{
    model::{Action, Model, Page},
    shell::{Cmd, Panel},
    view::Scene,
};
use windows::{
    core::{w, Result as WinResult},
    Win32::{Foundation::HWND, System::Com::*, UI::WindowsAndMessaging::*},
};

pub(crate) fn run(test: impl FnOnce(HWND) -> WinResult<()>) -> WinResult<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Hub"),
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
        let result = test(hwnd);
        DestroyWindow(hwnd)?;
        CoUninitialize();
        result
    }
}

pub(crate) fn capture(scene: &mut Scene, m: &mut Model, name: &str) -> WinResult<()> {
    let file = std::env::var_os("CODA_QA_FRAMES")
        .map(|p| PathBuf::from(p).join(format!("hub-{name}.bmp")));
    scene.frame(m, file.as_deref())
}

fn poll_until(m: &mut Model, done: impl Fn(&Online) -> bool) {
    let start = Instant::now();
    loop {
        m.online.poll();
        if done(&m.online) {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(8),
            "{}",
            m.online.status
        );
        std::thread::sleep(Duration::from_millis(8));
    }
}

pub(crate) fn tap(m: &mut Model, cmd: Cmd) {
    let action = Action::Do(cmd);
    let &(r, _) = m
        .hotspots
        .iter()
        .find(|(_, a)| *a == action)
        .unwrap_or_else(|| panic!("没有找到 {cmd:?}"));
    let (x, y) = ((r.left + r.right) / 2., (r.top + r.bottom) / 2.);
    assert_eq!(m.hit(x, y), Some(action));
    m.down(x, y);
    m.up(x, y, false);
    m.cursor = (-1., -1.);
}

pub(crate) fn model() -> (TempDir, Model) {
    let exe = PathBuf::from(std::env::var_os("TEST_LAB_BRIDGE").expect("需要配套 Bridge"));
    let temp =
        TempDir(std::env::temp_dir().join(format!("Coda-Hub-{}", challenge::nonce().unwrap())));
    fs::create_dir(&temp.0).unwrap();
    let mut m = Model::new();
    m.page = Page::Sources;
    m.light = false;
    m.online.launch(exe, temp.0.clone());
    drain(&mut m.online);
    assert!(m.online.ready && m.online.plugins.is_empty());
    (temp, m)
}

#[test]
#[ignore = "需要配套 Bridge 与 D2D 隐藏窗口，使用临时目录和自制脚本"]
fn lx_advanced_actions() -> WinResult<()> {
    run(|hwnd| {
        let (_temp, online) = lx::setup(None);
        let mut m = Model::new();
        m.page = Page::Sources;
        m.light = false;
        m.online = online;
        let mut scene = Scene::new(hwnd,1300,840,96)?;
        scene.frame(&mut m,None)?;
        tap(&mut m,Cmd::ToggleAdvanced);
        capture(&mut scene,&mut m,"lx")?;
        tap(&mut m,Cmd::LxFile);
        assert_eq!(m.shell.pending.take(),Some(Cmd::LxFile));
        tap(&mut m,Cmd::Input(crate::shell::Edit::LxUrl));
        assert_eq!(m.shell.pending.take(),Some(Cmd::Input(crate::shell::Edit::LxUrl)));
        tap(&mut m,Cmd::Enable(1));
        drain(&mut m.online);
        assert!(!m.online.plugins[1].enabled);
        m.light = true;
        capture(&mut scene,&mut m,"lx-disabled")?;
        tap(&mut m,Cmd::Enable(1));
        drain(&mut m.online);
        assert!(m.online.plugins[1].enabled);
        m.submit(crate::shell::Edit::LxUrl,"https://localhost/invalid.js");
        drain(&mut m.online);
        assert!(m.online.lx_status.contains("HTTPS"));
        capture(&mut scene,&mut m,"lx-error")?;
        tap(&mut m,Cmd::Pop(Panel::RemovePlugin(1)));
        m.tick(0.3);
        capture(&mut scene,&mut m,"lx-remove")?;
        tap(&mut m,Cmd::Uninstall(1));
        drain(&mut m.online);
        assert_eq!(m.online.plugins.len(),1);
        Ok(())
    })
}

#[test]
#[ignore = "使用本机 Bridge、自制离线插件与隐藏窗口，二维码指向无效测试域名"]
fn switch_channels_quality_and_cancel() -> WinResult<()> {
    run(|hwnd| {
        let (temp, mut m) = model();
        let plugin = temp.0.join("sample.codaplugin");
        fs::write(&plugin, fixture_channels(true, true)).unwrap();
        m.online.accept();
        m.online.import(plugin);
        drain(&mut m.online);
        assert_eq!(m.online.plugins.len(), 1);
        let p = &m.online.plugins[0];
        assert!(p.methods.len() >= 3, "{}", p.auth_hint());
        assert!(p.levels.len() > 1);
        let mut scene = Scene::new(hwnd, 1300, 840, 96)?;
        capture(&mut scene, &mut m, "platforms")?;
        let h = m.shell.content_h;
        tap(&mut m, Cmd::PlatformActions(0));
        m.tick(0.3);
        scene.frame(&mut m, None)?;
        tap(&mut m, Cmd::PlatformQuality(0));
        m.tick(0.3);
        capture(&mut scene, &mut m, "quality")?;
        assert_eq!(m.shell.content_h, h);
        tap(&mut m, Cmd::Prefer(0, Some(3)));
        assert!(m.shell.leaving);
        m.tick(0.3);
        assert_eq!(m.shell.prefs.platform_qualities["lab-source"], "plus");
        capture(&mut scene, &mut m, "chosen")?;
        tap(&mut m, Cmd::PlatformActions(0));
        m.tick(0.3);
        capture(&mut scene, &mut m, "manage")?;
        assert!(m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::Pop(Panel::RemovePlugin(0)))));
        m.escape();
        m.tick(0.3);
        scene.frame(&mut m, None)?;
        tap(&mut m, Cmd::Auth(0));
        assert_eq!(m.shell.panel, Some(Panel::Qr));
        poll_until(&mut m, |o| o.qr.is_some());
        let (first, path) = m.online.qr.clone().unwrap();
        m.tick(0.3);
        let t = Instant::now();
        let key = first | (1usize << 62);
        while scene.p.albums.bitmap(key, false).is_none() {
            scene.frame(&mut m, None)?;
            scene.p.poll_covers(&mut m)?;
            assert!(t.elapsed() < Duration::from_secs(5) && !scene.p.albums.unavailable(key));
            std::thread::sleep(Duration::from_millis(5));
        }
        capture(&mut scene, &mut m, "qr")?;
        tap(&mut m, Cmd::LoginMethod(Some(1)));
        assert!(m.online.qr.is_none());
        assert_eq!(m.online.sign_in.as_ref().unwrap().method, Some(1));
        poll_until(&mut m, |o| o.qr.is_some());
        assert!(!path.exists());
        let second = m.online.qr.as_ref().unwrap().0;
        assert_ne!(second, first);
        m.online.refresh_qr(first);
        assert!(!m.online.refreshing_qr());
        scene.frame(&mut m, None)?;
        tap(&mut m, Cmd::LoginMethod(None));
        assert!(m.online.qr.is_none());
        capture(&mut scene, &mut m, "methods")?;
        tap(&mut m, Cmd::LoginMethod(Some(0)));
        poll_until(&mut m, |o| o.qr.is_some());
        m.escape();
        drain(&mut m.online);
        assert!(m.online.sign_in.is_none() && m.online.qr.is_none());
        m.tick(0.3);
        assert!(m.shell.panel.is_none());
        Ok(())
    })
}

#[test]
#[ignore = "用隐藏窗口验证超长音质菜单、DPI、关闭及禁用选项"]
fn platform_menu_stays_accessible() -> WinResult<()> {
    run(|hwnd| {
        for (w, h, dpi) in [(1300, 840, 96), (1440, 990, 144)] {
            let mut scene = Scene::new(hwnd, w, h, dpi)?;
            let mut m = Model::new();
            m.light = dpi > 96;
            m.page = Page::Sources;
            for i in 0..5 {
                let mut p = Plugin {
                    id: format!("mock-{i}"),
                    name: ["云端音乐", "唱片收藏", "流行电台", "独立音乐", "音乐资料库"][i].into(),
                    version: "1.2.0".into(),
                    can_login: true,
                    logged_in: i == 1,
                    enabled: true,
                    methods: vec![crate::signin::Method::Web, crate::signin::Method::Manual],
                    ..Default::default()
                };
                if p.logged_in {
                    p.nickname = "示例用户".into();
                    p.membership = "音乐会员".into();
                }
                for (idx, (name, desc)) in [
                    ("无损音质", "FLAC 16bit"),
                    ("极高音质", "320 kbps"),
                    ("标准音质", "128 kbps"),
                ]
                .iter()
                .enumerate()
                {
                    p.levels.push(QualityOption {
                        id: format!("q{idx}"),
                        label: name.to_string(),
                        detail: desc.to_string(),
                        requires_vip: idx == 0,
                        available: true,
                        selectable: true,
                        ..Default::default()
                    });
                }
                m.online.plugins.push(p);
            }
            let label = if m.light { "light" } else { "dark" };
            capture(&mut scene, &mut m, label)?;
            tap(&mut m, Cmd::PlatformQuality(1));
            m.tick(0.3);
            capture(&mut scene, &mut m, &format!("quality-{label}"))?;
            m.escape();
            m.tick(0.3);
            let p = &mut m.online.plugins[4];
            p.levels[1].selectable = false;
            p.levels[1].reason = "当前未开放".into();
            for idx in 3..30 {
                p.levels.push(QualityOption {
                    id: format!("q{idx}"),
                    label: format!("音质 {idx}"),
                    available: true,
                    selectable: true,
                    ..Default::default()
                });
            }
            scene.frame(&mut m, None)?;
            tap(&mut m, Cmd::PlatformActions(4));
            m.tick(0.3);
            scene.frame(&mut m, None)?;
            tap(&mut m, Cmd::PlatformQuality(4));
            m.tick(0.3);
            capture(&mut scene, &mut m, &format!("long-{label}"))?;
            assert!(!m
                .hotspots
                .iter()
                .any(|(_, a)| *a == Action::Do(Cmd::Prefer(4, Some(1)))));
            assert!(m.shell.panel_limit > 0.);
            use windows::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_RETURN, VK_UP};
            let volume = m.media.volume();
            for _ in 0..3 {
                assert!(crate::platform::keyboard(&mut m, VK_DOWN));
            }
            assert_eq!(m.shell.focus, Some(Action::Do(Cmd::Prefer(4, Some(2)))));
            for _ in 0..3 {
                assert!(crate::platform::keyboard(&mut m, VK_UP));
            }
            assert_eq!(m.media.volume(), volume);
            assert_eq!(m.shell.focus, Some(Action::Do(Cmd::Prefer(4, Some(29)))));
            scene.frame(&mut m, None)?;
            assert!(crate::platform::keyboard(&mut m, VK_RETURN));
            assert_eq!(m.shell.prefs.platform_qualities["mock-4"], "q29");
            m.tick(0.3);
            scene.frame(&mut m, None)?;
            tap(&mut m, Cmd::PlatformActions(4));
            m.tick(0.3);
            scene.frame(&mut m, None)?;
            tap(&mut m, Cmd::PlatformQuality(4));
            m.tick(0.3);
            scene.frame(&mut m, None)?;
            assert!((m.shell.offset - m.shell.panel_limit).abs() < 0.05);
            m.scroll_overlay(-100.);
            for _ in 0..60 {
                m.tick(0.016);
            }
            assert!(m.shell.offset < 0.05);
            m.scroll_overlay(100.);
            for _ in 0..60 {
                m.tick(0.016);
            }
            scene.frame(&mut m, None)?;
            tap(&mut m, Cmd::Prefer(4, Some(29)));
            assert_eq!(m.shell.prefs.platform_qualities["mock-4"], "q29");
            assert_eq!(m.scroll, 0.);
        }
        Ok(())
    })
}

// 联网测试复用已经下载的公开图标，确认可用平台实际使用图片纹理而非首字占位。
pub(in crate::online) fn capture_catalog(online: Online) -> WinResult<()> {
    run(|hwnd| {
        let mut scene = Scene::new(hwnd, 1300, 1050, 96)?;
        let mut m = Model::new();
        m.page = Page::Sources;
        m.light = false;
        m.online = online;
        let begin = Instant::now();
        loop {
            scene.frame(&mut m, None)?;
            scene.p.poll_covers(&mut m)?;
            let (asked, loaded) = scene.p.albums.coverage();
            assert!(asked > 0);
            if loaded == asked {
                break;
            }
            assert!(
                begin.elapsed() < Duration::from_secs(5),
                "平台图标就绪 {loaded}/{asked}"
            );
            std::thread::sleep(Duration::from_millis(8));
        }
        capture(&mut scene, &mut m, "catalog")?;
        assert!(!m.online.accepted && m.online.plugins.is_empty());
        Ok(())
    })
}
