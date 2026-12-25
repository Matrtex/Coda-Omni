// 隐藏窗口实测 D2D 与 D3D 交接、玻璃取景、波纹首尾及中断连续性。
use super::*;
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
    gpu.begin();
    unsafe { gpu.context().Clear(Some(&color)) };
    gpu.glass(
        D2D_RECT_F {
            left: 80.0,
            top: 120.0,
            right: 400.0,
            bottom: 200.0,
        },
        40.0,
        light,
        opacity,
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
    let window = unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        Window(CreateWindowExW(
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
        )?)
    };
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
