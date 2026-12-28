// 左侧鱼眼中心当前行背景亮度取样：仅读上下两条 1 像素扫描线，跳过自身像素，零 GPU 负担。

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
        self.ink = ink;
        true
    }
}

impl FisheyeCanvas {
    fn scan_center(&self, source: HDC, bounds: RECT, pos: POINT) -> Option<[Surface; 2]> {
        let scale = self.dpi as f32 / 96.0;
        let m = self.metrics;
        let sample_w = ((m.width - m.left_margin * 2.0).max(80.0) * scale).ceil() as i32;
        let strips = Bitmap::new(sample_w, 2).ok()?;
        let x0 = pos.x + (m.left_margin * scale).round() as i32;
        let offset = (m.base_font * 0.44).clamp(10.0, 22.0);
        let ys = [
            pos.y + ((m.center_y - offset) * scale).round() as i32,
            pos.y + ((m.center_y + offset) * scale).round() as i32,
        ];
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
                    if own >> 24 > 1 {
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
        if n < 4.0 {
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
