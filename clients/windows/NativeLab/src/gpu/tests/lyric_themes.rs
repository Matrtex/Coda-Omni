// 在隐藏交换链验证两种外观下的七张主题卡片及实际点击命中区。
use super::create_window;
use crate::{
    model::{Action, Model, Page},
    shell::{Cmd, DesktopLyricsPreset},
    view::Scene,
};
use windows::core::Result;

#[test]
#[ignore = "需要 Windows 隐藏窗口与 Direct2D"]
fn lyric_theme_cards_render_and_switch_in_both_modes() -> Result<()> {
    let win = create_window()?;
    let mut scene = Scene::new(win.0, 1300, 840, 96)?;
    for light in [true, false] {
        let mut m = Model::new();
        m.light = light;
        m.navigate(Page::Settings);
        m.scroll = 170.;
        let out = std::env::var_os("CODA_QA_FRAMES").map(|dir| {
            std::path::PathBuf::from(dir).join(if light {
                "themes-light.bmp"
            } else {
                "themes-dark.bmp"
            })
        });
        scene.frame(&mut m, out.as_deref())?;
        for preset in DesktopLyricsPreset::ALL {
            if preset == DesktopLyricsPreset::AlbumDynamic {
                let cmd = Action::Do(Cmd::DesktopColorPreset(preset));
                let r = m
                    .hotspots
                    .iter()
                    .find(|(_, a)| *a == cmd)
                    .expect(preset.label())
                    .0;
                let (x, y) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
                assert_eq!(m.hit(x, y), Some(cmd));
                m.down(x, y);
                m.up(x, y, false);
                assert_eq!(m.shell.prefs.desktop_color_preset, preset);
                scene.frame(&mut m, None)?;
            } else {
                // 6 张主题卡不再注册整卡点击，仅响应左右双球独立点击。
                assert!(!m
                    .hotspots
                    .iter()
                    .any(|(_, a)| *a == Action::Do(Cmd::DesktopColorPreset(preset))));
                for right in [false, true] {
                    let cmd = Action::Do(Cmd::DesktopOrb(preset, right));
                    let r = m
                        .hotspots
                        .iter()
                        .find(|(_, a)| *a == cmd)
                        .expect(preset.label())
                        .0;
                    let (x, y) = ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
                    assert_eq!(m.hit(x, y), Some(cmd));
                    m.down(x, y);
                    m.up(x, y, false);
                    assert_eq!(m.shell.prefs.lyric_pair()[usize::from(right)], preset);
                    scene.frame(&mut m, None)?;
                }
            }
        }
    }
    Ok(())
}
