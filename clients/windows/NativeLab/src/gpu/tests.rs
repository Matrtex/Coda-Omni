// 隐藏窗口实测 D2D 与 D3D 交接、玻璃取景、波纹首尾及中断连续性。
use super::*;
use crate::glass::Variant;
use windows::{
    core::w,
    Win32::{System::Com::*, UI::WindowsAndMessaging::*},
};

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
            CoUninitialize();
        }
    }
}

fn create_window() -> Result<Window> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        Ok(Window(CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Coda"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1000,
            680,
            None,
            None,
            None,
            None,
        )?))
    }
}

fn render(gpu: &mut Gpu, light: bool, progress: Option<f32>) -> Result<Vec<u8>> {
    render_with_opacity(gpu, light, progress, 1.0)
}

fn render_with_opacity(
    gpu: &mut Gpu,
    light: bool,
    progress: Option<f32>,
    opacity: f32,
) -> Result<Vec<u8>> {
    let color = D2D1_COLOR_F {
        r: if light { 0.2 } else { 0.9 },
        g: 0.15,
        b: if light { 0.8 } else { 0.3 },
        a: 1.0,
    };
    gpu.set_theme(light);
    gpu.begin();
    unsafe { gpu.context().Clear(Some(&color)) };
    gpu.surface(
        D2D_RECT_F {
            left: 80.0,
            top: 120.0,
            right: 400.0,
            bottom: 200.0,
        },
        40.0,
        light,
        opacity,
        Variant::Pill,
        0.0,
    )?;
    unsafe {
        let white = D2D1_COLOR_F {
            r: 1.0,
            g: 1.0,
            b: 1.0,
            a: 1.0,
        };
        let brush = gpu.context().CreateSolidColorBrush(&white, None)?;
        gpu.context().FillRectangle(
            &D2D_RECT_F {
                left: 100.0,
                top: 140.0,
                right: 200.0,
                bottom: 160.0,
            },
            &brush,
        );
    }
    gpu.finish(progress.map(|k| (150.0, 90.0, k)), None, true)?;
    capture::bmp(&gpu.device, &gpu.commands, &gpu.latest.pixels)
}

#[test]
#[ignore = "需要可创建隐藏窗口及 DXGI 交换链的 Windows 会话"]
fn gpu_frame_continuity() -> Result<()> {
    let window = create_window()?;
    for dpi in [96, 120, 144, 192] {
        let mut gpu = Gpu::new(window.0, 997, 663, dpi)?;
        eprintln!("{} @ {dpi} DPI", gpu.adapter());
        let bare = render_with_opacity(&mut gpu, false, None, 0.0)?;
        let half = render_with_opacity(&mut gpu, false, None, 0.5)?;
        let dark = render(&mut gpu, false, None)?;
        let center = 54 + 4 * ((170 * dpi as usize / 96) * 997 + 270 * dpi as usize / 96);
        for i in center..center + 3 {
            assert_eq!(bare[i], bare[54 + i - center]);
            let expected = (bare[i] as i16 + dark[i] as i16) / 2;
            assert!((half[i] as i16 - expected).abs() <= 1);
        }
        let pixel = |x: usize, y: usize| {
            let offset = 54 + 4 * ((y * dpi as usize / 96) * 997 + x * dpi as usize / 96);
            &dark[offset..offset + 3]
        };
        assert_eq!(dark.len(), 54 + 997 * 663 * 4);
        assert_eq!(pixel(0, 0), pixel(81, 121));
        assert_ne!(pixel(0, 0), pixel(270, 170));
        assert_eq!(pixel(150, 150), &[255, 255, 255]);
        assert!(dark == render(&mut gpu, true, Some(0.0))?);
        let mid = render(&mut gpu, true, Some(0.1))?;
        assert!(dark != mid);
        assert!(mid == render(&mut gpu, false, Some(0.0))?);
        assert!(mid != render(&mut gpu, false, Some(0.25))?);
        assert!(dark == render(&mut gpu, false, Some(1.0))?);
        assert!(dark == render(&mut gpu, false, None)?);
        assert!(gpu.frozen.is_none());
    }
    Ok(())
}

// 与原生 WPF 组件测试使用相同的明暗色阶和细线，覆盖小控件、浮层和无背景画刷。
fn glass_chart(gpu: &mut Gpu, light: bool) -> Result<Vec<u8>> {
    let palette = [
        0x121725, 0x8138aa, 0xe14a6a, 0xf5a538, 0xf9f9f9, 0x279c79, 0x168fc3, 0x161322,
    ];
    let rect = |x: f32, y: f32, w: f32, h: f32| D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    };
    gpu.set_theme(light);
    gpu.begin();
    unsafe {
        let paint = |r: D2D_RECT_F, c: u32| -> Result<()> {
            let color = D2D1_COLOR_F {
                r: (c >> 16) as f32 / 255.0,
                g: ((c >> 8) & 255) as f32 / 255.0,
                b: (c & 255) as f32 / 255.0,
                a: 1.0,
            };
            let brush = gpu.context().CreateSolidColorBrush(&color, None)?;
            gpu.context().FillRectangle(&r, &brush);
            Ok(())
        };
        for x in (0..760).step_by(40) {
            paint(
                rect(x as f32, 0.0, 40.0, 488.0),
                palette[x / 40 % palette.len()],
            )?;
        }
        for y in (32..488).step_by(64) {
            paint(rect(0.0, y as f32, 760.0, 4.0), 0xffffff)?;
        }
        for y in (60..488).step_by(64) {
            paint(rect(0.0, y as f32, 760.0, 2.0), 0)?;
        }
    }
    for (r, radius, variant, press) in [
        (rect(58., 40., 644., 52.), 26., Variant::Pill, 0.0),
        (rect(58., 164., 304., 156.), 22., Variant::Panel, 0.0),
        (rect(438., 164., 264., 156.), 16., Variant::Panel, 0.7),
        (rect(58., 396., 34., 34.), 17., Variant::Chip, 0.6),
        (rect(152., 386., 220., 54.), 18., Variant::Standalone, 0.45),
        (rect(454., 386., 240., 54.), 18., Variant::FeatheredNav, 0.0),
    ] {
        gpu.surface(r, radius, light, 1.0, variant, press)?;
    }
    gpu.finish(None, None, true)?;
    capture::bmp(&gpu.device, &gpu.commands, &gpu.latest.pixels)
}

// 29891a7 的 LiquidGlassSurface 在相同色表上通过 RenderTargetBitmap 得到的 RGB 锚点。
// 顶边、副高光、色带分界、阴影、按压、无取景层与羽化导航均参与校验。
fn check_reference(bmp: &[u8], dpi: u32, light: bool) {
    let width = 760 * dpi as usize / 96;
    let rgb = |x: usize, y: usize| {
        let i = 54 + 4 * (y * width + x);
        [bmp[i + 2], bmp[i + 1], bmp[i]]
    };
    if dpi == 96 {
        for (x, y, day, night) in [
            (97, 40, [239, 128, 153], [192, 49, 82]),
            (97, 41, [255, 154, 181], [204, 58, 92]),
            (119, 60, [222, 171, 116], [159, 92, 21]),
            (157, 84, [253, 228, 194], [160, 139, 111]),
            (337, 66, [169, 172, 179], [21, 25, 37]),
            (216, 95, [38, 152, 118], [33, 134, 104]),
            (87, 185, [232, 143, 172], [174, 45, 86]),
            (160, 224, [253, 226, 190], [159, 138, 110]),
            (283, 254, [151, 172, 187], [17, 58, 84]),
            (133, 325, [241, 162, 55], [216, 146, 49]),
            (560, 242, [149, 230, 238], [38, 149, 160]),
            (75, 413, [232, 184, 250], [156, 94, 176]),
            (173, 435, [251, 252, 255], [33, 35, 40]),
            (640, 410, [108, 111, 121], [18, 21, 33]),
            (663, 413, [70, 74, 86], [17, 22, 33]),
        ] {
            let expected = if light { day } else { night };
            let actual = rgb(x, y);
            for i in 0..3 {
                assert!(
                    actual[i].abs_diff(expected[i]) <= 4,
                    "{light} ({x},{y}) {actual:?} != {expected:?}"
                );
            }
        }
    }
    let px = |v: f32| (v * dpi as f32 / 96.0f32).round_ties_even() as usize;
    for (x, y, w, h, day, night) in [
        (58., 40., 644., 52., [186, 181, 185], [87, 81, 93]),
        (58., 164., 304., 156., [187, 184, 184], [92, 90, 96]),
        (438., 164., 264., 156., [190, 202, 200], [86, 104, 107]),
        (58., 396., 34., 34., [217, 147, 206], [159, 73, 148]),
        (152., 386., 220., 54., [250, 250, 251], [36, 37, 43]),
        (454., 386., 240., 54., [190, 192, 202], [41, 45, 56]),
    ] {
        let mut total = [0u64; 3];
        let mut count = 0;
        for j in px(y)..px(y + h) {
            for i in px(x)..px(x + w) {
                let sample = rgb(i, j);
                for k in 0..3 {
                    total[k] += u64::from(sample[k]);
                }
                count += 1;
            }
        }
        let mean = total.map(|v| ((v + count / 2) / count) as u8);
        let expected = if light { day } else { night };
        for k in 0..3 {
            assert!(
                mean[k].abs_diff(expected[k]) <= 3,
                "{dpi} DPI ({x},{y}) {mean:?} != {expected:?}"
            );
        }
    }
}

#[test]
#[ignore = "需要可创建隐藏窗口及 DXGI 交换链的 Windows 会话"]
fn gpu_material_against_wpf() -> Result<()> {
    let window = create_window()?;
    for dpi in [96, 120, 144, 192] {
        let mut gpu = Gpu::new(window.0, 760 * dpi / 96, 488 * dpi / 96, dpi)?;
        for (light, name) in [(true, "light"), (false, "dark")] {
            let bmp = glass_chart(&mut gpu, light)?;
            check_reference(&bmp, dpi, light);
            if let Some(dir) = std::env::var_os("CODA_GLASS_CAPTURE") {
                std::fs::write(Path::new(&dir).join(format!("rust-{name}-{dpi}.bmp")), &bmp)?;
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "需要隐藏窗口测试指定底图与叠层隔离"]
fn capture_preserves_foreground_and_is_scoped() -> Result<()> {
    let window = create_window()?;
    let mut gpu = Gpu::new(window.0, 900, 500, 144)?;
    let area = D2D_RECT_F {
        left: 120.,
        top: 80.,
        right: 420.,
        bottom: 136.,
    };
    let red = D2D1_COLOR_F {
        r: 1.,
        g: 0.,
        b: 0.,
        a: 1.,
    };
    let blue = D2D1_COLOR_F {
        r: 0.,
        g: 0.,
        b: 1.,
        a: 1.,
    };
    let render = |gpu: &mut Gpu, capture: bool, overlay: bool| -> Result<Vec<u8>> {
        gpu.begin();
        unsafe {
            gpu.context().Clear(Some(&red));
        }
        if capture {
            gpu.capture_backdrop(area)?;
        }
        if overlay {
            unsafe {
                gpu.context().Clear(Some(&blue));
            }
        }
        gpu.surface(area, 26., false, 1., Variant::Pill, 0.)?;
        gpu.finish(None, None, true)?;
        capture::bmp(&gpu.device, &gpu.commands, &gpu.latest.pixels)
    };
    let plain = render(&mut gpu, false, false)?;
    let isolated = render(&mut gpu, true, true)?;
    let live = render(&mut gpu, false, true)?;
    let center = 54 + 4 * (162 * 900 + 405);
    assert_eq!(plain[center..center + 3], isolated[center..center + 3]);
    assert_ne!(live[center..center + 3], isolated[center..center + 3]);
    assert_eq!(isolated[54..57], [255, 0, 0]);
    assert!(gpu.backdrop.is_none());
    Ok(())
}
