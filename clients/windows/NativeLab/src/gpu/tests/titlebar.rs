// 用 Direct2D 像素读回核对普通页和舞台的窗口按钮、命中区域与悬停反馈。
use super::create_window;
use crate::{
    model::{Action, Model},
    poster::color_math::{compute_relative_luminance, pack_rgb, rgb_u32_to_hsl},
    shell::Cmd,
    view::Scene,
};
use windows::core::Result;

const WIDTH: usize = 256;

fn pixel(bmp: &[u8], x: usize, y: usize) -> u32 {
    let i = 54 + 4 * (y * WIDTH + x);
    pack_rgb(bmp[i + 2], bmp[i + 1], bmp[i])
}

fn check_color(index: usize, color: u32) {
    let [hue, saturation, _] = rgb_u32_to_hsl(color);
    let matches = match index {
        0 => (25.0..=50.0).contains(&hue),
        1 => (140.0..=175.0).contains(&hue),
        _ => !(15.0..=345.0).contains(&hue),
    };
    assert!(matches && saturation > 0.3, "{index} {color:06x}");
}

#[test]
#[ignore = "需要 Windows 图形设备和隐藏窗口"]
fn caption_lights_distinguish_actions_on_pages_and_colored_stages() -> Result<()> {
    let window = create_window()?;
    let mut scene = Scene::new(window.0, WIDTH as u32, 80, 96)?;
    for (stage, light, background, maximized) in [
        (false, true, 0xfafafa, false),
        (false, false, 0x141518, true),
        (true, false, 0x0b3772, false),
        (true, true, 0xf8dbb7, true),
        (true, false, 0x42614b, true),
        (true, true, 0xf5b8b8, false),
    ] {
        let mut m = Model::new();
        m.light = light;
        m.stage.open = stage;
        m.stage.frame.scale = 1.;
        m.stage.frame.y = 0.;
        m.shell.maximized = maximized;
        scene.gpu.set_theme(light);
        let mut draw = |m: &mut Model, name: &str| -> Result<Vec<u8>> {
            m.hotspots.clear();
            m.shell.micro.begin();
            scene.gpu.begin();
            scene.p.clear(background, 1.);
            scene.titlebar(m)?;
            let bmp = scene.gpu.finish_and_readback(None, false)?;
            if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
                let file = format!("caption-{background:06x}-{name}.bmp");
                std::fs::write(std::path::PathBuf::from(dir).join(file), &bmp).unwrap();
            }
            Ok(bmp)
        };
        let y = if maximized { 22 } else { 25 };
        let idle = draw(&mut m, "idle")?;
        assert!(!m.shell.micro.moving());
        for i in 0..3 {
            check_color(i, pixel(&idle, WIDTH - 51 + 12 * i, y));
        }

        m.cursor = (WIDTH as f32 - 12., y as f32);
        m.update_surface_animation(0.3);
        assert_eq!(m.shell.chrome.v, 1.);
        let open = draw(&mut m, "open")?;
        let centers = [WIDTH - 90, WIDTH - 60, WIDTH - 30];
        for (i, cmd) in [Cmd::Minimize, Cmd::Maximize, Cmd::Close]
            .into_iter()
            .enumerate()
        {
            let x = centers[i];
            m.cursor = (x as f32, y as f32);
            assert_eq!(m.hit(m.cursor.0, m.cursor.1), Some(Action::Do(cmd)));
            m.motion_tick(0.3);
            let hover = draw(&mut m, &format!("{cmd:?}"))?;
            assert!(!m.shell.micro.moving());
            for (j, cx) in centers.into_iter().enumerate() {
                // 在图标以外取圆面颜色，再检查中心存在深色图标笔画。
                let base = pixel(&open, cx + 6, y + 2);
                let tint = pixel(&hover, cx + 6, y + 2);
                check_color(j, base);
                check_color(j, tint);
                if i == j {
                    assert!(compute_relative_luminance(tint) > compute_relative_luminance(base));
                    let ink = (y - 5..y + 5).any(|py| {
                        (cx - 5..cx + 5)
                            .any(|px| compute_relative_luminance(pixel(&hover, px, py)) < 0.12)
                    });
                    assert!(ink);
                } else {
                    assert_eq!(base, tint);
                }
            }
        }
        m.cursor = (0., 70.);
        m.update_surface_animation(0.3);
        assert_eq!(m.shell.chrome.v, 0.);
        assert!(!m.shell.micro.moving());
        assert!(idle == draw(&mut m, "settled")?);
    }
    Ok(())
}
