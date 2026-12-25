// 依据原版感知亮度阈值同步切换舞台墨色、三段斜向柔光与银盐微粒。
use crate::paint::{rgba, Paint, Rect};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::D2D1_GRADIENT_STOP, *},
};
use windows_numerics::Vector2;

#[derive(Clone, Copy)]
pub(super) struct Theme {
    pub light: bool,
    pub ink: u32,
    pub sub: u32,
    pub muted: u32,
    pub primary: f32,
    pub secondary: f32,
    pub small: f32,
    pub badge: f32,
    pub surface: f32,
    pub surface_strong: f32,
    pub divider: f32,
    pub border: f32,
    pub active_sort: f32,
}

impl Theme {
    pub(super) fn new(lum: f32) -> Self {
        if lum < 0.62 {
            return Self {
                light: false,
                ink: 0xffffff,
                sub: 0xffffff,
                muted: 0xffffff,
                primary: 246. / 255.,
                secondary: 184. / 255.,
                small: 124. / 255.,
                badge: 42. / 255.,
                surface: 28. / 255.,
                surface_strong: 42. / 255.,
                divider: 22. / 255.,
                border: 34. / 255.,
                active_sort: 44. / 255.,
            };
        }
        let lum = if lum >= 0.84 { 0.88 } else { lum };
        let t = (lum - 0.62) / 0.38;
        let alpha = |a: f32, b: f32| (a + (b - a) * t).round_ties_even() / 255.;
        Self {
            light: true,
            ink: 0x3a3a3c,
            sub: 0x58585e,
            muted: 0x76767d,
            primary: alpha(204., 226.),
            secondary: alpha(158., 182.),
            small: alpha(116., 138.),
            badge: 18. / 255.,
            surface: 18. / 255.,
            surface_strong: 30. / 255.,
            divider: 24. / 255.,
            border: 0.,
            active_sort: 28. / 255.,
        }
    }
    pub(super) fn scrim(&self, p: &Paint, r: Rect) -> Result<()> {
        let colors = if self.light {
            [0xa4f4f6fb, 0xbaebeef7, 0xcee4e8f4]
        } else {
            [0x3c11131c, 0x560f111a, 0x7a0b0d14]
        };
        gradient(p, r, colors, 0.51, 0.)?;
        p.poster_grain(r, self.light, if self.light { 0.036 } else { 0.046 });
        Ok(())
    }
}

pub(super) fn sleeve(p: &Paint, r: Rect, title: &str) -> Result<()> {
    // 使用 ArtworkBrushHelper 同一组封套，按 UTF-16 编码单元取色。透明封面也有稳定底色。
    const SLEEVES: [[u32; 3]; 6] = [
        [0x1e2b44, 0x2f4566, 0x131927],
        [0x212e35, 0x364e58, 0x161d22],
        [0x32222d, 0x523441, 0x1b1419],
        [0x1d2b25, 0x2e463c, 0x121a16],
        [0x272538, 0x413e5c, 0x161621],
        [0x302d29, 0x524a41, 0x1d1b19],
    ];
    let index = if title.is_empty() {
        0
    } else {
        title
            .encode_utf16()
            .fold(17i32, |n, c| n.wrapping_mul(31).wrapping_add(c as i32))
            .unsigned_abs() as usize
            % 6
    };
    gradient(p, r, SLEEVES[index].map(|c| c | 0xff000000), 0.48, 16.)
}

fn gradient(p: &Paint, r: Rect, colors: [u32; 3], middle: f32, radius: f32) -> Result<()> {
    let stops = std::array::from_fn::<_, 3, _>(|i| D2D1_GRADIENT_STOP {
        position: [0., middle, 1.][i],
        color: rgba(colors[i], (colors[i] >> 24) as f32 / 255.),
    });
    // 相对画刷起终点先映射到实际长宽，再按设备空间对角线投影。
    unsafe {
        let dc: &ID2D1RenderTarget = &p.dc;
        let gradient =
            dc.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                endPoint: Vector2 {
                    X: r.right,
                    Y: r.bottom,
                },
            },
            None,
            &gradient,
        )?;
        if radius > 0. {
            dc.FillGeometry(&p.squircle(r, radius)?, &brush, None);
        } else {
            dc.FillRectangle(&r, &brush);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive_palette_uses_cover_threshold_and_bright_ceiling() {
        assert!(!Theme::new(0.61999).light);
        let mid = Theme::new(0.62);
        assert!(mid.light);
        assert_eq!(mid.primary, 204. / 255.);
        assert_eq!(Theme::new(0.84).secondary, Theme::new(1.).secondary);
        assert_eq!(Theme::new(0.16).primary, 246. / 255.);
    }
}
