// 校验侧栏导航选中色、各页面图标的实际着色与歌单封面外描边。
use super::create_window;
use crate::{
    media::Playlist,
    model::{Action, Model, Page},
    online::{Plugin, Shelf},
    shell::Cmd,
    sidebar::{icon_tone, nav_text_ink},
    view::Scene,
};
use windows::core::Result;

#[test]
fn selected_icons_use_theme_coral_without_tinting_text_or_inactive_rows() {
    for (light, accent, neutral, text) in [
        (true, 0xe52240, 0x4e525c, 0x101624),
        (false, 0xfa2d48, 0x9a9ea8, 0xffffff),
    ] {
        assert_eq!(icon_tone(light, true), accent);
        assert_eq!(icon_tone(light, false), neutral);
        assert_eq!(nav_text_ink(light, true).0, text);
        assert!(nav_text_ink(light, true).1 > nav_text_ink(light, false).1);
    }
}

#[test]
#[ignore = "需要 Windows 图形设备与隐藏窗口，读回侧栏图标像素"]
fn only_the_selected_navigation_icon_or_playlist_border_is_coral() -> Result<()> {
    let window = create_window()?;
    let mut scene = Scene::new(window.0, 256, 840, 96)?;
    let mut m = Model::fixture();
    let mut plugin = Plugin::default();
    plugin.id = "fixture".into();
    plugin.name = "测试声源".into();
    plugin.enabled = true;
    plugin.logged_in = true;
    m.online.plugins.push(plugin);
    let mut shelf = Shelf::default();
    shelf.source = "fixture".into();
    shelf.id = "cloud".into();
    shelf.account = true;
    shelf.kind = "playlist".into();
    shelf.name = "云端歌单".into();
    m.online.shelves.push(shelf.clone());
    m.shell.detail = Some(shelf);
    m.media
        .playlists
        .push(Playlist::new("本地歌单".into(), vec![]));
    m.media
        .playlists
        .push(Playlist::new("封面歌单".into(), vec![0]));
    let go = |page| Action::Do(Cmd::Go(page));
    let rows = [
        (Page::Wall, go(Page::Wall)),
        (Page::Home, Action::Home),
        (Page::Discover, go(Page::Discover)),
        (Page::Flow, go(Page::Flow)),
        (Page::Home, Action::Stage),
        (Page::Favorites, go(Page::Favorites)),
        (Page::Report, go(Page::Report)),
        (Page::Remote, Action::Do(Cmd::Shelf(0, false))),
        (Page::Playlist(0), go(Page::Playlist(0))),
        (Page::Playlist(1), go(Page::Playlist(1))),
    ];
    for light in [true, false] {
        m.light = light;
        scene.gpu.set_theme(light);
        for (page, selected) in rows.into_iter().chain([(Page::Search, go(Page::Wall))]) {
            m.page = page;
            m.stage.open = selected == Action::Stage;
            m.hotspots.clear();
            scene.gpu.begin();
            scene.p.clear(0, 1.);
            scene.sidebar(&mut m)?;
            let bmp = scene.gpu.finish_and_readback(None, false)?;
            if matches!(page, Page::Wall | Page::Playlist(1)) {
                if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
                    let name = format!("sidebar-{page:?}-{light}.bmp");
                    std::fs::write(std::path::PathBuf::from(dir).join(name), &bmp).unwrap();
                }
            }
            let pixel = |x: usize, y: usize| {
                let i = 54 + 4 * (y * 256 + x);
                let [b, g, r]: [u8; 3] = bmp[i..i + 3].try_into().unwrap();
                r.saturating_sub(g) > 105 && r.saturating_sub(b) > 90
            };
            for (target, action) in rows {
                let (r, _) = m.hotspots.iter().find(|(_, a)| *a == action).unwrap();
                let top = r.top as usize;
                // 有封面时只检查图像上方的描边，避免把封面本身的红色计入选中态。
                let band = if target == Page::Playlist(1) {
                    top + 3..top + 6
                } else {
                    top + 6..top + 28
                };
                let red = band
                    .flat_map(|y| (23..49).map(move |x| (x, y)))
                    .filter(|&(x, y)| pixel(x, y))
                    .count();
                assert_eq!(
                    red >= 4,
                    action == selected,
                    "{light} {selected:?} {action:?} {red}"
                );
            }
        }
    }
    Ok(())
}
