// 左侧鱼眼行级离屏位图缓存（清晰带柔影 + 0.42x 外缘失焦柔化 + 当前行柔影 + 译文），消除每帧重复 DrawTextLayout。

use super::label::LeftLabel;
use crate::{
    desktop::{
        contrast::Ink,
        render::{color, configure_smooth_text, draw_soft_shadow, point, Bitmap},
    },
    paint::rgba,
};
use std::collections::HashMap;
use windows::{
    core::Result,
    Win32::{
        Foundation::{D2DERR_RECREATE_TARGET, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
};

pub(super) const SOFT_CACHE_LIMIT: usize = 40;
pub(super) const ROW_SPRITE_PAD: f32 = 6.0;
const SOFT_BITMAP_SCALE: f32 = 0.42;

/// 重建并绑定 Direct2D DC 渲染目标（供初始化与 D2DERR_RECREATE_TARGET 恢复共用）。
pub(super) unsafe fn create_bound_dc_target(
    d2d: &ID2D1Factory,
    factory: &IDWriteFactory,
    dpi: u32,
    buffer: &Bitmap,
) -> Result<ID2D1DCRenderTarget> {
    let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi as f32,
        dpiY: dpi as f32,
        ..Default::default()
    })?;
    configure_smooth_text(factory, &target);
    let bounds = RECT {
        right: buffer.width,
        bottom: buffer.height,
        ..Default::default()
    };
    target.BindDC(buffer.dc, &bounds)?;
    Ok(target)
}

/// 按外缘失焦半径（0.0..=2.0 DIP）计算（清晰层权重, 柔化层权重, 远缘额外柔晕权重）。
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

/// 行级离屏位图缓存失效键：纳入词库修订、非当前行色、明暗体系、柔影档位、DPI、字号与设备重建代数。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct SoftCacheStamp {
    pub revision: u64,
    pub ink_color: u32,
    pub on_dark_bg: bool,
    pub shadow_boost: u8,
    pub dpi: u32,
    pub scale_q: u16,
    pub device_generation: u64,
}

impl SoftCacheStamp {
    #[cfg(test)]
    pub(super) fn from_state(
        revision: u64,
        ink_color: u32,
        dpi: u32,
        base_font: f32,
        device_generation: u64,
    ) -> Self {
        Self::build(revision, ink_color, true, 0, dpi, base_font, device_generation)
    }

    pub(super) fn from_ink(
        revision: u64,
        ink: Ink,
        dpi: u32,
        base_font: f32,
        device_generation: u64,
    ) -> Self {
        Self::build(
            revision,
            ink.inactive,
            ink.is_on_dark_bg(),
            ink.shadow_boost,
            dpi,
            base_font,
            device_generation,
        )
    }

    fn build(
        revision: u64,
        ink_color: u32,
        on_dark_bg: bool,
        shadow_boost: u8,
        dpi: u32,
        base_font: f32,
        device_generation: u64,
    ) -> Self {
        let scale_q = if base_font.is_finite() {
            (base_font * 10.0).round().clamp(0.0, u16::MAX as f32) as u16
        } else {
            0
        };
        Self {
            revision,
            ink_color,
            on_dark_bg,
            shadow_boost,
            dpi,
            scale_q,
            device_generation,
        }
    }
}

pub(super) struct RowSprite {
    pub crisp: Option<ID2D1Bitmap>,
    pub soft: Option<ID2D1Bitmap>,
}

#[cfg_attr(test, derive(Clone))]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct ActiveShadowKey {
    pub revision: u64,
    pub index: usize,
    pub text: String,
    pub on_dark_bg: bool,
    pub shadow_boost: u8,
    pub dpi: u32,
    pub scale_q: u16,
    pub device_generation: u64,
}

#[cfg_attr(test, derive(Clone))]
#[derive(Debug, PartialEq, Eq)]
pub(super) struct SubSpriteKey {
    pub text: String,
    pub sub_color: u32,
    pub sub_alpha: u8,
    pub on_dark_bg: bool,
    pub shadow_boost: u8,
    pub dpi: u32,
    pub sub_font_q: u16,
    pub device_generation: u64,
}

/// 离屏预热错误分类：D2DERR_RECREATE_TARGET 首次尝试触发重建重试、二次失败上抛；其余非设备错误允许安全降级矢量直绘。
pub(super) fn classify_prewarm_error(err: windows::core::Error, attempt: u8) -> Result<bool> {
    if err.code() == D2DERR_RECREATE_TARGET {
        if attempt == 0 {
            return Ok(true);
        }
        return Err(err);
    }
    Ok(false)
}

#[derive(Default)]
pub(super) struct SoftGlyphCache {
    stamp: SoftCacheStamp,
    entries: HashMap<(usize, String), RowSprite>,
    active_shadow: Option<(ActiveShadowKey, ID2D1Bitmap)>,
    sub_sprite: Option<(SubSpriteKey, ID2D1Bitmap)>,
}

impl SoftGlyphCache {
    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.active_shadow = None;
        self.sub_sprite = None;
    }

    pub(super) fn sync_key(&mut self, stamp: SoftCacheStamp) {
        if self.stamp != stamp {
            self.entries.clear();
            self.active_shadow = None;
            self.stamp = stamp;
        }
    }

    pub(super) fn get(&self, index: usize, text: &str) -> Option<&RowSprite> {
        self.entries.get(&(index, text.to_owned()))
    }

    pub(super) fn active_shadow(&self) -> Option<&ID2D1Bitmap> {
        self.active_shadow.as_ref().map(|(_, bmp)| bmp)
    }

    pub(super) fn sub_sprite(&self) -> Option<&ID2D1Bitmap> {
        self.sub_sprite.as_ref().map(|(_, bmp)| bmp)
    }

    /// 按需懒加载非当前行的原生 DPI 清晰层与 `0.42x` 失焦层，避免远端新行入场瞬间同时光栅化双位图。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ensure_row(
        &mut self,
        target: &ID2D1DCRenderTarget,
        factory: &IDWriteFactory,
        index: usize,
        text: &str,
        label: &LeftLabel,
        ink: Ink,
        font_ratio: f32,
        need_crisp: bool,
        need_soft: bool,
    ) -> Result<()> {
        if !need_crisp && !need_soft {
            return Ok(());
        }
        let key = (index, text.to_owned());
        if let Some(entry) = self.entries.get_mut(&key) {
            if need_crisp && entry.crisp.is_none() {
                entry.crisp = Some(rasterize_crisp_row(target, factory, label, ink, font_ratio)?);
            }
            if need_soft && entry.soft.is_none() {
                entry.soft = Some(rasterize_soft_row(
                    target,
                    factory,
                    label,
                    ink,
                    font_ratio,
                    self.stamp.dpi,
                )?);
            }
            return Ok(());
        }
        if self.entries.len() >= SOFT_CACHE_LIMIT {
            self.entries.clear();
        }
        let crisp = if need_crisp {
            Some(rasterize_crisp_row(target, factory, label, ink, font_ratio)?)
        } else {
            None
        };
        let soft = if need_soft {
            Some(rasterize_soft_row(
                target,
                factory,
                label,
                ink,
                font_ratio,
                self.stamp.dpi,
            )?)
        } else {
            None
        };
        self.entries.insert(key, RowSprite { crisp, soft });
        Ok(())
    }

    /// 为当前激活行预渲染单张 6-pass 柔影位图，动画与逐字扫光帧仅需 1 次贴图 + 1 次矢量前景绘制。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ensure_active_shadow(
        &mut self,
        target: &ID2D1DCRenderTarget,
        factory: &IDWriteFactory,
        revision: u64,
        index: usize,
        text: &str,
        label: &LeftLabel,
        ink: Ink,
        font_ratio: f32,
    ) -> Result<()> {
        let key = ActiveShadowKey {
            revision,
            index,
            text: text.to_owned(),
            on_dark_bg: ink.is_on_dark_bg(),
            shadow_boost: ink.shadow_boost,
            dpi: self.stamp.dpi,
            scale_q: self.stamp.scale_q,
            device_generation: self.stamp.device_generation,
        };
        if self.active_shadow.as_ref().is_some_and(|(k, _)| *k == key) {
            return Ok(());
        }
        let bmp = rasterize_shadow_only(target, factory, label, ink, font_ratio)?;
        self.active_shadow = Some((key, bmp));
        Ok(())
    }

    /// 为当前行翻译预渲染单张「柔影 + 译文字形」位图，动画帧仅需 1 次 `DrawBitmap`。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ensure_sub_sprite(
        &mut self,
        target: &ID2D1DCRenderTarget,
        factory: &IDWriteFactory,
        text: &str,
        label: &LeftLabel,
        ink: Ink,
        sub_font: f32,
        dpi: u32,
        device_generation: u64,
    ) -> Result<()> {
        let sub_font_q = if sub_font.is_finite() {
            (sub_font * 10.0).round().clamp(0.0, u16::MAX as f32) as u16
        } else {
            0
        };
        let key = SubSpriteKey {
            text: text.to_owned(),
            sub_color: ink.sub,
            sub_alpha: ink.sub_alpha,
            on_dark_bg: ink.is_on_dark_bg(),
            shadow_boost: ink.shadow_boost,
            dpi,
            sub_font_q,
            device_generation,
        };
        if self.sub_sprite.as_ref().is_some_and(|(k, _)| *k == key) {
            return Ok(());
        }
        let bmp = rasterize_sub_row(target, factory, label, ink)?;
        self.sub_sprite = Some((key, bmp));
        Ok(())
    }
}

fn sprite_dip_size(label: &LeftLabel) -> D2D_SIZE_F {
    D2D_SIZE_F {
        width: (label.width + ROW_SPRITE_PAD * 2.0).max(4.0),
        height: (label.height + ROW_SPRITE_PAD * 2.0).max(4.0),
    }
}

fn render_compatible_bitmap(
    target: &ID2D1DCRenderTarget,
    factory: &IDWriteFactory,
    dip: D2D_SIZE_F,
    px: Option<D2D_SIZE_U>,
    draw: impl FnOnce(&ID2D1BitmapRenderTarget) -> Result<()>,
) -> Result<ID2D1Bitmap> {
    unsafe {
        let rt = target.CreateCompatibleRenderTarget(
            Some(&dip),
            px.as_ref().map(|p| p as *const D2D_SIZE_U),
            None,
            D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
        )?;
        configure_smooth_text(factory, &rt);
        rt.BeginDraw();
        rt.Clear(Some(&rgba(0, 0.0)));
        let draw_res = draw(&rt);
        let end_res = rt.EndDraw(None, None);
        // 优先传播 EndDraw 返回的 D2DERR_RECREATE_TARGET，确保外层触发目标重建与单次重试。
        end_res?;
        draw_res?;
        rt.GetBitmap()
    }
}

fn rasterize_shadow_only(
    target: &ID2D1DCRenderTarget,
    factory: &IDWriteFactory,
    label: &LeftLabel,
    ink: Ink,
    font_ratio: f32,
) -> Result<ID2D1Bitmap> {
    render_compatible_bitmap(target, factory, sprite_dip_size(label), None, |rt| unsafe {
        draw_soft_shadow(
            rt,
            &label.glyphs,
            point(ROW_SPRITE_PAD, ROW_SPRITE_PAD),
            ink.is_on_dark_bg(),
            1.0,
            font_ratio,
            ink.shadow_boost_norm(),
        )
    })
}

fn rasterize_crisp_row(
    target: &ID2D1DCRenderTarget,
    factory: &IDWriteFactory,
    label: &LeftLabel,
    ink: Ink,
    font_ratio: f32,
) -> Result<ID2D1Bitmap> {
    render_compatible_bitmap(target, factory, sprite_dip_size(label), None, |rt| unsafe {
        let origin = point(ROW_SPRITE_PAD, ROW_SPRITE_PAD);
        draw_soft_shadow(
            rt,
            &label.glyphs,
            origin,
            ink.is_on_dark_bg(),
            1.0,
            font_ratio,
            ink.shadow_boost_norm(),
        )?;
        let brush = rt.CreateSolidColorBrush(&color(ink.inactive, 1.0), None)?;
        rt.DrawTextLayout(origin, &label.glyphs, &brush, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
        Ok(())
    })
}

fn rasterize_soft_row(
    target: &ID2D1DCRenderTarget,
    factory: &IDWriteFactory,
    label: &LeftLabel,
    ink: Ink,
    font_ratio: f32,
    dpi: u32,
) -> Result<ID2D1Bitmap> {
    let dip = sprite_dip_size(label);
    let dpi_scale = dpi.max(96) as f32 / 96.0;
    let px = D2D_SIZE_U {
        width: (dip.width * dpi_scale * SOFT_BITMAP_SCALE).ceil().max(8.0) as u32,
        height: (dip.height * dpi_scale * SOFT_BITMAP_SCALE).ceil().max(8.0) as u32,
    };
    render_compatible_bitmap(target, factory, dip, Some(px), |rt| unsafe {
        let origin = point(ROW_SPRITE_PAD, ROW_SPRITE_PAD);
        draw_soft_shadow(
            rt,
            &label.glyphs,
            origin,
            ink.is_on_dark_bg(),
            1.0,
            font_ratio,
            ink.shadow_boost_norm(),
        )?;
        let opts = D2D1_DRAW_TEXT_OPTIONS_NO_SNAP;
        let core = rt.CreateSolidColorBrush(&color(ink.inactive, 0.56), None)?;
        let tap = rt.CreateSolidColorBrush(&color(ink.inactive, 0.28), None)?;
        for (dx, dy) in [(-0.9, -0.9), (0.9, -0.9), (-0.9, 0.9), (0.9, 0.9)] {
            rt.DrawTextLayout(point(origin.X + dx, origin.Y + dy), &label.glyphs, &tap, opts);
        }
        rt.DrawTextLayout(origin, &label.glyphs, &core, opts);
        Ok(())
    })
}

fn rasterize_sub_row(
    target: &ID2D1DCRenderTarget,
    factory: &IDWriteFactory,
    label: &LeftLabel,
    ink: Ink,
) -> Result<ID2D1Bitmap> {
    render_compatible_bitmap(target, factory, sprite_dip_size(label), None, |rt| unsafe {
        let origin = point(ROW_SPRITE_PAD, ROW_SPRITE_PAD);
        draw_soft_shadow(
            rt,
            &label.glyphs,
            origin,
            ink.is_on_dark_bg(),
            0.88,
            0.85,
            ink.shadow_boost_norm(),
        )?;
        let fill = rt.CreateSolidColorBrush(&color(ink.sub, ink.sub_opacity()), None)?;
        rt.DrawTextLayout(origin, &label.glyphs, &fill, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
        Ok(())
    })
}

pub(super) fn sprite_dest_rect(label: &LeftLabel, origin_y: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: -ROW_SPRITE_PAD,
        top: origin_y - ROW_SPRITE_PAD,
        right: label.width + ROW_SPRITE_PAD,
        bottom: origin_y + label.height + ROW_SPRITE_PAD,
    }
}

/// 纯贴图合成非当前行（含自适应紧凑柔影 + 外缘分级失焦柔化），零每帧 DrawTextLayout 与画刷分配。
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_defocused_row(
    target: &ID2D1DCRenderTarget,
    label: &LeftLabel,
    sprite: Option<&RowSprite>,
    ink: Ink,
    font_ratio: f32,
    opacity: f32,
    blur_dip: f32,
) -> Result<()> {
    let origin_y = -label.height * 0.5;
    let base_rect = sprite_dest_rect(label, origin_y);
    let (sharp_w, soft_w, extra_w) = blur_blend_weights(blur_dip);
    if let Some(sp) = sprite {
        let drew_soft = if let Some(soft_bmp) =
            sp.soft.as_ref().filter(|_| soft_w > 0.005 || extra_w > 0.005)
        {
            if extra_w > 0.005 {
                let ea = (opacity * extra_w).clamp(0.0, 1.0);
                for dx in [-0.9, 0.9] {
                    let shifted = D2D_RECT_F {
                        left: base_rect.left + dx,
                        right: base_rect.right + dx,
                        ..base_rect
                    };
                    target.DrawBitmap(
                        soft_bmp,
                        Some(&shifted),
                        ea,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            }
            if soft_w > 0.005 {
                target.DrawBitmap(
                    soft_bmp,
                    Some(&base_rect),
                    (opacity * soft_w).clamp(0.0, 1.0),
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                );
            }
            if sharp_w > 0.005 {
                if let Some(crisp_bmp) = sp.crisp.as_ref() {
                    target.DrawBitmap(
                        crisp_bmp,
                        Some(&base_rect),
                        (opacity * sharp_w).clamp(0.0, 1.0),
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                }
            }
            true
        } else {
            false
        };
        if drew_soft {
            return Ok(());
        }
        if let Some(crisp_bmp) = sp.crisp.as_ref() {
            target.DrawBitmap(
                crisp_bmp,
                Some(&base_rect),
                opacity.clamp(0.0, 1.0),
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            return Ok(());
        }
    }
    let origin = point(0.0, origin_y);
    draw_soft_shadow(
        target,
        &label.glyphs,
        origin,
        ink.is_on_dark_bg(),
        opacity,
        font_ratio,
        ink.shadow_boost_norm(),
    )?;
    let brush = target.CreateSolidColorBrush(&color(ink.inactive, opacity.clamp(0.0, 1.0)), None)?;
    target.DrawTextLayout(origin, &label.glyphs, &brush, D2D1_DRAW_TEXT_OPTIONS_NO_SNAP);
    Ok(())
}
