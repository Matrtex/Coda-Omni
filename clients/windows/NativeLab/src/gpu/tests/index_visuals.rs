// 隐藏交换链像素回读：对照整组轮廓、分段滑块和主题选中前后的差异。
use super::{create_window, index::sources};
use crate::{
    gpu::AnimationFps,
    model::{Action, Model, Page},
    paint::{rect, Rect},
    shell::{Cmd, DesktopLyricsPreset as Preset},
    view::Scene,
};
use windows::core::Result;

fn bounds(m: &Model, cmd: Cmd) -> Rect {
    m.hotspots
        .iter()
        .find(|(_, a)| *a == Action::Do(cmd))
        .unwrap_or_else(|| panic!("缺少 {cmd:?}"))
        .0
}

fn capture(scene: &mut Scene, m: &mut Model, name: &str) -> Result<Vec<u8>> {
    let dir = std::env::var_os("CODA_QA_FRAMES");
    let path = match &dir {
        Some(d) => std::path::PathBuf::from(d).join(format!(
            "{name}-{}.bmp",
            if m.light { "light" } else { "dark" }
        )),
        None => std::env::temp_dir().join(format!("coda-index-{}-{name}.bmp", std::process::id())),
    };
    scene.frame(m, Some(&path))?;
    let pixels = std::fs::read(&path)?;
    if dir.is_none() {
        std::fs::remove_file(path)?;
    }
    Ok(pixels)
}

fn delta(a: &[u8], b: &[u8], x: usize, y: usize) -> u8 {
    let width = i32::from_le_bytes(a[18..22].try_into().unwrap()) as usize;
    let start = 54 + 4 * (y * width + x);
    (start..start + 3)
        .map(|j| a[j].abs_diff(b[j]))
        .max()
        .unwrap()
}

fn hover(m: &mut Model, cmd: Cmd) -> Rect {
    let r = bounds(m, cmd);
    let (x, y) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
    assert_eq!(m.hit(x, y), Some(Action::Do(cmd)));
    m.pointer(x, y);
    m.tick(0.35);
    r
}

#[test]
#[ignore = "需要 Windows 隐藏窗口和 Direct2D"]
fn index_group_and_segment_masks_match_pixel_for_pixel() -> Result<()> {
    let win = create_window()?;
    let mut s = Scene::new(win.0, 640, 220, 96)?;
    let card = rect(280., 12., 320., 144.);
    let track = rect(280., 165., 305., 32.);
    let mut m = Model::new();
    m.navigate(Page::Settings);
    // 对照帧只绘制真实组底和目标项的 2.5 DIP 内缩轮廓。
    s.gpu.begin();
    s.p.clear(0, 1.);
    s.p.fill(card, 16., 0xffffff, 1.);
    s.p.fill(rect(482.5, 167.5, 100., 27.), 7.5, 0xffffff, 1.);
    let mask = s.gpu.finish_and_readback(None, false)?;
    let mut draw = |m: &mut Model| -> Result<Vec<u8>> {
        m.hotspots.clear();
        m.shell.micro.begin();
        s.gpu.begin();
        s.p.clear(0, 1.);
        for j in 0..3 {
            let row = rect(card.left, card.top + 48. * j as f32, 320., 48.);
            s.index_toggle(m, card, row, false, Cmd::Preferences(j + 1))?;
        }
        s.segment(
            m,
            track,
            &[
                ("", Cmd::Policy(0), true),
                ("", Cmd::Policy(1), false),
                ("", Cmd::Policy(2), false),
            ],
            false,
        )?;
        s.gpu.finish_and_readback(None, false)
    };
    m.light = false;
    let idle = draw(&mut m)?;
    for cmd in [
        Cmd::Preferences(1),
        Cmd::Preferences(2),
        Cmd::Preferences(3),
        Cmd::Policy(2),
    ] {
        let hit = hover(&mut m, cmd);
        for pressed in [false, true] {
            if pressed {
                m.down(m.cursor.0, m.cursor.1);
                m.tick(0.2);
            }
            let frame = draw(&mut m)?;
            let mut count = 0;
            for y in 9..200 {
                for x in 277..604 {
                    let coverage = mask[54 + 4 * (y * 640 + x)];
                    let diff = delta(&idle, &frame, x, y);
                    if (y as f32) < hit.top || y as f32 >= hit.bottom || coverage == 0 {
                        assert_eq!(diff, 0, "越过轮廓 {cmd:?} {x} {y}");
                    } else if coverage == 255 && !(x > 533 && x < 589 && y < 160) {
                        assert!(diff >= 7, "轮廓内少绘 {cmd:?} {x} {y} {diff}");
                        count += 1;
                    }
                }
            }
            assert!(count > 2000);
        }
        m.up(0., 0., true);
    }
    Ok(())
}

#[test]
#[ignore = "需要 Windows 隐藏窗口和 Direct2D"]
fn index_marker_pixels_and_hover_previews() -> Result<()> {
    let win = create_window()?;
    let mut scene = Scene::new(win.0, 1300, 840, 96)?;
    for light in [true, false] {
        let mut m = Model::new();
        m.navigate(Page::Settings);
        m.light = light;
        m.scroll = 170.;
        m.target = m.scroll;
        m.command(Cmd::DesktopColorPreset(Preset::AlbumDynamic));
        let off = capture(&mut scene, &mut m, "auto")?;
        m.command(Cmd::DesktopColorPreset(Preset::Ember));
        let pair = capture(&mut scene, &mut m, "pair")?;
        m.command(Cmd::DesktopOrb(Preset::Silver, false));
        let mixed = capture(&mut scene, &mut m, "blend")?;
        for preset in Preset::ALL.into_iter().take(6) {
            assert!(!m
                .hotspots
                .iter()
                .any(|(_, a)| *a == Action::Do(Cmd::DesktopColorPreset(preset))));
            let left_orb = bounds(&m, Cmd::DesktopOrb(preset, false));
            let right_orb = bounds(&m, Cmd::DesktopOrb(preset, true));
            let card = crate::paint::rect(
                left_orb.left - 34.,
                left_orb.top - 14.,
                (right_orb.right - left_orb.left) + 68.,
                110.,
            );
            // 鼠标悬停在卡片左侧空白/标题区无命中也无灰底染色。
            assert_eq!(m.hit(card.left + 8., card.bottom - 12.), None);
            let cx = (left_orb.left + right_orb.right) * 0.5;
            for y in card.top as usize..card.bottom as usize {
                for x in card.left as usize..card.right.ceil() as usize {
                    if (x as f32 - cx).abs() > 68.
                        || (y as f32) < card.top + 10.
                        || y as f32 > card.bottom - 15.
                    {
                        assert_eq!(delta(&off, &pair, x, y), 0, "整卡染色 {preset:?} {x} {y}");
                        assert_eq!(delta(&off, &mixed, x, y), 0);
                    }
                }
            }
            for right in [false, true] {
                let r = bounds(&m, Cmd::DesktopOrb(preset, right));
                let x = ((r.left + r.right) * 0.5).round() as usize;
                let y = ((r.top + r.bottom) * 0.5).round() as usize;
                for (frame, on) in [
                    (&pair, preset == Preset::Ember),
                    (
                        &mixed,
                        preset == if right { Preset::Ember } else { Preset::Silver },
                    ),
                ] {
                    let changed = |i, j| delta(&off, frame, i, j) > 35;
                    let dots = (y + 30..y + 46)
                        .map(|j| (x - 8..x + 8).filter(|&i| changed(i, j)).count())
                        .sum::<usize>();
                    assert!(
                        if on { dots > 22 } else { dots == 0 },
                        "图标 {preset:?} {right} {dots}"
                    );
                    assert_eq!(changed(x, y - 28), on);
                    // 旧勾标覆盖右下角的球内区域。
                    assert_eq!(delta(&off, frame, x + 15, y + 15), 0);
                    if on {
                        let top_ray = (x - 1..=x + 1).any(|i| changed(i, y + 31));
                        assert_eq!(top_ray, !right, "日月左右颠倒");
                    }
                }
            }
        }
        m.shell.prefs.animation_fps = AnimationFps::Fps120;
        m.scroll = 1280.;
        m.target = m.scroll;
        scene.frame(&mut m, None)?;
        let pin = bounds(&m, Cmd::Pin);
        m.scroll += pin.top - 250.;
        m.target = m.scroll;
        let idle = capture(&mut scene, &mut m, "idle")?;
        let pin = hover(&mut m, Cmd::Pin);
        let first = capture(&mut scene, &mut m, "first")?;
        let (x, y) = (pin.left as usize, pin.top as usize);
        assert_eq!(delta(&idle, &first, x, y), 0);
        assert!(delta(&idle, &first, x + 3, y + 24) > 5);
        assert_eq!(delta(&idle, &first, x + 3, y + 49), 0);
        let fps = hover(&mut m, Cmd::AnimationFps(AnimationFps::Native));
        let segment = capture(&mut scene, &mut m, "segment")?;
        let (x, y) = (fps.right as usize - 15, fps.top as usize);
        assert_eq!(delta(&idle, &segment, x, y + 1), 0);
        assert!(delta(&idle, &segment, x, y + 5) > 5);
        let mut hub = sources();
        hub.light = light;
        let closed = capture(&mut scene, &mut hub, "platform-idle")?;
        let disabled = hover(&mut hub, Cmd::ToggleDisabled);
        let over = capture(&mut scene, &mut hub, "platform")?;
        let (x, y) = (disabled.left as usize, disabled.top as usize);
        for corner in [y, disabled.bottom as usize - 1] {
            assert_eq!(delta(&closed, &over, x, corner), 0);
            assert_eq!(
                delta(&closed, &over, disabled.right as usize - 1, corner),
                0
            );
        }
        assert!(delta(&closed, &over, x + 3, y + 25) > 5);
    }
    Ok(())
}

#[test]
#[ignore = "需要 Windows 隐藏窗口与 Direct2D"]
fn index_narrow_markers_clear_the_title() -> Result<()> {
    let win = create_window()?;
    let mut scene = Scene::new(win.0, 920, 600, 96)?;
    for light in [true, false] {
        let mut m = Model::new();
        m.navigate(Page::Settings);
        m.light = light;
        m.scroll = 335.;
        m.target = m.scroll;
        m.command(Cmd::DesktopColorPreset(Preset::AlbumDynamic));
        let idle = capture(&mut scene, &mut m, "narrow-idle")?;
        m.command(Cmd::DesktopColorPreset(Preset::Silver));
        let selected = capture(&mut scene, &mut m, "narrow")?;
        let left_orb = bounds(&m, Cmd::DesktopOrb(Preset::Silver, false));
        let right_orb = bounds(&m, Cmd::DesktopOrb(Preset::Silver, true));
        let card = crate::paint::rect(
            left_orb.left - 30.,
            left_orb.top - 8.,
            (right_orb.right - left_orb.left) + 60.,
            110.,
        );
        assert!(card.right - card.left < 240.);
        // 最窄布局下，图标下沿与左下角的标题框之间仍留有空隙。
        for y in card.bottom as usize - 28..card.bottom as usize {
            for x in card.left as usize..card.right as usize {
                assert_eq!(delta(&idle, &selected, x, y), 0);
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "需要 Windows 隐藏窗口与 Direct2D"]
fn index_group_titles_remove_decorative_numbers_and_align_left() -> Result<()> {
    let win = create_window()?;
    let mut scene = Scene::new(win.0, 1300, 900, 96)?;
    let title_x = crate::pages::index::GROUP_TITLE_X as usize;
    for light in [true, false] {
        let bg = if light { 250u8 } else { 11u8 };
        // 验证音乐平台页「已启用」「可用平台」无 01/02 前缀占位，标题直接从 GROUP_TITLE_X 起始且保留右侧统计。
        let mut hub = sources();
        hub.light = light;
        let hub_frame = capture(&mut scene, &mut hub, "item233-sources")?;
        let width = i32::from_le_bytes(hub_frame[18..22].try_into().unwrap()) as usize;
        let height = i32::from_le_bytes(hub_frame[22..26].try_into().unwrap()).unsigned_abs() as usize;
        let top_down = i32::from_le_bytes(hub_frame[22..26].try_into().unwrap()) < 0;
        let is_ink = |frame: &[u8], x: usize, y: usize| {
            let row = if top_down { y } else { height - 1 - y };
            let start = 54 + 4 * (row * width + x);
            (start..start + 3).any(|j| frame[j].abs_diff(bg) > 40)
        };
        let mut heading_ink = 0usize;
        for y in 92..116 {
            for x in title_x..(title_x + 22) {
                if is_ink(&hub_frame, x, y) {
                    heading_ink += 1;
                }
            }
        }
        assert!(
            heading_ink > 30,
            "音乐平台分区标题应紧贴左侧 GROUP_TITLE_X 绘制（无编号占位），实测 ink={heading_ink}"
        );
        // 验证右侧统计「4 SOURCES」仍正常渲染在右缘。
        let mut stat_ink = 0usize;
        for y in 92..116 {
            for x in 1160..1264 {
                if is_ink(&hub_frame, x, y) {
                    stat_ink += 1;
                }
            }
        }
        assert!(stat_ink > 25, "右侧数量统计 4 SOURCES 应保留，实测 ink={stat_ink}");

        // 验证设置页无装饰编号且捕获深浅双主题截图供目检。
        let mut settings = Model::new();
        settings.navigate(Page::Settings);
        settings.light = light;
        let settings_frame = capture(&mut scene, &mut settings, "item233-settings")?;
        let mut settings_ink = 0usize;
        for y in 92..116 {
            for x in title_x..(title_x + 22) {
                if is_ink(&settings_frame, x, y) {
                    settings_ink += 1;
                }
            }
        }
        assert!(
            settings_ink > 30,
            "设置页分区标题应紧贴左侧 GROUP_TITLE_X 绘制（无编号占位），实测 ink={settings_ink}"
        );
    }
    Ok(())
}
