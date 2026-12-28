// 左侧鱼眼背景亮度取样：在左侧文字核心区的上下行隙采集 4 道 1px 扫描线，跳过自身像素，复用桌面歌词统一明暗配色体系。

use super::render::FisheyeCanvas;
use crate::desktop::{
    contrast::{ContrastSurface, Ink, Surface},
    render::Bitmap,
};
use windows::Win32::{
    Foundation::{POINT, RECT},
    Graphics::Gdi::{BitBlt, GdiFlush, GetDC, ReleaseDC, HDC, SRCCOPY},
};

impl ContrastSurface for FisheyeCanvas {
    fn sample_surface(&self, bounds: RECT, pos: POINT) -> Option<[Surface; 2]> {
        if cfg!(test) {
            return None;
        }
        unsafe {
            let screen = GetDC(None);
            if screen.is_invalid() {
                return None;
            }
            let result = self.scan_center(screen, bounds, pos);
            ReleaseDC(None, screen);
            result
        }
    }

    fn apply_ink(&mut self, ink: [Ink; 2]) -> bool {
        if self.ink == ink {
            return false;
        }
        if self.ink[0].inactive != ink[0].inactive
            || self.ink[0].shadow_boost != ink[0].shadow_boost
            || self.ink[0].is_on_dark_bg() != ink[0].is_on_dark_bg()
            || self.ink[1] != ink[1]
        {
            self.invalidate_soft_cache();
        }
        self.ink = ink;
        true
    }
}

impl FisheyeCanvas {
    fn scan_center(&self, source: HDC, bounds: RECT, pos: POINT) -> Option<[Surface; 2]> {
        let scale = self.dpi as f32 / 96.0;
        let m = self.metrics;
        // 仅在左侧歌词文字核心宽度（约 72%）内取样，避免右侧相邻卡片/专辑封面的高光污染亮度统计。
        let sample_w = ((m.max_text_width * 0.72).max(80.0) * scale).ceil() as i32;
        let x0 = pos.x + (m.left_margin * scale).round() as i32;
        // 取样在当前行上下空白行隙（避开主字形本身），并覆盖上下各两道 1px 扫描线以稳定统计。
        let near = (m.base_font * 0.78).clamp(18.0, 44.0);
        let far = (near * 2.1).min((m.height - m.center_y - 16.0).max(near + 8.0));
        let ys = [
            pos.y + ((m.center_y - far) * scale).round() as i32,
            pos.y + ((m.center_y - near) * scale).round() as i32,
            pos.y + ((m.center_y + near) * scale).round() as i32,
            pos.y + ((m.center_y + far) * scale).round() as i32,
        ];
        let strips = Bitmap::new(sample_w, ys.len() as i32).ok()?;
        unsafe {
            for (side, &y) in ys.iter().enumerate() {
                BitBlt(
                    strips.dc,
                    0,
                    side as i32,
                    sample_w,
                    1,
                    Some(source),
                    x0,
                    y,
                    SRCCOPY,
                )
                .ok()?;
            }
            GdiFlush().ok().ok()?;
        }
        let (mut n, mut sum, mut sq) = (0.0, 0.0, 0.0);
        for (side, &y) in ys.iter().enumerate() {
            for u in 0..sample_w {
                if self.presented
                    && x0 + u >= bounds.left
                    && x0 + u < bounds.right
                    && y >= bounds.top
                    && y < bounds.bottom
                {
                    let own = unsafe { self.buffer.pixel(x0 + u - bounds.left, y - bounds.top) }?;
                    if own >> 24 > 0 {
                        continue;
                    }
                }
                let rgb = unsafe { strips.pixel(u, side as i32) }?;
                let value = crate::paint::perceived_luma(
                    (rgb >> 16) as u8,
                    (rgb >> 8) as u8,
                    rgb as u8,
                ) / 255.0;
                n += 1.0;
                sum += value;
                sq += value * value;
            }
        }
        if n < 8.0 {
            return None;
        }
        let mean = sum / n;
        let surface = Surface {
            mean: mean as f32,
            spread: (sq / n - mean * mean).max(0.0).sqrt() as f32,
        };
        Some([surface; 2])
    }
}
