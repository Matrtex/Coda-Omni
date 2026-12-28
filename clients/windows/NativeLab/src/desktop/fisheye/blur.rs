// 左侧鱼眼非当前行外缘失焦柔化缓存：按 0.42x 低分位图离线栅格化一次并用硬件线性插值混合，零每帧模糊着色器。

use super::render::LeftLabel;
use crate::{
    desktop::{
        contrast::Ink,
        render::{color, configure_smooth_text, point},
    },
    paint::rgba,
};
use std::collections::HashMap;
use windows::{
    core::Result,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
};

const SOFT_CACHE_LIMIT: usize = 40;
const SOFT_BITMAP_PAD: f32 = 4.0;
const SOFT_BITMAP_SCALE: f32 = 0.42;

/// 按外缘失焦半径（0.0..=2.0 DIP）计算（清晰矢量权重, 柔化位图权重, 远缘额外柔晕权重）。
pub(super) fn blur_blend_weights(blur_dip: f32) -> (f32, f32, f32) {
    if !blur_dip.is_finite() || blur_dip <= 0.02 {
        return (1.0, 0.0, 0.0);
    }
    let t = (blur_dip / 2.0).clamp(0.0, 1.0);
    let sharp = (1.0 - t * 1.15).clamp(0.0, 1.0);
    let soft = (0.18 + 0.80 * t).clamp(0.0, 0.96);
    let extra = ((t - 0.55) / 0.45).clamp(0.0, 1.0) * 0.30;
    (sharp, soft, extra)
}

#[derive(Default)]
pub(super) struct SoftGlyphCache {
    revision: u64,
    ink_color: u32,
    entries: HashMap<(usize, String), ID2D1Bitmap>,
}

impl SoftGlyphCache {
    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(super) fn sync_key(&mut self, revision: u64, ink_color: u32) {
        if self.revision != revision || self.ink_color != ink_color {
            self.entries.clear();
            self.revision = revision;
            self.ink_color = ink_color;
        } else if self.entries.len() > SOFT_CACHE_LIMIT {
            self.entries.clear();
        }
    }

    pub(super) fn get(&self, index: usize, text: &str) -> Option<&ID2D1Bitmap> {
        self.entries.get(&(index, text.to_owned()))
    }

    pub(super) fn ensure(
        &mut self,
        target: &ID2D1DCRenderTarget,
        factory: &IDWriteFactory,
        index: usize,
        text: &str,
        label: &LeftLabel,
        ink: Ink,
    ) -> Result<()> {
        let key = (index, text.to_owned());
        if self.entries.contains_key(&key) {
            return Ok(());
        }
        let bmp = rasterize_soft_glyph(target, factory, label, ink.inactive)?;
        self.entries.insert(key, bmp);
        Ok(())
    }
}

fn rasterize_soft_glyph(
    target: &ID2D1DCRenderTarget,
    factory: &IDWriteFactory,
    label: &LeftLabel,
    argb: u32,
) -> Result<ID2D1Bitmap> {
    let dip_w = (label.width + SOFT_BITMAP_PAD * 2.0).max(4.0);
    let dip_h = (label.height + SOFT_BITMAP_PAD * 2.0).max(4.0);
    let px_w = (dip_w * SOFT_BITMAP_SCALE).ceil().max(8.0) as u32;
    let px_h = (dip_h * SOFT_BITMAP_SCALE).ceil().max(8.0) as u32;
    unsafe {
        let rt = target.CreateCompatibleRenderTarget(
            Some(&D2D_SIZE_F {
                width: dip_w,
                height: dip_h,
            }),
            Some(&D2D_SIZE_U {
                width: px_w,
                height: px_h,
            }),
            None,
            D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
        )?;
        configure_smooth_text(factory, &rt);
        rt.BeginDraw();
        rt.Clear(Some(&rgba(0, 0.0)));
        let opts = D2D1_DRAW_TEXT_OPTIONS_NO_SNAP;
        let core = rt.CreateSolidColorBrush(&color(argb, 0.56), None)?;
        let tap = rt.CreateSolidColorBrush(&color(argb, 0.28), None)?;
        let origin = point(SOFT_BITMAP_PAD, SOFT_BITMAP_PAD);
        for (dx, dy) in [(-0.9, -0.9), (0.9, -0.9), (-0.9, 0.9), (0.9, 0.9)] {
            rt.DrawTextLayout(
                point(origin.X + dx, origin.Y + dy),
                &label.glyphs,
                &tap,
                opts,
            );
        }
        rt.DrawTextLayout(origin, &label.glyphs, &core, opts);
        rt.EndDraw(None, None)?;
        rt.GetBitmap()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_defocused_row(
    target: &ID2D1DCRenderTarget,
    label: &LeftLabel,
    soft: Option<&ID2D1Bitmap>,
    argb: u32,
    opacity: f32,
    blur_dip: f32,
) -> Result<()> {
    let origin = point(0.0, -label.height * 0.5);
    let opts = D2D1_DRAW_TEXT_OPTIONS_NO_SNAP;
    let (sharp_w, soft_w, extra_w) = blur_blend_weights(blur_dip);
    if let Some(bmp) = soft {
        let base_rect = D2D_RECT_F {
            left: -SOFT_BITMAP_PAD,
            top: origin.Y - SOFT_BITMAP_PAD,
            right: label.width + SOFT_BITMAP_PAD,
            bottom: origin.Y + label.height + SOFT_BITMAP_PAD,
        };
        if extra_w > 0.005 {
            let ea = (opacity * extra_w).clamp(0.0, 1.0);
            for dx in [-0.9, 0.9] {
                let shifted = D2D_RECT_F {
                    left: base_rect.left + dx,
                    right: base_rect.right + dx,
                    ..base_rect
                };
                target.DrawBitmap(
                    bmp,
                    Some(&shifted),
                    ea,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
        }
        if soft_w > 0.005 {
            let sa = (opacity * soft_w).clamp(0.0, 1.0);
            target.DrawBitmap(
                bmp,
                Some(&base_rect),
                sa,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        if sharp_w > 0.005 {
            let brush = target.CreateSolidColorBrush(&color(argb, (opacity * sharp_w).clamp(0.0, 1.0)), None)?;
            target.DrawTextLayout(origin, &label.glyphs, &brush, opts);
        }
        return Ok(());
    }
    let brush = target.CreateSolidColorBrush(&color(argb, opacity.clamp(0.0, 1.0)), None)?;
    target.DrawTextLayout(origin, &label.glyphs, &brush, opts);
    Ok(())
}
