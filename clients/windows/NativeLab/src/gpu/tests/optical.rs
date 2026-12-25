// 用同一组暗底、亮底与高反差色带复测播放条静息、悬停发光和无取景画刷。
use super::*;
use crate::paint::{rect, Paint};

const PALETTE: [u32; 19] = [
    0x0b0b0d, 0x111114, 0x0b0b0d, 0x967941, 0xe9a73f, 0x0b0b0d, 0x001222, 0x5f908a, 0xfafafb,
    0xfda061, 0x070910, 0xaebbb3, 0x0b0b0d, 0x001219, 0x5499a1, 0x000000, 0x0b0b0d, 0x14151a,
    0x0b0b0d,
];

#[test]
#[ignore = "需要可用的 DirectComposition 窗口与 D3D11 渲染环境"]
fn dark_glass_reference() -> Result<()> {
    let window = create_composition_window()?;
    for odd in [false, true] {
        let (left, bar_width, y1, y2, tag) = if odd {
            (58.5, 643., 39., 155., "odd-")
        } else {
            (58., 644., 40., 154., "")
        };
        for dpi in [96, 120, 144, 192] {
            let (w, h) = (760 * dpi / 96, 360 * dpi / 96);
            let mut gpu = Gpu::new_framed(window.0, FrameLayout::new(w, h, dpi, true, true))?;
            let p = Paint::new(gpu.context())?;
            gpu.set_theme(false);
            gpu.begin();
            for (i, tint) in PALETTE.into_iter().enumerate() {
                p.fill(rect(i as f32 * 40., 0., 40., 360.), 0., tint, 1.);
            }
            for (x, top, width, press, kind) in [
                (left, y1, bar_width, 0., Variant::Pill),
                (left, y2, bar_width, 0.45, Variant::Pill),
                (58., 268., 644., 0., Variant::Standalone),
            ] {
                gpu.surface(rect(x, top, width, 52.), 26., false, 1., kind, press)?;
            }
            let bmp = gpu.finish_and_readback(None, false)?;
            if let Some(dir) = std::env::var_os("CODA_GLASS_CAPTURE") {
                std::fs::write(
                    Path::new(&dir).join(format!("{tag}bar-dark-{dpi}.bmp")),
                    &bmp,
                )?;
            }
            let rgb = |x: u32, y: u32| {
                let offset = 54 + 4 * ((y * dpi / 96) * w + x * dpi / 96) as usize;
                [bmp[offset + 2], bmp[offset + 1], bmp[offset]]
            };
            // 取自原版控件在同一色带上的实际输出，覆盖折射、轮廓、悬停与阴影。
            if dpi == 96 {
                let anchors = if odd {
                    [
                        (99, 65, [16, 17, 19]),
                        (141, 65, [124, 95, 41]),
                        (166, 65, [177, 118, 25]),
                        (200, 48, [40, 33, 24]),
                        (204, 65, [19, 18, 20]),
                        (321, 65, [137, 145, 146]),
                        (400, 65, [110, 66, 40]),
                        (400, 181, [126, 82, 56]),
                        (332, 65, [148, 148, 151]),
                        (338, 39, [148, 148, 151]),
                        (77, 43, [19, 19, 21]),
                        (342, 97, [224, 224, 224]),
                    ]
                } else {
                    [
                        (99, 66, [17, 18, 20]),
                        (140, 66, [124, 95, 41]),
                        (166, 66, [177, 118, 25]),
                        (200, 46, [48, 38, 24]),
                        (200, 66, [47, 37, 23]),
                        (320, 66, [127, 142, 142]),
                        (400, 66, [106, 63, 39]),
                        (400, 180, [122, 79, 55]),
                        (332, 66, [148, 148, 151]),
                        (338, 40, [148, 148, 151]),
                        (77, 44, [19, 19, 21]),
                        (342, 97, [221, 221, 221]),
                    ]
                };
                for (x, y, expected) in anchors {
                    let actual = rgb(x, y);
                    assert!(
                        actual
                            .into_iter()
                            .zip(expected)
                            .all(|(a, b)| a.abs_diff(b) <= if odd { 7 } else { 2 }),
                        "{x},{y}: {actual:?} != {expected:?}"
                    );
                }
            }
            assert!(rgb(378, 180)[0] > rgb(378, 66)[0]);
            assert!(rgb(338, 66)[0] > rgb(218, 66)[0] + 80);
            assert!(rgb(338, 294)[0] < rgb(338, 66)[0]);
        }
    }
    Ok(())
}
