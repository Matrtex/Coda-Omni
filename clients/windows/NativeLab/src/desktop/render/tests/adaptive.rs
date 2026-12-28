// 使用自制内存背景与隐藏分层窗，核对字形掩码、明暗翻转、混合底和暂停时的真实像素。
use super::*;
use crate::desktop::contrast::Fade;
use std::time::{Duration, Instant};

fn background(c: &Canvas, name: &str, cover: bool) -> Result<Bitmap> {
    let bg = Bitmap::new(c.size.cx, c.size.cy)?;
    unsafe {
        GdiFlush().ok()?;
        for y in 0..c.size.cy {
            for x in 0..c.size.cx {
                let (u, v) = (x * 96 / c.dpi as i32, y * 96 / c.dpi as i32);
                let mut rgb = match name {
                    "black" => 0x000000,
                    "gray" => 0x808080,
                    "slate" => 0x555555,
                    "mixed" => {
                        [0xf9e8c3, 0x152a43, 0x387c90, 0xfdf9f5][((u / 29 + v / 17) % 4) as usize]
                    }
                    "split" if v >= 80 => 0x000000,
                    _ => 0xffffff,
                };
                // 令所有被自身遮挡的像素恰好取相反颜色，验证采样值与没有窗口时相同。
                if cover && c.buffer.pixel(x, y).unwrap() >> 24 > 1 {
                    rgb ^= 0xffffff;
                }
                *(bg.bits as *mut u32).add((y * bg.width + x) as usize) = rgb;
            }
        }
    }
    Ok(bg)
}

fn target(c: &mut Canvas, name: &str, cover: bool, hover: f32) -> Result<[Ink; 2]> {
    let bg = background(c, name, cover)?;
    let rect = RECT {
        right: c.size.cx,
        bottom: c.size.cy,
        ..Default::default()
    };
    c.test_source = Some(bg.dc);
    let sample = c.sample(rect, POINT::default()).unwrap();
    c.test_source = None;
    if matches!(name, "white" | "black" | "split") {
        assert!(sample[0].spread < 0.001 && sample[1].spread < 0.001);
        assert_eq!(sample[0].mean, if name == "black" { 0. } else { 1. });
        assert_eq!(sample[1].mean, if name == "white" { 1. } else { 0. });
    }
    Ok(std::array::from_fn(|i| {
        sample[i].ink(hover, false, c.ink[i])
    }))
}

pub(super) fn solid(c: &mut Canvas, rgb: u32) -> Result<()> {
    let ink = target(c, if rgb == 0 { "black" } else { "white" }, false, 0.)?;
    c.set_ink(ink);
    Ok(())
}

fn contrast(rgb: u32, bg: u32) -> f64 {
    let y = |v: u32| {
        let f = |s: u32| {
            let c = ((v >> s) & 255) as f64 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(16) + 0.7152 * f(8) + 0.0722 * f(0) + 0.05
    };
    let ratio = y(rgb) / y(bg);
    ratio.max(1. / ratio)
}

#[test]
#[ignore = "需要 DirectWrite、内存背景和隐藏分层窗"]
fn adaptive_ink_tracks_local_pixels_and_excludes_own_frame() -> Result<()> {
    let mut win = Overlay::open_classic(None)?;
    win.frame.playing = true;
    for dpi in [96, 120, 144, 192] {
        let mut c = Canvas::new(dpi, 820.)?;
        c.measure("同步样例 ABC", "对唱 v20")?;
        assert!(c.sample(RECT::default(), POINT::default()).is_none());
        for name in ["black", "white", "gray", "slate", "mixed", "split", "hover"] {
            let hover = name == "hover";
            win.lock(!hover);
            win.frame.hover = if hover { 1. } else { 0. };
            let cover = c.presented;
            let ink = target(&mut c, name, cover, win.frame.hover)?;
            if name == "split" {
                assert!(ink[0].sung < 0xff202020 && ink[1].sub > 0xffd0d0d0);
            }
            if matches!(name, "black" | "slate" | "gray" | "mixed" | "hover") {
                assert!(
                    ink[0].is_on_dark_bg(),
                    "{name} 背景下绝不得误切黑字白边，实际 sung={:#x}",
                    ink[0].sung
                );
            }
            c.set_ink(ink);
            for (kind, p) in [("sweep", 0.57), ("done", 1.)] {
                win.frame.progress = p;
                c.present(win.hwnd, POINT::default(), &win.frame)?;
                let frame = pixels(&c, &format!("{name}-{kind}"));
                if dpi == 96 && kind == "done" && !matches!(name, "mixed" | "split" | "gray") {
                    let bg = match name {
                        "white" => 0xffffff,
                        "slate" => 0x555555,
                        "hover" => 0x56585e,
                        _ => 0,
                    };
                    let palette = ink[0];
                    let ratios = [
                        palette.sung,
                        palette.sub,
                        palette.pending,
                        palette.glow,
                        palette.tip,
                    ]
                    .map(|rgb| contrast(rgb, bg));
                    eprintln!("{name} sung/sub/pending/glow/tip = {ratios:.2?}");
                    assert!(ratios.iter().all(|r| *r >= 3.));
                    assert!(ratios[0] >= 4.5 && ratios[1] >= 4.5);
                    // 从实际预乘字面核对主色（100% 不透明，误差 <=1）与译色（带 94%~95% 预设透明度并叠加字底柔影/悬停底板）。
                    assert!(frame.chunks_exact(4).any(|px| px
                        .iter()
                        .zip(palette.sung.to_le_bytes())
                        .all(|(a, b)| a.abs_diff(b) <= 1)));
                    let sub_rgb = palette.sub.to_le_bytes();
                    let tol = if name == "hover" { 24 } else { 18 };
                    assert!(frame.chunks_exact(4).any(|px| {
                        px[3] >= palette.sub_alpha.saturating_sub(2)
                            && px[0].abs_diff(sub_rgb[0]) <= tol
                            && px[1].abs_diff(sub_rgb[1]) <= tol
                            && px[2].abs_diff(sub_rgb[2]) <= tol
                    }));
                }
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "需要 DirectWrite、内存背景和隐藏分层窗"]
fn paused_rapid_reversal_reaches_latest_ink_and_stops() -> Result<()> {
    let mut win = Overlay::open_classic(None)?;
    win.lock(true);
    win.frame.playing = false;
    win.frame.progress = 0.57;
    let mut c = Canvas::new(96, 820.)?;
    c.measure("同步样例 ABC", "对唱 v20")?;
    let black = target(&mut c, "black", false, 0.)?;
    let white = target(&mut c, "white", false, 0.)?;
    let mut fade = Fade::default();
    let now = Instant::now();
    let mut last = 0;
    for ms in (0..=640).step_by(16) {
        let goal = if ms < 96 || ms >= 192 { white } else { black };
        let moving = fade.step(now + Duration::from_millis(ms), goal, true);
        if c.set_ink(fade.shown) || ms == 0 {
            c.present(win.hwnd, POINT::default(), &win.frame)?;
            pixels(&c, &format!("fade-{ms}"));
            last = ms;
        }
        if ms >= 336 {
            assert!(!moving);
        }
        assert_eq!(win.frame.progress, 0.57);
    }
    assert_eq!(last, 336);
    assert_eq!(c.ink, white);
    Ok(())
}

#[test]
#[ignore = "需要内存背景和隐藏分层窗"]
fn paused_overlay_resamples_when_moved_then_skips_idle_presents() -> Result<()> {
    let mut win = Overlay::open_classic(None)?;
    let mut m = bilingual();
    m.media.seek(4.5);
    let (work, dpi) = layout::monitor_work_and_dpi(win.anchor);
    win.canvas = Some(Canvas::new(dpi, layout::width_limit(work, dpi))?);
    win.update(&m, false, 0, 0, false, false, false)?;
    let p = win.frame.progress;
    let mut bounds = RECT::default();
    unsafe { GetWindowRect(win.hwnd, &mut bounds)? };
    let c = win.canvas.as_mut().unwrap();
    let bg = background(c, "white", true)?;
    unsafe { SetWindowOrgEx(bg.dc, bounds.left, bounds.top, None).ok()? };
    c.test_source = Some(bg.dc);
    win.update(&m, false, 0, 0, true, false, false)?;
    for _ in 0..24 {
        std::thread::sleep(Duration::from_millis(16));
        win.update(&m, false, 0, 0, false, false, false)?;
        assert_eq!(win.frame.progress, p);
    }
    let c = win.canvas.as_mut().unwrap();
    assert!(c.ink[0].sung < 0xff202020);
    pixels(c, "pause-white");
    let last = win.clock;
    assert_eq!(win.timer_ms, crate::desktop::contrast::IDLE_MS);
    std::thread::sleep(Duration::from_millis(1020));
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.clock, last);
    // 模拟读回不可用，保留最近一次有效配色。
    win.canvas.as_mut().unwrap().test_source = None;
    std::thread::sleep(Duration::from_millis(1020));
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.clock, last);
    Ok(())
}
