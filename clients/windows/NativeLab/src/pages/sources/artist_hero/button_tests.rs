// 对照原版歌手页三键模板的离屏测量值，核对图标重心、按压半径和不随动画漂移的命中区。
use super::*;
use windows::{
    core::w,
    Win32::{System::Com::*, UI::WindowsAndMessaging::*},
};

fn sample(
    scene: &mut Scene,
    m: &mut Model,
    dpi: u32,
    dt: f32,
    name: &str,
    factor: f32,
) -> Result<()> {
    m.motion_tick(dt);
    m.shell.micro.begin();
    m.hotspots.clear();
    scene.gpu.begin();
    scene.p.clear(0x0b0b0d, 1.);
    scene.artist_buttons(m, 120., 60., false)?;
    let pixels = scene.gpu.finish_and_readback(None, false)?;
    if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
        let path = std::path::PathBuf::from(dir).join(format!("{name}-artist-controls-{dpi}.bmp"));
        std::fs::write(path, &pixels).unwrap();
    }
    let scale = dpi as f32 / 96.;
    let w = (240. * scale) as usize;
    let red = |x: usize, y: usize| pixels[54 + (y * w + x) * 4 + 2] as f32;
    let (mut mx, mut my, mut mass) = (0., 0., 0.);
    let bg = red(w / 2, (45. * scale) as usize);
    for y in (48. * scale) as usize..(72. * scale) as usize {
        for x in (108. * scale) as usize..(132. * scale) as usize {
            let weight = (bg - red(x, y)).max(0.);
            mx += ((x as f32 + 0.5) / scale - 120.) * weight;
            my += ((y as f32 + 0.5) / scale - 60.) * weight;
            mass += weight;
        }
    }
    // 原版实测黑色三角形的墨色重心位于白圆中心右侧约 0.72 DIP。
    let dx = mx / mass;
    let dy = my / mass;
    assert!(
        (dx - 0.72 * factor).abs() < 0.20 && dy.abs() < 0.14,
        "{name} {dpi} DPI ({dx}, {dy})"
    );
    if factor == 1. {
        // 原版在四档 DPI 的等效着墨面积，防止少一层抗锯齿遮罩后小图标变粗。
        let reference = match dpi {
            96 => 126.59,
            120 => 127.44,
            144 => 128.53,
            192 => 129.43,
            _ => unreachable!(),
        };
        let area = mass / ((bg - 16.) * scale * scale);
        assert!((area - reference).abs() < 2.2, "{name} {dpi} DPI {area}");
    }
    let y = (60. * scale) as usize;
    for side in [-1., 1.] {
        let px = |d: f32| red(((120. + d * side) * scale) as usize, y);
        assert!(px(26. * factor - 1.1) > 220. && px(26. * factor + 1.1) < 60.);
    }
    for (x, cmd) in [
        (60., Cmd::ArtistInfo),
        (120., Cmd::DetailPlay(false)),
        (180., Cmd::FollowArtist),
    ] {
        assert_eq!(m.hit(x, 60.), Some(Action::Do(cmd)));
    }
    assert!(m.hit(150., 60.).is_none());
    Ok(())
}

#[test]
#[ignore = "使用隐藏窗口实测 Direct2D 图标与圆心位置"]
fn hero_buttons_match_wpf_at_four_dpis() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Artist"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            480,
            240,
            None,
            None,
            None,
            None,
        )?;
        for dpi in [96, 120, 144, 192] {
            let mut scene = Scene::new(hwnd, 240 * dpi / 96, 120 * dpi / 96, dpi)?;
            let mut m = Model::new();
            sample(&mut scene, &mut m, dpi, 0., "rust", 1.)?;
            m.pointer(120., 60.);
            sample(&mut scene, &mut m, dpi, 0.22, "rust-hover", 1.08)?;
            m.down(120., 60.);
            sample(&mut scene, &mut m, dpi, 0.09, "rust-pressed", 0.92)?;
            m.up(120., 60., true);
            m.pointer(0., 0.);
            sample(&mut scene, &mut m, dpi, 0.18, "rust-exit", 1.)?;
        }
        DestroyWindow(hwnd)?;
        CoUninitialize();
    }
    Ok(())
}
