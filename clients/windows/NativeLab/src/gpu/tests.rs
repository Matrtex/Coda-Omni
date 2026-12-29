// 隐藏窗口实测 D2D 与 D3D 交接、玻璃取景、波纹首尾及中断连续性。
use super::*;
mod detail_titles;
mod lyric_themes;
mod index;
mod index_visuals;
mod optical;
mod phase2;
mod profile_bench;
mod sidebar;
mod startup_bench;
mod titlebar;
mod ui_scale;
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
        (rect(58., 396., 34., 34.), 17., Variant::Pill, 0.6),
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

fn create_composition_window() -> Result<Window> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        Ok(Window(CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP,
            w!("STATIC"),
            w!("CodaChrome"),
            WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_MAXIMIZEBOX,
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

#[test]
#[ignore = "需要支持 DirectComposition 的隐藏窗口验证圆角、外阴影、描边、颗粒与最大化切换"]
fn framed_chrome_corners_shadow_stroke_grain_and_maximize() -> Result<()> {
    let window = create_composition_window()?;
    let bgra = |bmp: &[u8], w: usize, x: usize, y: usize| {
        let i = 54 + 4 * (y * w + x);
        [bmp[i], bmp[i + 1], bmp[i + 2], bmp[i + 3]]
    };

    // 1. 跨 DPI 验证 24 DIP 连续圆角、10 DIP 外阴影留白、深浅背景色、银盐微颗粒、深浅边缘框与波纹裁切。
    for dpi in [96u32, 120, 144, 192] {
        let total_w = 1000 * dpi / 96;
        let total_h = 680 * dpi / 96;
        let layout = FrameLayout::new(total_w, total_h, dpi, true, false);
        let mut gpu = Gpu::new_framed(window.0, layout)?;
        let paint = crate::paint::Paint::new(gpu.context())?;
        let draw_shell = |gpu: &mut Gpu, light: bool, wave: Option<f32>| -> Result<Vec<u8>> {
            let wave_arg = wave.map(|k| (layout.content_w_dip - 50.0, 20.0, k));
            gpu.set_theme(light);
            gpu.prepare_wave(wave_arg);
            gpu.begin();
            paint.clear(if light { 0xfafafb } else { 0x0b0b0d }, 1.0);
            paint.poster_grain(
                crate::paint::rect(
                    240.0,
                    0.0,
                    layout.content_w_dip - 240.0,
                    layout.content_h_dip,
                ),
                light,
                if light { 0.052 } else { 0.068 },
            );
            paint.fill(
                crate::paint::rect(0.0, 0.0, 240.0, layout.content_h_dip),
                0.0,
                if light { 0xf3f3f5 } else { 0x111114 },
                1.0,
            );
            paint.poster_grain(
                crate::paint::rect(0.0, 0.0, 240.0, layout.content_h_dip),
                light,
                if light { 0.044 } else { 0.056 },
            );
            gpu.finish_and_readback(wave_arg, true)
        };

        let dark = draw_shell(&mut gpu, false, None)?;
        let light = draw_shell(&mut gpu, true, None)?;
        let w = total_w as usize;
        let inset = layout.inset_px as usize;
        let scale = dpi as f32 / 96.0;

        // 左上角外留白极角透明无色，右下阴影留白有纯黑投影且深色强于浅色。
        let outer_tl = bgra(&dark, w, 0, 0);
        assert_eq!(&outer_tl[..3], &[0, 0, 0]);
        assert!(outer_tl[3] <= 3, "dpi={dpi} outer_tl={outer_tl:?}");

        let shadow_x = total_w as usize - inset + 1;
        let shadow_y = total_h as usize / 2;
        let dark_shadow = bgra(&dark, w, shadow_x, shadow_y);
        let light_shadow = bgra(&light, w, shadow_x, shadow_y);
        assert_eq!(&dark_shadow[..3], &[0, 0, 0]);
        assert_eq!(&light_shadow[..3], &[0, 0, 0]);
        assert!(dark_shadow[3] > 0, "dpi={dpi} dark_shadow={dark_shadow:?}");
        assert!(
            light_shadow[3] > 0,
            "dpi={dpi} light_shadow={light_shadow:?}"
        );
        assert!(dark_shadow[3] >= light_shadow[3]);

        // 24 DIP 连续圆角外接框角点位于圆角外，必须保持透明/极轻阴影；圆角内侧满不透明。
        let corner_outside = bgra(&dark, w, inset, inset);
        assert!(
            corner_outside[3] < 40,
            "dpi={dpi} corner={corner_outside:?}"
        );
        let inside_pt = inset + (26.0 * scale).round() as usize;
        assert_eq!(bgra(&dark, w, inside_pt, inside_pt)[3], 255);
        assert_eq!(bgra(&light, w, inside_pt, inside_pt)[3], 255);

        // 核对深浅主题工作区与侧栏基准底色及银盐颗粒实际扰动。
        let ws_x0 = inset + (320.0 * scale).round() as usize;
        let ws_y0 = inset + (120.0 * scale).round() as usize;
        let sb_x0 = inset + (60.0 * scale).round() as usize;
        let check_grain_region = |bmp: &[u8], x0: usize, y0: usize, expected_rgb: [u8; 3]| {
            let mut sum = [0u64; 3];
            let mut min_r = 255u8;
            let mut max_r = 0u8;
            let mut n = 0u64;
            for y in y0..y0 + 32 {
                for x in x0..x0 + 32 {
                    let p = bgra(bmp, w, x, y);
                    assert_eq!(p[3], 255);
                    let rgb = [p[2], p[1], p[0]];
                    min_r = min_r.min(rgb[0]);
                    max_r = max_r.max(rgb[0]);
                    for k in 0..3 {
                        sum[k] += u64::from(rgb[k]);
                    }
                    n += 1;
                }
            }
            for k in 0..3 {
                let mean = (sum[k] / n) as u8;
                assert!(
                    mean.abs_diff(expected_rgb[k]) <= 3,
                    "dpi={dpi} mean={mean} expected={expected_rgb:?}"
                );
            }
            assert!(max_r > min_r, "dpi={dpi} 银盐颗粒未生效 ({min_r}..{max_r})");
        };
        check_grain_region(&dark, ws_x0, ws_y0, [0x0b, 0x0b, 0x0d]);
        check_grain_region(&light, ws_x0, ws_y0, [0xfa, 0xfa, 0xfb]);
        check_grain_region(&dark, sb_x0, ws_y0, [0x11, 0x11, 0x14]);
        check_grain_region(&light, sb_x0, ws_y0, [0xf3, 0xf3, 0xf5]);

        // 边缘框：深色顶边叠加亚像素亮微边，浅色顶边零黑边。
        let top_mid_x = total_w as usize / 2;
        let dark_edge = bgra(&dark, w, top_mid_x, inset);
        let light_edge = bgra(&light, w, top_mid_x, inset);
        assert!(dark_edge[2] > 0x0b, "dpi={dpi} dark_edge={dark_edge:?}");
        assert!(light_edge[2] >= 0xf6, "dpi={dpi} light_edge={light_edge:?}");

        // 主题波纹进行中仍严格裁切在 24 DIP 圆角内。
        let wave = draw_shell(&mut gpu, false, Some(0.35))?;
        assert!(bgra(&wave, w, inset, inset)[3] < 40);

        drop(paint);
        drop(gpu);

        // 2. 最大化态：取消 10 DIP 阴影留白和圆角，(0, 0) 像素直接满不透明且可反复重建目标。
        let max_layout = FrameLayout::new(total_w, total_h, dpi, true, true);
        let mut max_gpu = Gpu::new_framed(window.0, max_layout)?;
        let max_paint = crate::paint::Paint::new(max_gpu.context())?;
        max_gpu.set_theme(false);
        max_gpu.begin();
        max_paint.clear(0x111114, 1.0);
        let max_bmp = max_gpu.finish_and_readback(None, true)?;
        let max_tl = bgra(&max_bmp, w, 0, 0);
        assert_eq!(
            max_tl,
            [0x14, 0x11, 0x11, 255],
            "dpi={dpi} max_tl={max_tl:?}"
        );
        drop(max_paint);
        drop(max_gpu);
    }
    // 3. 最大化播放舞台（含 StageLayerCache 稳态命中帧）所有像素保持严格不透明 (alpha == 255)，绝不透出桌面窗口。
    {
        let max_layout = FrameLayout::new(1280, 760, 96, true, true);
        let mut scene = crate::view::Scene::new_for_layout(window.0, max_layout)?;
        let mut m = crate::model::Model::fixture();
        m.shell.maximized = true;
        m.click(crate::model::Action::Toggle);
        m.click(crate::model::Action::Stage);
        for _ in 0..40 {
            m.tick(0.016);
        }
        assert!(m.stage.open && !m.stage.moving());
        let tmp = std::env::temp_dir().join(format!("coda-max-stage-{}.bmp", std::process::id()));
        for frame_idx in 0..3 {
            m.tick(0.016);
            scene.frame(&mut m, Some(&tmp))?;
            let bmp = std::fs::read(&tmp).unwrap();
            for (px, py) in [(0, 0), (1279, 0), (0, 759), (1279, 759), (640, 380), (200, 500)] {
                let p = bgra(&bmp, 1280, px, py);
                assert_eq!(p[3], 255, "frame={frame_idx} ({px},{py}) alpha={}", p[3]);
            }
        }
        let _ = std::fs::remove_file(&tmp);
        assert!(scene.stage_cache.stats().0 >= 1);
    }
    Ok(())
}

#[test]
#[ignore = "读取真实交换链，区分连续曲率与普通圆弧"]
fn continuous_fill_clip_and_outline_match_at_all_four_corners() -> Result<()> {
    use crate::paint::{rect, Paint};
    let window = create_window()?;
    let mut gpu = Gpu::new(window.0, 960, 480, 96)?;
    let p = Paint::new(gpu.context())?;
    let a = rect(16., 24., 432., 432.);
    let b = rect(496., 24., 432., 432.);
    gpu.begin();
    p.clear(0, 1.);
    p.fill(a, 120., 0xffffff, 1.);
    p.layer(b, 120., 1.)?;
    p.fill(b, 0., 0xffffff, 1.);
    p.pop();
    let bmp = gpu.finish_and_readback(None, true)?;
    let at = |bmp: &[u8], x: usize, y: usize| bmp[54 + 4 * (y * 960 + x)];
    // 按原版首段 t=0.75，距角水平约 99.39 时轮廓高度约 4.76，圆弧则约 1.78。
    for offset in [16, 496] {
        for x in [99, 432 - 100] {
            for y in [2, 432 - 3] {
                assert!(at(&bmp, offset + x, 24 + y) < 16);
            }
            for y in [6, 432 - 7] {
                assert!(at(&bmp, offset + x, 24 + y) > 235);
            }
        }
    }
    gpu.begin();
    p.clear(0, 1.);
    p.edge(a, 120., 0xffffff, 1.);
    let edge = gpu.finish_and_readback(None, true)?;
    assert!(at(&edge, 115, 26) < 16);
    assert!(at(&edge, 115, 28) > 50);
    Ok(())
}

#[test]
#[ignore = "验证独立画布跳过每帧全屏拷贝后，主题波纹首帧仍按需锁存上一帧"]
fn framed_lazy_wave_captures_previous_canvas_without_per_frame_copy() -> Result<()> {
    let window = create_composition_window()?;
    let layout = FrameLayout::new(640, 420, 96, true, false);
    let mut gpu = Gpu::new_framed(window.0, layout)?;
    let paint = crate::paint::Paint::new(gpu.context())?;
    gpu.set_theme(false);
    gpu.begin();
    paint.clear(0x123456, 1.0);
    gpu.finish(None, None, true)?;
    assert!(gpu.ready && gpu.chrome.is_some());

    let wave = Some((320.0, 210.0, 0.0));
    gpu.prepare_wave(wave);
    assert!(gpu.ready);
    gpu.set_theme(true);
    gpu.begin();
    paint.clear(0xfefefe, 1.0);
    let bmp = gpu.finish_and_readback(wave, true)?;
    let mid = 54 + 4 * (210 * 640 + 320);
    assert_eq!(&bmp[mid..mid + 3], &[0x56, 0x34, 0x12]);
    Ok(())
}
