// 回读隐藏窗口的实际像素，验证歌手头图底边与原始画布逐像素一致。
use super::*;
use windows::{
    core::w,
    Win32::{System::Com::*, UI::WindowsAndMessaging::*},
};

#[test]
fn artist_opacity_eases_monotonically_to_transparent() {
    for bright in [false, true] {
        let stops = artist_hero_opacity_stops(bright);
        assert_eq!(stops[0].1 >> 24, 255);
        assert_eq!(stops.last(), Some(&(1., 0)));
        for pair in stops.windows(2) {
            let [(p0, c0), (p1, c1)] = [pair[0], pair[1]];
            assert!(p1 > p0 && c0 > c1);
            assert!((c0 >> 24) - (c1 >> 24) <= 60);
        }
        if bright {
            let button = stops
                .iter()
                .find(|(p, _)| (*p - 0.89).abs() < 0.01)
                .unwrap();
            assert!(button.1 >> 24 >= 0x4f, "按钮背后应保留足够的肖像细节");
        }
    }
}

#[test]
#[ignore = "需要 Windows 图形设备和隐藏窗口，覆盖明暗主题与四档 DPI"]
fn artist_fade_matches_backdrop_at_fractional_scroll_offsets() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Hero"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1000,
            680,
            None,
            None,
            None,
            None,
        )?;
        for dpi in [96, 120, 144, 192] {
            let width = 1000 * dpi / 96;
            let mut scene = Scene::new(hwnd, width, 560 * dpi / 96, dpi)?;
            let scale = dpi as f32 / 96.;
            for light in [true, false] {
                let mut tone = crate::poster::build_detail_tone_palette(
                    None,
                    "artist",
                    "测试",
                    DetailEntityKind::Artist,
                    light,
                    None,
                );
                tone.is_bright_backdrop = light;
                tone.canvas_top = if light { 0xf8f8fa } else { 0x121317 };
                tone.canvas_bottom = if light { 0xd1e3ed } else { 0x27324a };
                scene.gpu.begin();
                scene.p.clear(0, 1.);
                scene.paint_detail_backdrop(&tone)?;
                let reference = scene.gpu.finish_and_readback(None, false)?;
                for (scroll, aspect) in [(0.25, 1), (46.375, 3), (118.49, 1), (250.75, 3)] {
                    let pixels = crate::covers::Pixels {
                        width: aspect * 16,
                        height: 16,
                        bgra: [0x20, 0x40, 0xd0, 0xff].repeat(aspect as usize * 256),
                    };
                    let bmp = crate::album::upload(&scene.p.dc, &pixels)?;
                    let hero = rect(WORKSPACE_LEFT, -scroll, 1000. - WORKSPACE_LEFT, 380.);
                    scene.gpu.begin();
                    scene.p.clear(0, 1.);
                    scene.paint_detail_backdrop(&tone)?;
                    scene.p.clip(hero);
                    scene.draw_artist_background(&Shelf::default(), hero, &tone, Some(&bmp))?;
                    scene.p.unclip();
                    let actual = scene.gpu.finish_and_readback(None, false)?;
                    let edge = (hero.bottom * scale).floor() as usize;
                    let row = |y: usize| {
                        let stride = width as usize * 4;
                        54 + y * stride + (WORKSPACE_LEFT * scale).ceil() as usize * 4
                            ..54 + (y + 1) * stride
                    };
                    let inside = row(edge - (80. * scale) as usize);
                    assert!(actual[inside.clone()] != reference[inside]);
                    for y in edge - 1..=edge + 1 {
                        let r = row(y);
                        assert!(
                            actual[r.clone()] == reference[r],
                            "底边残影 dpi={dpi} light={light} scroll={scroll} y={y}"
                        );
                    }
                }
            }
        }
        DestroyWindow(hwnd)?;
        CoUninitialize();
    }
    Ok(())
}
