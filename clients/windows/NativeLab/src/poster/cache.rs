// 封面情绪调色板与艺术字离屏位图双层缓存：按封面+标题缓存结果，实现详情页静息零重绘、零额外 GPU pass。
use super::{
    build_detail_tone_palette,
    fonts::PosterFontBank,
    mood::{CoverGrid, DetailEntityKind},
    render::{draw_wordmark, RenderCtx, WordmarkRenderPalette},
    DetailTonePalette, ResolvedWordmarkPlan,
};
use crate::paint::rgba;
use std::{
    cell::{OnceCell, RefCell},
    collections::{HashMap, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
};
use windows::{
    core::Result,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::IDWriteFactory,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
use windows_numerics::Matrix3x2;

const MAX_PALETTE_CACHE: usize = 32;
const MAX_BITMAP_CACHE: usize = 6;

#[allow(dead_code)]
pub struct CachedWordmark {
    pub bitmap: ID2D1Bitmap1,
    pub width_dip: f32,
    pub height_dip: f32,
}

/// 挂在 Paint 上的智能海报艺术字与情绪调色板缓存（惰性载入字体、有界内存 < 4 MB、缩放自动清理）。
#[derive(Default)]
pub struct WordmarkCache {
    fonts: OnceCell<Option<PosterFontBank>>,
    palettes: RefCell<HashMap<u64, DetailTonePalette>>,
    palette_order: RefCell<VecDeque<u64>>,
    bitmaps: RefCell<HashMap<u64, CachedWordmark>>,
    bitmap_order: RefCell<VecDeque<u64>>,
}

impl WordmarkCache {
    #[cfg(test)]
    pub(crate) fn bitmap_count(&self) -> usize {
        self.bitmaps.borrow().len()
    }

    pub fn clear_bitmaps(&self) {
        self.bitmaps.borrow_mut().clear();
        self.bitmap_order.borrow_mut().clear();
    }

    pub fn fonts(&self, factory: &IDWriteFactory) -> Option<&PosterFontBank> {
        self.fonts
            .get_or_init(|| PosterFontBank::new(factory).ok())
            .as_ref()
    }

    /// 按实体唯一键、标题、封面 24×24 网格哈希与主题模式 O(1) 复用已计算的封面情绪与点缀色板。
    pub fn resolve_palette(
        &self,
        grid: Option<&CoverGrid>,
        entity_key: &str,
        title: &str,
        kind: DetailEntityKind,
        is_light: bool,
        evidence: Option<&super::ArtistEvidence>,
    ) -> DetailTonePalette {
        let mut h = DefaultHasher::new();
        kind.hash(&mut h);
        entity_key.hash(&mut h);
        title.hash(&mut h);
        evidence.hash(&mut h);
        is_light.hash(&mut h);
        grid.map(|g| (g.hash, g.short_edge, g.opaque)).hash(&mut h);
        let key = h.finish();

        if let Some(hit) = self.palettes.borrow().get(&key) {
            return hit.clone();
        }
        let computed = build_detail_tone_palette(grid, entity_key, title, kind, is_light, evidence);
        let mut map = self.palettes.borrow_mut();
        let mut order = self.palette_order.borrow_mut();
        if order.len() >= MAX_PALETTE_CACHE {
            if let Some(old) = order.pop_front() {
                map.remove(&old);
            }
        }
        order.push_back(key);
        map.insert(key, computed.clone());
        computed
    }

    /// 必须在无裁切栈压入时调用：命中则零绘制直接返回缓存位图；未命中则单次离屏烘焙后驻留复用。
    #[allow(clippy::too_many_arguments)]
    pub fn get_or_render(
        &self,
        dc: &ID2D1DeviceContext,
        dw_factory: &IDWriteFactory,
        title: &str,
        plan: &ResolvedWordmarkPlan,
        palette: WordmarkRenderPalette,
        width_dip: f32,
        height_dip: f32,
    ) -> Result<Option<ID2D1Bitmap1>> {
        let w_q = width_dip.round().clamp(64.0, 1280.0) as u32;
        let h_q = height_dip.round().clamp(40.0, 260.0) as u32;
        let (mut dpi_x, mut dpi_y) = (96.0f32, 96.0f32);
        unsafe { dc.GetDpi(&mut dpi_x, &mut dpi_y) };
        let scale = dpi_x / 96.0;

        let mut h = DefaultHasher::new();
        title.hash(&mut h);
        plan.template.id.hash(&mut h);
        plan.seed_hash.hash(&mut h);
        palette.primary_ink.hash(&mut h);
        palette.secondary_ink.hash(&mut h);
        palette.accent_color.hash(&mut h);
        palette.canvas_backdrop.hash(&mut h);
        palette.is_bright_backdrop.hash(&mut h);
        palette.accent_linked.hash(&mut h);
        w_q.hash(&mut h);
        h_q.hash(&mut h);
        dpi_x.to_bits().hash(&mut h);
        let key = h.finish();

        if let Some(hit) = self.bitmaps.borrow().get(&key) {
            return Ok(Some(hit.bitmap.clone()));
        }

        let Some(fonts) = self.fonts(dw_factory) else {
            return Ok(None);
        };
        // 任一字形缺失时整行交回 DirectWrite，避免逐字绘制留下空洞。
        let spec = plan.template;
        let display = super::render::format_wordmark_text(title, spec);
        if display.chars().any(|ch| {
            !ch.is_whitespace() && fonts.resolve_glyph(ch, spec.glyph).is_none()
        }) {
            return Ok(None);
        }

        // 以最小可读字号实测，超宽时使用系统标题，避免字形在离屏边界被截断。
        use super::catalog::WordmarkLayout::*;
        let room = match spec.layout {
            SingleLine | ArchCrest => 0.90,
            _ => 0.73,
        } * width_dip;
        let fits = |line: &str| super::geometry::measure_line_width(fonts, line, spec, 20.) <= room;
        if !(if matches!(spec.layout, DualLineStack | CutoutBlocks) {
            display.split_whitespace().all(fits)
        } else {
            fits(&display)
        }) {
            return Ok(None);
        }

        let px_w = (w_q as f32 * scale).round().max(1.0) as u32;
        let px_h = (h_q as f32 * scale).round().max(1.0) as u32;
        let d2d_factory = unsafe { dc.GetFactory()? };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi_x,
            dpiY: dpi_y,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };

        let bitmap = unsafe {
            let bmp = dc.CreateBitmap(D2D_SIZE_U { width: px_w, height: px_h }, None, 0, &props)?;
            let original = dc.GetTarget()?;
            let mut prev_tf = Matrix3x2::identity();
            dc.GetTransform(&mut prev_tf);
            dc.SetTarget(&bmp);
            dc.SetTransform(&Matrix3x2::identity());
            dc.Clear(Some(&rgba(0x000000, 0.0)));
            let ctx = RenderCtx {
                dc,
                d2d_factory: &d2d_factory,
                fonts,
            };
            let res = draw_wordmark(&ctx, w_q as f32, h_q as f32, title, plan, palette);
            dc.SetTarget(&original);
            dc.SetTransform(&prev_tf);
            res?;
            bmp
        };

        let mut map = self.bitmaps.borrow_mut();
        let mut order = self.bitmap_order.borrow_mut();
        if order.len() >= MAX_BITMAP_CACHE {
            if let Some(old) = order.pop_front() {
                map.remove(&old);
            }
        }
        order.push_back(key);
        map.insert(
            key,
            CachedWordmark {
                bitmap: bitmap.clone(),
                width_dip: w_q as f32,
                height_dip: h_q as f32,
            },
        );
        Ok(Some(bitmap))
    }
}
