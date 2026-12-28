// 只在两行字宽范围内各读两条单像素扫描线，跳过上帧自身占用的像素，仅返回亮度统计。
use super::*;
use crate::desktop::contrast::Surface;

impl Bitmap {
    // 调用方已在本线程完成 GdiFlush，顶向下的 32 位 DIB 每行恰为 width 个像素。
    pub(in crate::desktop) unsafe fn pixel(&self, x: i32, y: i32) -> Option<u32> {
        if self.bits.is_null() || !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return None;
        }
        Some(*self.bits.add(y as usize * self.width as usize + x as usize))
    }
}

impl Canvas {
    pub(in crate::desktop) fn sample(&self, bounds: RECT, pos: POINT) -> Option<[Surface; 2]> {
        #[cfg(test)]
        return self.scan(self.test_source?, bounds, pos);

        #[cfg(not(test))]
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return None;
            }
            let sample = self.scan(screen, bounds, pos);
            ReleaseDC(None, screen);
            sample
        }
    }

    fn scan(&self, source: HDC, bounds: RECT, pos: POINT) -> Option<[Surface; 2]> {
        let scale = self.dpi as f32 / 96.;
        let lines = [
            (&self.primary, self.primary_y()),
            (&self.translation, self.translation_y()),
        ];
        let width = (self.primary.width.max(self.translation.width) * scale).ceil() as i32;
        let strips = Bitmap::new(
            width,
            if self.translation.text.is_empty() {
                2
            } else {
                4
            },
        )
        .ok()?;
        let coords = |label: &Label, center: f32, side: i32| {
            let x = pos.x + ((self.width - label.width) * scale * 0.5).round() as i32;
            let y =
                pos.y + ((center + (side as f32 - 0.5) * label.size * 0.62) * scale).round() as i32;
            (x, y, (label.width * scale).ceil() as i32)
        };
        unsafe {
            for (i, (label, center)) in lines.iter().enumerate() {
                if label.text.is_empty() {
                    continue;
                }
                for side in 0..2 {
                    let (x, y, w) = coords(label, *center, side);
                    BitBlt(
                        strips.dc,
                        0,
                        2 * i as i32 + side,
                        w,
                        1,
                        Some(source),
                        x,
                        y,
                        SRCCOPY,
                    )
                    .ok()?;
                }
            }
            GdiFlush().ok().ok()?;
        }
        let mut result = [Surface::default(); 2];
        for (i, (label, center)) in lines.iter().enumerate() {
            let (mut n, mut sum, mut sq) = (0., 0., 0.);
            if !label.text.is_empty() {
                for side in 0..2 {
                    let (x, y, w) = coords(label, *center, side);
                    for u in 0..w {
                        // 兼容包含分层窗的合成路径。按旧窗矩形对齐掩码，透明命中层只有 1/255。
                        if self.presented
                            && x + u >= bounds.left
                            && x + u < bounds.right
                            && y >= bounds.top
                            && y < bounds.bottom
                        {
                            let own =
                                unsafe { self.buffer.pixel(x + u - bounds.left, y - bounds.top) }?;
                            if own >> 24 > 1 {
                                continue;
                            }
                        }
                        let rgb = unsafe { strips.pixel(u, 2 * i as i32 + side) }?;
                        let value = crate::paint::perceived_luma(
                            (rgb >> 16) as u8,
                            (rgb >> 8) as u8,
                            rgb as u8,
                        ) / 255.;
                        n += 1.;
                        sum += value;
                        sq += value * value;
                    }
                }
            }
            if n < 4. {
                if i == 0 {
                    return None;
                }
                result[i] = result[0];
            } else {
                let mean = sum / n;
                result[i] = Surface {
                    mean: mean as f32,
                    spread: (sq / n - mean * mean).max(0.).sqrt() as f32,
                };
            }
        }
        Some(result)
    }
}
