// 在无账号、无音频的隐藏窗口检查内页真实交换链、静息帧和输入。
use super::create_window;
use crate::{
    gpu::FrameOutcome,
    model::{Action, Model, Page},
    online::{Plugin, QualityOption},
    shell::{Cmd, DesktopLyricsPreset as Preset, Panel},
    view::Scene,
};
use std::time::{Duration, Instant};
use windows::core::Result;

pub(super) fn sources() -> Model {
    let mut m = Model::new();
    m.navigate(Page::Sources);
    for (i, name) in [
        "星云音乐",
        "独立唱片",
        "回声电台",
        "北岸音乐",
        "心声",
        "新声",
        "极光",
        "节拍",
    ]
    .into_iter()
    .enumerate()
    {
        let mut p = Plugin::default();
        p.id = format!("source-{i}");
        p.name = name.into();
        p.version = "1.2.1".into();
        p.enabled = i < 4;
        p.can_login = true;
        p.logged_in = i < 3;
        p.nickname = ["听众", "漫游者", "北极星"][i % 3].into();
        p.membership = "会员".into();
        for id in ["studio", "normal"] {
            p.levels.push(QualityOption {
                id: id.into(),
                selectable: true,
                available: true,
                ..Default::default()
            });
        }
        m.online.plugins.push(p);
    }
    for name in ["开放电台", "城市声场"] {
        let mut p = Plugin::default();
        p.id = name.into();
        p.name = name.into();
        p.description = "独立音乐与公开电台".into();
        m.online.catalog.push(p);
    }
    m
}
fn point(m: &Model, cmd: Cmd) -> (f32, f32) {
    let r = m
        .hotspots
        .iter()
        .find(|(_, a)| *a == Action::Do(cmd))
        .unwrap_or_else(|| panic!("{cmd:?}"))
        .0;
    ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5)
}
fn tap(m: &mut Model, cmd: Cmd) {
    let (x, y) = point(m, cmd);
    assert_eq!(m.hit(x, y), Some(Action::Do(cmd)));
    m.down(x, y);
    m.up(x, y, false);
}
#[test]
#[ignore = "需要隐藏窗口 Direct2D"]
fn index_views_and_actions() -> Result<()> {
    let win = create_window()?;
    let mut scene = Scene::new(win.0, 1300, 900, 96)?;
    for light in [true, false] {
        let save = |s: &mut Scene, m: &mut Model, name: &str| {
            let path = std::env::var_os("CODA_QA_FRAMES").map(|p| {
                std::path::PathBuf::from(p).join(format!(
                    "{name}-{}.bmp",
                    if light { "light" } else { "dark" }
                ))
            });
            s.frame(m, path.as_deref())
        };
        let mut m = Model::new();
        m.navigate(Page::Settings);
        m.light = light;
        save(&mut scene, &mut m, "settings")?;
        tap(&mut m, Cmd::DesktopOrb(Preset::Ember, true));
        assert_eq!(m.shell.prefs.lyric_pair(), [Preset::Silver, Preset::Ember]);
        save(&mut scene, &mut m, "mixed")?;
        // 6 张主题卡不再注册整卡一键双选，点击左右球独立切换；「跟随封面」保留整卡点击。
        assert!(!m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::DesktopColorPreset(Preset::Iris))));
        tap(&mut m, Cmd::DesktopOrb(Preset::Iris, false));
        tap(&mut m, Cmd::DesktopOrb(Preset::Iris, true));
        assert_eq!(m.shell.prefs.lyric_pair(), [Preset::Iris; 2]);
        tap(&mut m, Cmd::DesktopColorPreset(Preset::AlbumDynamic));
        assert_eq!(m.shell.prefs.lyric_pair(), [Preset::AlbumDynamic; 2]);
        tap(&mut m, Cmd::DesktopOrb(Preset::Iris, false));
        assert_eq!(m.shell.prefs.lyric_pair(), [Preset::Iris; 2]);
        tap(&mut m, Cmd::Pop(Panel::ScaleMenu));
        m.tick(0.4);
        save(&mut scene, &mut m, "scale")?;
        tap(&mut m, Cmd::UiScale(125));
        assert_eq!(m.shell.prefs.ui_scale, 125);
        m.tick(0.4);
        let dir = std::env::temp_dir().join(format!("coda-index-{}-{light}", std::process::id()));
        m.shell.audio_cache = Some(crate::media::AudioCache::start(dir, true, 512));
        m.scroll = 740.;
        m.target = m.scroll;
        save(&mut scene, &mut m, "cache")?;
        let on = m.shell.prefs.audio_cache_enabled;
        tap(&mut m, Cmd::AudioCacheToggle);
        assert_ne!(m.shell.prefs.audio_cache_enabled, on);
        assert_eq!(m.shell.ttl, 0.);
        tap(&mut m, Cmd::Pop(Panel::ClearCache));
        m.tick(0.4);
        save(&mut scene, &mut m, "confirm")?;
        point(&m, Cmd::AudioCacheClear);
        m.escape();
        m.tick(0.4);
        assert!(m.shell.panel.is_none());
        let mut m = sources();
        m.light = light;
        save(&mut scene, &mut m, "sources")?;
        assert!(!m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::Enable(4))));
        tap(&mut m, Cmd::ToggleDisabled);
        scene.frame(&mut m, None)?;
        point(&m, Cmd::Enable(4));
        tap(&mut m, Cmd::ToggleDisabled);
        scene.frame(&mut m, None)?;
        let (x, y) = point(&m, Cmd::SourceHandle(1));
        m.down(x, y);
        m.pointer(x, y - 63.);
        save(&mut scene, &mut m, "drag")?;
        assert_eq!(m.online.plugins[0].id, "source-0");
        m.up(x, y - 63., false);
        assert_eq!(m.online.plugins[0].id, "source-1");
        scene.frame(&mut m, None)?;
        tap(&mut m, Cmd::PlatformActions(1));
        m.tick(0.4);
        save(&mut scene, &mut m, "menu")?;
        point(&m, Cmd::MoveSource(1, -1));
        point(&m, Cmd::MoveSource(1, 1));
        tap(&mut m, Cmd::Pop(Panel::Logout(1)));
        m.tick(0.4);
        scene.frame(&mut m, None)?;
        point(&m, Cmd::Auth(1));
        m.escape();
        m.tick(0.4);
        assert!(m.online.plugins[1].logged_in);
    }
    Ok(())
}
#[test]
#[ignore = "隐藏窗口并行测量各状态稳定后 30 秒的帧请求及实际呈帧"]
fn index_idle_30s() -> Result<()> {
    let mut cases = Vec::new();
    for case in [
        "baseline", "settings", "hover", "switch", "scale", "sources", "menu",
    ] {
        let win = create_window()?;
        let mut scene = Scene::new(win.0, 1300, 900, 96)?;
        let mut m = match case {
            "baseline" => Model::new(),
            "sources" | "menu" => sources(),
            _ => {
                let mut m = Model::new();
                m.navigate(Page::Settings);
                m
            }
        };
        if case == "switch" {
            m.scroll = 740.;
            m.target = m.scroll;
        }
        scene.frame(&mut m, None)?;
        match case {
            "switch" => tap(&mut m, Cmd::AudioCacheToggle),
            "hover" => {
                let (x, y) = point(&m, Cmd::Policy(1));
                m.pointer(x, y);
                tap(&mut m, Cmd::Policy(1));
            }
            "scale" => tap(&mut m, Cmd::Pop(Panel::ScaleMenu)),
            "menu" => tap(&mut m, Cmd::PlatformActions(1)),
            _ => {}
        }
        scene.frame(&mut m, None)?;
        for _ in 0..90 {
            if m.tick(1. / 60.) {
                scene.frame(&mut m, None)?;
            }
        }
        assert!(!m.animated(), "{case}");
        cases.push((scene, win, m, case, 0, 0));
    }
    let start = Instant::now();
    let mut last = start;
    while start.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(16));
        let dt = last.elapsed().as_secs_f32();
        last = Instant::now();
        for (scene, _, m, _, requests, presents) in &mut cases {
            if m.tick(dt) {
                *requests += 1;
                if scene.frame_interactive(m, false)? == FrameOutcome::Presented {
                    *presents += 1;
                }
            }
        }
    }
    let elapsed = start.elapsed();
    for (_, _, _, case, requests, presents) in cases {
        eprintln!("{case}: {elapsed:?} requests={requests} presents={presents}");
        assert_eq!((requests, presents), (0, 0), "{case}");
    }
    Ok(())
}

#[test]
fn source_drag_cancel_refresh_and_single_commit() {
    let mut m = sources();
    let rev = m.shell.prefs_rev;
    m.begin_source_drag(2, 180.);
    m.preview_source_drag(48.);
    assert_eq!(m.shell.prefs_rev, rev);
    m.finish_source_drag(48., true);
    assert_eq!(m.shell.prefs_rev, rev);
    m.begin_source_drag(2, 180.);
    m.online.plugins.swap(0, 1);
    m.finish_source_drag(48., false);
    assert_eq!(m.shell.prefs_rev, rev);
    m.begin_source_drag(2, 180.);
    m.finish_source_drag(48., false);
    m.finish_source_drag(48., false);
    assert_eq!(m.shell.prefs_rev, rev + 1);
    assert_eq!(m.online.primary_source_id(), Some("source-2"));
    assert!(m.online.plugins[4..].iter().all(|p| !p.enabled));
}
#[test]
fn index_keyboard_moves_focus_opens_and_returns() {
    use crate::{paint::rect, platform::keyboard};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut m = sources();
    m.shell.index.viewport = 720.;
    let more = Action::Do(Cmd::PlatformActions(1));
    m.register(rect(350., 150., 80., 32.), more);
    m.register(rect(350., 222., 80., 32.), Action::Do(Cmd::ToggleDisabled));
    m.shell.index.controls.clone_from(&m.hotspots);
    crate::pages::index::keyboard(&mut m, VK_TAB, false);
    assert_eq!(m.shell.focus, Some(more));
    keyboard(&mut m, VK_RETURN);
    keyboard(&mut m, VK_DOWN);
    assert_eq!(m.shell.focus, Some(Action::Do(Cmd::SetPrimarySource(1))));
    keyboard(&mut m, VK_DOWN);
    assert_eq!(m.shell.focus, Some(Action::Do(Cmd::MoveSource(1, -1))));
    m.escape();
    m.tick(0.5);
    assert_eq!(m.shell.focus, Some(more));
    keyboard(&mut m, VK_DOWN);
    keyboard(&mut m, VK_SPACE);
    assert!(m.shell.index.expanded);
}

#[test]
fn index_escape_and_outside_release_cancel_pointer_reorder() {
    use crate::paint::rect;
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    let mut m = sources();
    let rev = m.shell.prefs_rev;
    m.register(rect(290., 260., 36., 36.), Action::Do(Cmd::SourceHandle(2)));
    for escape in [true, false] {
        m.down(303., 272.);
        m.pointer(303., 141.);
        assert!(m.shell.index.drag.is_some());
        if escape {
            assert!(crate::platform::keyboard(&mut m, VK_ESCAPE));
        } else {
            assert!(m.finish_pointer_up(-2., 141., 1000., 640.));
        }
        assert!(m.shell.index.drag.is_none());
        assert_eq!(m.shell.prefs_rev, rev);
        assert_eq!(m.online.plugins[0].id, "source-0");
    }
}

#[test]
fn index_fold_and_catalog_retry_use_stable_package_id() {
    let mut m = sources();
    for open in [true, false] {
        m.command(Cmd::ToggleDisabled);
        assert_eq!(m.shell.index.expanded, open);
        assert_eq!(m.online.active_source_count(), 4);
    }
    // 无桥接服务时同位显示重试。重新排序、重复点击都不能污染另一个包。
    m.online.accepted = true;
    let id = m.online.catalog[0].id.clone();
    m.online.install(0);
    assert!(m.online.failed_installs.contains(&id));
    assert!(m.online.installing.is_empty());
    m.online.catalog.swap(0, 1);
    m.online.install(1);
    assert_eq!(m.online.failed_installs.len(), 1);
    assert!(!m.online.failed_installs.contains(&m.online.catalog[0].id));
}

#[test]
#[ignore = "在同一隐藏窗口切换缩放并检查平台菜单及把手命中"]
fn index_source_hit_grid() -> Result<()> {
    use crate::{
        ui_scale::{fit, requested},
        window_rect::FrameLayout,
    };
    let win = super::create_composition_window()?;
    let mut scene = Scene::new_for_layout(win.0, FrameLayout::new(1300, 840, 96, true, false))?;
    for (w, h, system) in [
        (1280, 680, 96),
        (1366, 728, 120),
        (1920, 1040, 144),
        (2560, 1392, 168),
        (3840, 2064, 192),
    ] {
        for (scale, _) in crate::ui_scale::OPTIONS {
            let dpi = fit(w, h, requested(system, scale), true);
            let layout = FrameLayout::new(w, h, dpi, true, false);
            scene.resize(layout)?;
            let mut m = sources();
            m.shell.prefs.ui_scale = scale;
            scene.frame(&mut m, None)?;
            let (x, y) = point(&m, Cmd::SourceHandle(0));
            assert_eq!(m.hit(x, y), Some(Action::Do(Cmd::SourceHandle(0))));
            tap(&mut m, Cmd::PlatformActions(1));
            m.tick(0.4);
            scene.frame(&mut m, None)?;
            for cmd in [
                Cmd::SetPrimarySource(1),
                Cmd::MoveSource(1, 1),
                Cmd::Pop(Panel::RemovePlugin(1)),
            ] {
                let (x, y) = point(&m, cmd);
                assert!(x > 240. && x < scene.w && y > 0. && y < scene.h);
                assert_eq!(m.hit(x, y), Some(Action::Do(cmd)));
            }
        }
    }
    Ok(())
}
