// 在同一隐藏交换链上切换窗口、DPI 和手动档位，验证按钮与实际像素坐标一致。
use super::create_composition_window;
use crate::{
    model::{Action, Model, Page},
    shell::Cmd,
    ui_scale::{fit, requested, OPTIONS},
    view::Scene,
    window_rect::FrameLayout,
};
use windows::core::Result;

#[test]
#[ignore = "需要 Windows 隐藏窗口和 DirectComposition"]
fn mixed_dpi_scale_hits_and_rebuilds_on_existing_swap_chain() -> Result<()> {
    let window = create_composition_window()?;
    let mut scene = Scene::new_for_layout(window.0, FrameLayout::new(1300, 840, 96, true, false))?;
    for (w, h, system, selected) in [
        (1280, 680, 96, 0),
        (1366, 728, 120, 125),
        (1366, 728, 144, 200),
        (1920, 1040, 144, 75),
        (1920, 1040, 192, 0),
        (2560, 1392, 168, 85),
        (3840, 2064, 192, 0),
        (3840, 2064, 96, 100),
        (1280, 680, 96, 90),
    ] {
        let dpi = fit(w, h, requested(system, selected), true);
        let layout = FrameLayout::new(w, h, dpi, true, false);
        scene.resize(layout)?;
        let mut m = Model::fixture();
        m.navigate(Page::Settings);
        m.shell.prefs.ui_scale = selected;
        let out = std::env::var_os("CODA_QA_FRAMES").map(|dir| {
            std::path::PathBuf::from(dir).join(format!("scale-{w}-{system}-{selected}.bmp"))
        });
        scene.frame(&mut m, out.as_deref())?;
        assert_eq!(scene.gpu.dpi(), dpi);
        let scale = dpi as f32 / 96.;
        m.command(Cmd::Pop(crate::shell::Panel::ScaleMenu));
        m.tick(0.35);
        scene.frame(&mut m, None)?;
        for (pct, _) in OPTIONS {
            let action = Action::Do(Cmd::UiScale(pct));
            let (r, _) = m
                .hotspots
                .iter()
                .find(|(_, a)| *a == action)
                .expect("档位可见");
            assert!(r.left > 240. && r.right <= scene.w && r.top > 0. && r.bottom < scene.h);
            let to_dip =
                |v: f32| ((v * scale).round() + layout.inset_px as f32) / scale - layout.inset_dip;
            let x = to_dip((r.left + r.right) * 0.5);
            let y = to_dip((r.top + r.bottom) * 0.5);
            assert_eq!(m.hit(x, y), Some(action));
            m.down(x, y);
            m.up(x, y, false);
            assert_eq!(m.shell.prefs.ui_scale, pct);
            m.tick(0.35);
            m.command(Cmd::Pop(crate::shell::Panel::ScaleMenu));
            m.tick(0.35);
            scene.frame(&mut m, None)?;
        }
        m.hide_panel();
        m.tick(0.35);
        m.leave_pointer(true);
        m.navigate(Page::Flow);
        scene.frame(&mut m, None)?;
        assert_eq!(
            m.hit((scene.w + 240.) * 0.5, (scene.h - 192.) * 0.5),
            Some(Action::Do(Cmd::Flow(0)))
        );
        m.click(Action::Stage);
        for _ in 0..60 {
            m.tick(1. / 60.);
        }
        let out = std::env::var_os("CODA_QA_FRAMES").map(|dir| {
            std::path::PathBuf::from(dir).join(format!("stage-{w}-{system}-{selected}.bmp"))
        });
        scene.frame(&mut m, out.as_deref())?;
        let stage = crate::stage::layout::StageLayout::compute(scene.w, scene.h);
        assert_eq!(
            m.hit(stage.transport_cx, stage.controls_y),
            Some(Action::Toggle)
        );
        assert!(!m.animated());
        scene.frame_interactive(&mut m, false)?;
        assert_eq!(
            scene.frame_interactive(&mut m, false)?,
            crate::gpu::FrameOutcome::SkippedStatic
        );
    }
    Ok(())
}
