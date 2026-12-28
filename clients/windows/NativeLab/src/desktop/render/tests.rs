// 从实际提交给分层窗的位图验证逐字进度、译文静态层和高 DPI 下的裁切边界。
use super::*;
use crate::desktop::{layout, tests::bilingual, Overlay};
mod adaptive;

#[test]
#[ignore = "需要 DirectWrite 和隐藏分层窗"]
fn bilingual_outline_stays_next_to_the_glyphs() -> Result<()> {
    let mut win = Overlay::open_classic(None)?;
    win.frame.playing = true;
    win.frame.progress = 1.;
    for dpi in [96, 120, 144, 192] {
        let mut c = Canvas::new(dpi, 820.)?;
        assert!(c.measure("同步样例 ABC", "对唱 v20")?);
        win.lock(false);
        win.frame.hover = 1.;
        c.present(win.hwnd, POINT::default(), &win.frame)?;
        pixels(&c, "edge-hover");
        win.lock(true);
        win.frame.hover = 0.;
        assert!(!c.measure("同步样例 ABC", "对唱 v20")?);
        c.present(win.hwnd, POINT::default(), &win.frame)?;
        let locked = pixels(&c, "edge-locked");

        // 以同一字形在同一位置单独绘制的覆盖范围为准，排除字体与缩放对字边的影响。
        unsafe {
            c.target.BeginDraw();
            c.target.Clear(Some(&rgba(0, 0.)));
            let ink = c.solid(0xffffffff, 1.)?;
            for (label, y) in [(&c.primary, PRIMARY_Y), (&c.translation, TRANSLATION_Y)] {
                c.target.DrawTextLayout(
                    point((c.width - label.width) * 0.5, y - label.height * 0.5),
                    &label.glyphs,
                    &ink,
                    D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
                );
            }
            c.target.EndDraw(None, None)?;
        }
        let mask = pixels(&c, "edge-mask");
        let width = c.size.cx as usize;
        // 柔和投影向下偏移最多 2.2 DIP，外扩校验半径取 3 DIP 覆盖整层柔影且杜绝远距离溢色。
        let radius = ((3 * dpi).div_ceil(96)) as usize;
        for (row, a, b) in [("原文", 38, 80), ("译文", 80, 124)] {
            let mut outside = 0;
            let mut shadow = 0;
            for y in a * dpi as usize / 96..b * dpi as usize / 96 {
                for x in radius..width - radius {
                    let i = (y * width + x) * 4 + 3;
                    if mask[i] != 0 || locked[i] <= 1 {
                        continue;
                    }
                    let nearby = (y.saturating_sub(radius)..=(y + radius).min(c.size.cy as usize - 1)).any(|v| {
                        (x - radius..=x + radius).any(|u| mask[(v * width + u) * 4 + 3] > 0)
                    });
                    if nearby {
                        shadow += 1;
                    } else {
                        outside += 1;
                    }
                }
            }
            eprintln!("dpi={dpi} row={row} shadow={shadow} outside={outside}");
            assert!(shadow > 0, "{dpi} DPI {row} 缺少柔和投影");
            assert_eq!(outside, 0, "{dpi} DPI {row} 的柔影超出 3 DIP 范围");
        }
    }
    Ok(())
}

#[test]
#[ignore = "需要 DirectWrite 和隐藏分层窗"]
fn sweep_across_words_keeps_last_word_visible_and_translation_static() -> Result<()> {
    let mut win = Overlay::open_classic(None)?;
    let mut m = crate::model::Model::new();
    let packet = serde_json::json!({
        "main": concat!(
            "[1000,5000](1000,500,0)茶(1500,500,0)壶(2000,500,0)数(2500,500,0)雨",
            "(3000,500,0)小(3500,500,0)碗(4000,500,0)听(4500,1500,0)风"
        ),
        "translation": "[00:01]A teapot counts the rain, a bowl listens to the wind"
    });
    crate::desktop::tests::select_fixture(&mut m, "茶具", &packet.to_string());
    let mut c = Canvas::new(96, 820.)?;
    let mut reference = Vec::new();
    for mode in ["hover", "locked", "bilingual", "white", "switch"] {
        win.lock(matches!(mode, "locked" | "white" | "switch"));
        win.frame.hover = if mode == "hover" { 1. } else { 0. };
        win.frame.playing = true;
        m.shell.prefs.show_lyrics = matches!(mode, "bilingual" | "white" | "switch");
        let mut last: Option<(f32, Vec<u8>)> = None;
        let mut initial = Vec::new();
        let mut right = 0;
        for ms in [
            1000, 1250, 1750, 2250, 2750, 3250, 3750, 4250, 4750, 5250, 5550, 5850, 6000,
        ] {
            m.media.seek(ms as f64 / 1000.);
            let line = layout::current_line(&m);
            assert_eq!(
                c.measure(line.text, line.translation)?,
                last.is_none() && matches!(mode, "hover" | "bilingual")
            );
            if (mode == "white" && ms == 1000) || (mode == "switch" && matches!(ms, 1000 | 4750)) {
                adaptive::solid(&mut c, if mode == "switch" && ms < 4500 { 0 } else { 0xffffff })?;
            }
            let p = c.pixel_progress_for_span(line.span.unwrap());
            if mode == "bilingual" {
                reference.push((ms, p));
            } else if matches!(mode, "white" | "switch") {
                assert!(reference.contains(&(ms, p)), "换色改变了扫光位置");
            }
            win.frame.progress = p;
            c.present(win.hwnd, POINT::default(), &win.frame)?;
            let frame = pixels(&c, &format!("{mode}-{ms}"));
            let split = 83 * c.size.cx as usize * 4;
            if ms == 1000 {
                initial = frame[..split].to_vec();
            } else {
                // 比较同一窗口的未唱帧，换色时单独检查进度，避免把整行换色算作扫光。
                if mode == "switch" {
                    assert!(p > last.as_ref().unwrap().0);
                    last = Some((p, frame));
                    continue;
                }
                let edge = frame[..split]
                    .chunks_exact(4)
                    .zip(initial.chunks_exact(4))
                    .enumerate()
                    .filter(|(_, (now, base))| {
                        now[0]
                            .abs_diff(base[0])
                            .max(now[1].abs_diff(base[1]))
                            .max(now[2].abs_diff(base[2]))
                            > 24
                    })
                    .map(|(i, _)| i % c.size.cx as usize)
                    .max()
                    .unwrap();
                let expected = (c.width - c.primary.width) * 0.5 + c.primary.width * p;
                assert!(edge as f32 <= expected + 2., "{mode} {ms} 提前点亮 (edge={edge}, expected={expected:.2}, p={p:.4})");
                assert!(edge >= right, "{mode} {ms} 扫光倒退");
                right = edge;
            }
            if let Some((prior, ref bytes)) = last {
                assert!(p > prior);
                assert!(frame[..split] != bytes[..split], "{mode} {ms} 原文未推进");
                assert!(frame[split..] == bytes[split..], "{mode} {ms} 译文发生变化");
            }
            last = Some((p, frame));
        }
    }
    Ok(())
}

fn pixels(canvas: &Canvas, name: &str) -> Vec<u8> {
    let mut bitmap = BITMAP::default();
    let (w, h) = (canvas.size.cx, canvas.size.cy);
    let mut bytes = Vec::new();
    unsafe {
        GdiFlush().ok().unwrap();
        let len = size_of::<BITMAP>() as i32;
        assert_eq!(
            GetObjectW(
                canvas.buffer.bitmap.into(),
                len,
                Some(std::ptr::addr_of_mut!(bitmap).cast())
            ),
            len
        );
        assert!(!bitmap.bmBits.is_null() && bitmap.bmWidthBytes >= w * 4 && bitmap.bmHeight >= h);
        // 顶向下的预乘 BGRA 位图由画布持有，只复制实际窗口区域，剔除每行右侧的空余缓冲区。
        for y in 0..h {
            let row = bitmap
                .bmBits
                .cast::<u8>()
                .add((y * bitmap.bmWidthBytes) as usize);
            bytes.extend_from_slice(std::slice::from_raw_parts(row, w as usize * 4));
        }
    }
    if let Some(dir) = std::env::var_os("CODA_QA_FRAMES") {
        let file = format!("desktop-{name}-{}-{w}x{h}.bgra", canvas.dpi);
        std::fs::write(std::path::PathBuf::from(dir).join(file), &bytes).unwrap();
    }
    bytes
}

#[test]
#[ignore = "需要 DirectWrite 和隐藏分层窗"]
fn bilingual_pixels_follow_only_the_primary_and_fit_the_monitor() -> Result<()> {
    let mut win = Overlay::open_classic(None)?;
    let mut m = bilingual();
    for dpi in [96, 120, 144, 192] {
        let scale = dpi as f32 / 96.;
        let mut c = Canvas::new(dpi, 820.)?;
        let mut previous: Option<(f32, Vec<u8>)> = None;
        for (time, name) in [(3.25, "start"), (4.75, "middle")] {
            m.media.seek(time);
            let line = layout::current_line(&m);
            assert_eq!(c.measure(line.text, line.translation)?, previous.is_none());
            assert_eq!((c.primary.size, c.translation.size), (30., 22.5));
            assert_eq!(c.size.cy, (124. * scale).ceil() as i32);
            win.frame.progress = c.pixel_progress_for_span(line.span.unwrap());
            c.present(win.hwnd, POINT::default(), &win.frame)?;
            let frame = pixels(&c, name);
            let split = (83. * scale) as usize * c.size.cx as usize * 4;
            let (primary, translation) = frame.split_at(split);
            assert!(translation.chunks_exact(4).any(|p| p[3] > 240));
            if let Some((progress, first)) = previous.take() {
                assert!(win.frame.progress > progress);
                assert!(primary != &first[..split], "原文高亮没有推进");
                assert!(translation == &first[split..], "译文不应跟随原文逐字扫光");
            }
            previous = Some((win.frame.progress, frame));
        }
        let work = RECT {
            left: -2000,
            top: -200,
            right: 0,
            bottom: 900,
        };
        let anchor = POINT { x: -1000, y: 900 };
        let mut placement = layout::Placement::default();
        let top = layout::clamp(anchor, placement.size(&m, c.size, dpi), work, dpi).y;
        m.media.seek(6.);
        let gap = layout::current_line(&m);
        assert!(c.measure(gap.text, gap.translation)?);
        assert_eq!(c.size.cy, (98. * scale).ceil() as i32);
        assert_eq!(
            layout::clamp(anchor, placement.size(&m, c.size, dpi), work, dpi).y,
            top
        );
        win.frame.progress = 1.;
        c.present(win.hwnd, POINT::default(), &win.frame)?;
        pixels(&c, "single");
        m.shell.prefs.show_lyrics = false;
        assert_eq!(placement.size(&m, c.size, dpi), c.size);
        m.shell.prefs.show_lyrics = true;
        m.media.seek(13.5);
        let reverse = layout::current_line(&m);
        assert!(c.measure(reverse.text, reverse.translation)?);
        assert!(c.translation.width > c.primary.width);
        win.frame.progress = c.pixel_progress_for_span(reverse.span.unwrap());
        c.present(win.hwnd, POINT::default(), &win.frame)?;
        pixels(&c, "reverse");

        let narrow = RECT { left: -480, ..work };
        let mut c = Canvas::new(dpi, layout::width_limit(narrow, dpi))?;
        assert!(c.measure(
            &"雨落在小小的茶壶盖上".repeat(8),
            &"Rain on a lid\n".repeat(8)
        )?);
        assert_eq!((c.primary.size, c.translation.size), (24., 18.));
        for label in [&c.primary, &c.translation] {
            let mut metrics = DWRITE_TEXT_METRICS::default();
            unsafe { label.glyphs.GetMetrics(&mut metrics)? };
            assert_eq!(metrics.lineCount, 1);
            assert!(metrics.width <= c.width - 39.);
        }
        let pos = layout::clamp(POINT { x: 0, y: 900 }, c.size, narrow, dpi);
        assert!(pos.x >= narrow.left && pos.x + c.size.cx <= narrow.right);
        assert!(pos.y + c.size.cy <= narrow.bottom);
        win.frame.progress = 1.;
        c.present(win.hwnd, pos, &win.frame)?;
        pixels(&c, "long");
    }
    Ok(())
}
