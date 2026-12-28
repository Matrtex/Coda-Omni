// 左侧鱼眼桌面歌词单通道 Direct2D/DirectWrite 渲染器，支持动态尺寸/字号自适应与零额外 GPU pass。

use super::{
    blur::{
        blur_blend_weights, create_bound_dc_target, draw_defocused_row, sprite_dest_rect,
        RowSprite, SoftCacheStamp, SoftGlyphCache, ROW_SPRITE_PAD,
    },
    geometry::{
        resolve_fisheye_dimensions, row_matrix, row_transform_for_metrics, FisheyeMetrics,
        TOOLBAR_HEIGHT,
    },
    label::{create_left_label, create_min_format, LeftLabel},
    FisheyeSnapshot,
};
use crate::{
    desktop::{
        contrast::Ink,
        render::{
            color, create_toolbar_icons, draw_soft_shadow, draw_toolbar_chrome, point, Bitmap,
            Frame,
        },
    },
    media::VerbatimSpan,
    paint::rgba,
};
use std::collections::HashMap;
use windows::{
    core::Result,
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION},
        },
        UI::WindowsAndMessaging::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

const LAYOUT_CACHE_LIMIT: usize = 40;

pub(crate) struct FisheyeCanvas {
    d2d: ID2D1Factory,
    contours: crate::paint::Contours,
    factory: IDWriteFactory,
    min_fmt: IDWriteTextFormat,
    target: ID2D1DCRenderTarget,
    device_generation: u64,
    pub(super) buffer: Bitmap,
    icons: Vec<(ID2D1PathGeometry, f32)>,
    cache: HashMap<(usize, String), LeftLabel>,
    cache_revision: u64,
    soft_cache: SoftGlyphCache,
    sub_cache: Option<(String, LeftLabel)>,
    pub(super) ink: [Ink; 2],
    pub(super) presented: bool,
    pub dpi: u32,
    pub size: SIZE,
    pub metrics: FisheyeMetrics,
}

impl FisheyeCanvas {
    #[cfg(test)]
    pub fn new(dpi: u32, work: RECT) -> Result<Self> {
        Self::new_configured(dpi, work, None, 1.0)
    }

    pub fn new_configured(
        dpi: u32,
        work: RECT,
        saved_size: Option<(u16, u16)>,
        font_scale: f32,
    ) -> Result<Self> {
        let (width, height, size) = resolve_fisheye_dimensions(work, dpi, saved_size);
        let metrics = FisheyeMetrics::compute(width, height, font_scale);
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let min_fmt = create_min_format(&factory, metrics.min_font)?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let buffer = Bitmap::new(size.cx, size.cy)?;
            let target = create_bound_dc_target(&d2d, &factory, dpi, &buffer)?;
            let icons = create_toolbar_icons(&d2d)?;
            Ok(Self {
                contours: crate::paint::Contours::new(d2d.clone()),
                d2d,
                factory,
                min_fmt,
                target,
                device_generation: 0,
                buffer,
                icons,
                cache: HashMap::with_capacity(12),
                cache_revision: 0,
                soft_cache: SoftGlyphCache::default(),
                sub_cache: None,
                ink: [Ink::default(); 2],
                presented: false,
                dpi,
                size,
                metrics,
            })
        }
    }

    /// 拖拽缩放或调节字号时复用 D2D/DirectWrite 工厂与矢量图标，仅重建位图与字形缓存。
    pub fn reconfigure(
        &mut self,
        dpi: u32,
        work: RECT,
        saved_size: Option<(u16, u16)>,
        font_scale: f32,
    ) -> Result<bool> {
        let (width, height, size) = resolve_fisheye_dimensions(work, dpi, saved_size);
        let next = FisheyeMetrics::compute(width, height, font_scale);
        let size_changed = self.size != size;
        let metrics_changed = (self.metrics.base_font - next.base_font).abs() > 0.05
            || (self.metrics.min_font - next.min_font).abs() > 0.05
            || (self.metrics.max_text_width - next.max_text_width).abs() > 0.5
            || (self.metrics.center_y - next.center_y).abs() > 0.5
            || (self.metrics.radius_y - next.radius_y).abs() > 0.5
            || self.metrics.visible_half_rows != next.visible_half_rows;
        if !size_changed && !metrics_changed {
            return Ok(false);
        }
        if size_changed {
            let buffer = Bitmap::new(size.cx, size.cy)?;
            let bounds = RECT {
                right: size.cx,
                bottom: size.cy,
                ..Default::default()
            };
            unsafe {
                self.target.BindDC(buffer.dc, &bounds)?;
            }
            self.buffer = buffer;
            self.size = size;
            self.presented = false;
        }
        if (self.metrics.min_font - next.min_font).abs() > 0.05 {
            self.min_fmt = create_min_format(&self.factory, next.min_font)?;
        }
        self.metrics = next;
        self.cache.clear();
        self.soft_cache.clear();
        self.sub_cache = None;
        Ok(true)
    }

    pub(super) fn invalidate_soft_cache(&mut self) {
        self.soft_cache.clear();
    }

    fn recreate_target(&mut self) -> Result<()> {
        unsafe {
            self.target = create_bound_dc_target(&self.d2d, &self.factory, self.dpi, &self.buffer)?;
        }
        self.device_generation = self.device_generation.wrapping_add(1);
        self.soft_cache.clear();
        Ok(())
    }

    /// 测量文本在当前自适应最低字号下的真实无折行宽度，用于识别仍超宽片段并触发二次断行。
    pub fn measure_min_font_width(&self, text: &str) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let units: Vec<u16> = text
            .encode_utf16()
            .map(|u| match u {
                10..=13 | 0x85 | 0x2028 | 0x2029 => 32,
                _ => u,
            })
            .collect();
        unsafe {
            let height = (self.metrics.min_font * 1.55).ceil();
            let Ok(layout) = self
                .factory
                .CreateTextLayout(&units, &self.min_fmt, 16384.0, height)
            else {
                return 0.0;
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_ok() {
                metrics.widthIncludingTrailingWhitespace.max(metrics.width)
            } else {
                0.0
            }
        }
    }

    fn ensure_label(&mut self, revision: u64, index: usize, text: &str) -> Result<&LeftLabel> {
        if self.cache_revision != revision {
            self.cache.clear();
            self.cache_revision = revision;
        } else if self.cache.len() > LAYOUT_CACHE_LIMIT {
            self.cache.clear();
        }
        let key = (index, text.to_owned());
        if !self.cache.contains_key(&key) {
            let built = create_left_label(
                &self.factory,
                text,
                self.metrics.base_font,
                self.metrics.min_font,
                self.metrics.max_text_width,
            )?;
            self.cache.insert(key.clone(), built);
        }
        Ok(self.cache.get(&key).expect("刚写入的字形缓存"))
    }

    fn ensure_sub(&mut self, text: &str) -> Result<Option<&LeftLabel>> {
        if text.is_empty() {
            return Ok(None);
        }
        let stale = self
            .sub_cache
            .as_ref()
            .is_none_or(|(cached, _)| cached != text);
        if stale {
            let max_w = (self.metrics.width - self.metrics.left_margin - 24.0).max(140.0);
            let built = create_left_label(
                &self.factory,
                text,
                self.metrics.sub_font,
                (self.metrics.sub_font * 0.85).max(10.0),
                max_w,
            )?;
            self.sub_cache = Some((text.to_owned(), built));
        }
        Ok(self.sub_cache.as_ref().map(|(_, l)| l))
    }

    /// 用 DirectWrite 精确字形命中盒把当前激活片段的逐字跨度映射为水平扫光比例。
    pub fn pixel_progress_for_span(
        &mut self,
        revision: u64,
        index: usize,
        text: &str,
        span: VerbatimSpan,
    ) -> Result<f32> {
        if span.completed {
            return Ok(1.0);
        }
        let label = self.ensure_label(revision, index, text)?;
        if label.width <= 1.0 {
            return Ok(0.0);
        }
        Ok(
            match crate::paint::lyrics_verbatim::verbatim_sweep_band(&label.glyphs, span) {
                Some((_, _, sweep_x)) => (sweep_x / label.width).clamp(0.0, 1.0),
                None => 0.0,
            },
        )
    }

    fn solid(&self, argb: u32, alpha: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.target.CreateSolidColorBrush(&color(argb, alpha), None) }
    }

    fn gradient(
        &self,
        from: Vector2,
        to: Vector2,
        stops: &[(f32, u32, f32)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let list: Vec<_> = stops
            .iter()
            .map(|&(pos, argb, alpha)| D2D1_GRADIENT_STOP {
                position: pos.clamp(0.0, 1.0),
                color: color(argb, alpha),
            })
            .collect();
        unsafe {
            let stops = self.target.CreateGradientStopCollection(
                &list,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: from,
                    endPoint: to,
                },
                None,
                &stops,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &self,
        label: &LeftLabel,
        sprite: Option<&RowSprite>,
        active_shadow: Option<&ID2D1Bitmap>,
        anchor_x: f32,
        anchor_y: f32,
        distance: f32,
        is_active: bool,
        pop_scale: f32,
        progress: f32,
    ) -> Result<()> {
        let xf = row_transform_for_metrics(distance, is_active, pop_scale, &self.metrics);
        if !xf.visible {
            return Ok(());
        }
        let mat = row_matrix(anchor_x + xf.dx, anchor_y + xf.dy, xf);
        let t = &self.target;
        let origin = point(0.0, -label.height * 0.5);
        let ink = self.ink[0];
        let font_ratio = (self.metrics.base_font / 27.5).clamp(0.78, 1.45);
        let opts = D2D1_DRAW_TEXT_OPTIONS_NO_SNAP;
        unsafe {
            t.SetTransform(&mat);
            if is_active {
                // 当前行柔影复用离屏缓存位图，前景保持 1 次矢量轮廓绘制以兼顾弹性放大锐度与扫光渐变精度。
                if let Some(shadow_bmp) = active_shadow {
                    let dest = sprite_dest_rect(label, origin.Y);
                    t.DrawBitmap(
                        shadow_bmp,
                        Some(&dest),
                        xf.opacity.clamp(0.0, 1.0),
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        None,
                    );
                } else {
                    draw_soft_shadow(
                        t,
                        &label.glyphs,
                        origin,
                        ink.is_on_dark_bg(),
                        xf.opacity,
                        font_ratio,
                        ink.shadow_boost_norm(),
                    )?;
                }
                let p = progress.clamp(0.0, 1.0);
                let pending_a = (ink.pending_opacity() * xf.opacity).clamp(0.0, 1.0);
                if p >= 1.0 {
                    let sung = self.solid(ink.sung, xf.opacity)?;
                    t.DrawTextLayout(origin, &label.glyphs, &sung, opts);
                } else if p > 0.0 {
                    let x = label.width * p;
                    let band = 18.0 * font_ratio;
                    let sweep = self.gradient(
                        point(x - band, origin.Y),
                        point(x + 2.0, origin.Y),
                        &[
                            (0.0, ink.sung, xf.opacity),
                            (0.55, ink.glow, xf.opacity),
                            (0.84, ink.tip, xf.opacity),
                            (1.0, ink.pending, pending_a),
                        ],
                    )?;
                    t.DrawTextLayout(origin, &label.glyphs, &sweep, opts);
                } else {
                    let pending = self.solid(ink.pending, pending_a)?;
                    t.DrawTextLayout(origin, &label.glyphs, &pending, opts);
                }
            } else {
                draw_defocused_row(t, label, sprite, ink, font_ratio, xf.opacity, xf.blur)?;
            }
            t.SetTransform(&Matrix3x2::identity());
        }
        Ok(())
    }

    pub fn present(
        &mut self,
        hwnd: HWND,
        pos: POINT,
        f: &Frame,
        snap: &FisheyeSnapshot,
    ) -> Result<()> {
        for row in &snap.rows {
            self.ensure_label(snap.revision, row.index, &row.text)?;
        }
        if !snap.active_translation.is_empty() {
            let _ = self.ensure_sub(&snap.active_translation)?;
        }

        // 按距离由远及近绘制，确保居中放大弹出的当前行始终处于最上层清晰无遮挡。
        let mut order: Vec<usize> = (0..snap.rows.len()).collect();
        order.sort_by(|&a, &b| {
            let da = (snap.rows[a].index as f32 - snap.scroll_pos).abs();
            let db = (snap.rows[b].index as f32 - snap.scroll_pos).abs();
            db.total_cmp(&da)
        });

        let m = self.metrics;
        let clip_rect = D2D_RECT_F {
            left: 2.0,
            top: TOOLBAR_HEIGHT + 2.0,
            right: m.width - 2.0,
            bottom: m.height - 4.0,
        };
        let font_ratio = (m.base_font / 27.5).clamp(0.78, 1.45);
        unsafe {
            for attempt in 0..2 {
                let stamp = SoftCacheStamp::from_ink(
                    snap.revision,
                    self.ink[0],
                    self.dpi,
                    m.base_font,
                    self.device_generation,
                );
                self.soft_cache.sync_key(stamp);
                for row in &snap.rows {
                    let is_active = Some(row.index) == snap.active_index;
                    if let Some(label) = self.cache.get(&(row.index, row.text.clone())) {
                        if is_active {
                            let _ = self.soft_cache.ensure_active_shadow(
                                &self.target,
                                &self.factory,
                                snap.revision,
                                row.index,
                                &row.text,
                                label,
                                self.ink[0],
                                font_ratio,
                            );
                        } else {
                            let dist = row.index as f32 - snap.scroll_pos;
                            let xf = row_transform_for_metrics(dist, false, snap.pop_scale, &m);
                            if xf.visible {
                                let (sharp_w, soft_w, extra_w) = blur_blend_weights(xf.blur);
                                let need_soft = soft_w > 0.005 || extra_w > 0.005;
                                let need_crisp = !need_soft || sharp_w > 0.005;
                                let _ = self.soft_cache.ensure_row(
                                    &self.target,
                                    &self.factory,
                                    row.index,
                                    &row.text,
                                    label,
                                    self.ink[0],
                                    font_ratio,
                                    need_crisp,
                                    need_soft,
                                );
                            }
                        }
                    }
                }
                if !snap.active_translation.is_empty() {
                    if let Some((_, sub)) = &self.sub_cache {
                        let _ = self.soft_cache.ensure_sub_sprite(
                            &self.target,
                            &self.factory,
                            &snap.active_translation,
                            sub,
                            self.ink[1],
                            m.sub_font,
                            self.dpi,
                            self.device_generation,
                        );
                    }
                }
                self.target.BeginDraw();
                self.target.SetTransform(&Matrix3x2::identity());
                self.target.Clear(Some(&rgba(0, 0.0)));
                let draw_result = (|| -> Result<()> {
                    draw_toolbar_chrome(
                        &self.target,
                        &self.contours,
                        &self.icons,
                        m.width,
                        m.height,
                        f,
                    )?;
                    self.target
                        .PushAxisAlignedClip(&clip_rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    let inner = (|| -> Result<()> {
                        let active_shadow = self.soft_cache.active_shadow();
                        for &idx in &order {
                            let row = &snap.rows[idx];
                            if let Some(label) = self.cache.get(&(row.index, row.text.clone())) {
                                let dist = row.index as f32 - snap.scroll_pos;
                                let is_active = Some(row.index) == snap.active_index;
                                let sprite = (!is_active)
                                    .then(|| self.soft_cache.get(row.index, &row.text))
                                    .flatten();
                                self.draw_row(
                                    label,
                                    sprite,
                                    if is_active { active_shadow } else { None },
                                    m.left_margin,
                                    m.center_y,
                                    dist,
                                    is_active,
                                    snap.pop_scale,
                                    f.progress,
                                )?;
                            }
                        }
                        if !snap.active_translation.is_empty() {
                            if let Some((_, sub)) = &self.sub_cache {
                                let active_d = snap
                                    .active_index
                                    .map_or(0.0, |i| i as f32 - snap.scroll_pos);
                                let xf =
                                    row_transform_for_metrics(active_d, true, snap.pop_scale, &m);
                                if xf.visible {
                                    let sub_x = m.left_margin + xf.dx;
                                    let sub_y = m.center_y + xf.dy + m.base_font * 0.90;
                                    if let Some(bmp) = self.soft_cache.sub_sprite() {
                                        let dest = D2D_RECT_F {
                                            left: sub_x - ROW_SPRITE_PAD,
                                            top: sub_y - sub.height * 0.5 - ROW_SPRITE_PAD,
                                            right: sub_x + sub.width + ROW_SPRITE_PAD,
                                            bottom: sub_y + sub.height * 0.5 + ROW_SPRITE_PAD,
                                        };
                                        self.target.DrawBitmap(
                                            bmp,
                                            Some(&dest),
                                            xf.opacity.clamp(0.0, 1.0),
                                            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                                            None,
                                        );
                                    } else {
                                        let origin = point(sub_x, sub_y - sub.height * 0.5);
                                        draw_soft_shadow(
                                            &self.target,
                                            &sub.glyphs,
                                            origin,
                                            self.ink[1].is_on_dark_bg(),
                                            0.88 * xf.opacity,
                                            0.85,
                                            self.ink[1].shadow_boost_norm(),
                                        )?;
                                        let fill = self.solid(
                                            self.ink[1].sub,
                                            (self.ink[1].sub_opacity() * xf.opacity).clamp(0.0, 1.0),
                                        )?;
                                        self.target.DrawTextLayout(
                                            origin,
                                            &sub.glyphs,
                                            &fill,
                                            D2D1_DRAW_TEXT_OPTIONS_NO_SNAP,
                                        );
                                    }
                                }
                            }
                        }
                        Ok(())
                    })();
                    self.target.PopAxisAlignedClip();
                    inner
                })();
                let end = self.target.EndDraw(None, None);
                if let Err(err) = end {
                    if attempt == 0 && err.code() == D2DERR_RECREATE_TARGET {
                        self.recreate_target()?;
                        continue;
                    }
                    return Err(err);
                }
                draw_result?;
                break;
            }

            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&pos),
                Some(&self.size),
                Some(self.buffer.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )?;
            self.presented = true;
            Ok(())
        }
    }
}
