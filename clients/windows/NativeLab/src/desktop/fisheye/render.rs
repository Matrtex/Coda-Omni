// 左侧鱼眼桌面歌词单通道 Direct2D/DirectWrite 渲染器，支持动态尺寸/字号自适应与零额外 GPU pass。

use super::{
    geometry::{
        resolve_fisheye_dimensions, row_matrix, row_transform_for_metrics, FisheyeMetrics,
        TOOLBAR_HEIGHT,
    },
    FisheyeSnapshot,
};
use crate::{
    desktop::{
        contrast::Ink,
        render::{color, create_toolbar_icons, draw_toolbar_chrome, point, Bitmap, Frame},
    },
    media::VerbatimSpan,
    paint::rgba,
};
use std::collections::HashMap;
use windows::{
    core::{w, Result},
    Win32::{
        Foundation::*,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION},
        },
        UI::WindowsAndMessaging::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

const LAYOUT_CACHE_LIMIT: usize = 40;

struct LeftLabel {
    glyphs: IDWriteTextLayout,
    width: f32,
    height: f32,
}

fn create_min_format(factory: &IDWriteFactory, min_size: f32) -> Result<IDWriteTextFormat> {
    unsafe {
        let fmt = factory.CreateTextFormat(
            w!("Microsoft YaHei UI"),
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            min_size,
            w!("zh-CN"),
        )?;
        fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        Ok(fmt)
    }
}

fn create_left_label(
    factory: &IDWriteFactory,
    text: &str,
    size: f32,
    min_size: f32,
    max_width: f32,
) -> Result<LeftLabel> {
    unsafe {
        let fmt = factory.CreateTextFormat(
            w!("Microsoft YaHei UI"),
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("zh-CN"),
        )?;
        fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
        let units: Vec<u16> = text
            .encode_utf16()
            .map(|u| match u {
                10..=13 | 0x85 | 0x2028 | 0x2029 => 32,
                _ => u,
            })
            .collect();
        let height = (size * 1.55).ceil();
        let glyphs = factory.CreateTextLayout(&units, &fmt, max_width, height)?;
        let mut metrics = DWRITE_TEXT_METRICS::default();
        glyphs.GetMetrics(&mut metrics)?;
        let fit = ((max_width - 2.0) / metrics.widthIncludingTrailingWhitespace.max(1.0)).min(1.0);
        if fit < 1.0 {
            let shrunk = (size * fit).max(min_size);
            glyphs.SetFontSize(
                shrunk,
                DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: units.len() as u32,
                },
            )?;
            glyphs.GetMetrics(&mut metrics)?;
        }
        let sign = factory.CreateEllipsisTrimmingSign(&fmt)?;
        glyphs.SetTrimming(
            &DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            },
            &sign,
        )?;
        let measured = metrics.widthIncludingTrailingWhitespace.max(metrics.width);
        let width = (measured + 2.0).ceil().min(max_width).max(1.0);
        glyphs.SetMaxWidth(width)?;
        Ok(LeftLabel {
            glyphs,
            width,
            height,
        })
    }
}

pub(crate) struct FisheyeCanvas {
    contours: crate::paint::Contours,
    factory: IDWriteFactory,
    min_fmt: IDWriteTextFormat,
    target: ID2D1DCRenderTarget,
    pub(super) buffer: Bitmap,
    icons: Vec<(ID2D1PathGeometry, f32)>,
    cache: HashMap<(usize, String), LeftLabel>,
    cache_revision: u64,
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
            let target = d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let buffer = Bitmap::new(size.cx, size.cy)?;
            let bounds = RECT {
                right: size.cx,
                bottom: size.cy,
                ..Default::default()
            };
            target.BindDC(buffer.dc, &bounds)?;
            let icons = create_toolbar_icons(&d2d)?;
            Ok(Self {
                contours: crate::paint::Contours::new(d2d),
                factory,
                min_fmt,
                target,
                buffer,
                icons,
                cache: HashMap::with_capacity(12),
                cache_revision: 0,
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
        self.sub_cache = None;
        Ok(true)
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
        stops: &[(f32, u32)],
        alpha: f32,
    ) -> Result<ID2D1LinearGradientBrush> {
        let list: Vec<_> = stops
            .iter()
            .map(|&(pos, argb)| D2D1_GRADIENT_STOP {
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
        let font_ratio = (self.metrics.base_font / 25.0).clamp(0.8, 1.5);
        let edge_r = (if is_active { 1.0 } else { 0.72 }) * font_ratio;
        let outline_a = (if is_active { 0.62 } else { 0.44 } * xf.opacity).clamp(0.0, 1.0);
        let rim = self.solid(ink.edge, ink.outline(outline_a).min(1.0))?;
        let shadow = self.solid(ink.edge, (0.34 * xf.opacity).clamp(0.0, 1.0))?;
        let base = self.solid(ink.pending, xf.opacity)?;
        unsafe {
            t.SetTransform(&mat);
            // 100% 全透明背景下的轻量单次投影 + 对称细描边，兼顾深浅壁纸可读性与零额外 GPU pass。
            t.DrawTextLayout(
                point(origin.X + 0.8 * font_ratio, origin.Y + 1.6 * font_ratio),
                &label.glyphs,
                &shadow,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            for (dx, dy) in [(-edge_r, 0.0), (edge_r, 0.0), (0.0, -edge_r), (0.0, edge_r)] {
                t.DrawTextLayout(
                    point(origin.X + dx, origin.Y + dy),
                    &label.glyphs,
                    &rim,
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            t.DrawTextLayout(origin, &label.glyphs, &base, D2D1_DRAW_TEXT_OPTIONS_NONE);
            if is_active {
                let p = progress.clamp(0.0, 1.0);
                if p >= 1.0 {
                    let sung = self.solid(ink.sung, xf.opacity)?;
                    t.DrawTextLayout(origin, &label.glyphs, &sung, D2D1_DRAW_TEXT_OPTIONS_NONE);
                } else if p > 0.0 {
                    let x = label.width * p;
                    let band = 18.0 * font_ratio;
                    let sweep = self.gradient(
                        point(x - band, origin.Y),
                        point(x + 1.0, origin.Y),
                        &[
                            (0.0, ink.sung),
                            (0.58, ink.glow),
                            (0.90, ink.tip),
                            (1.0, ink.tip & 0xffffff),
                        ],
                        xf.opacity,
                    )?;
                    t.DrawTextLayout(origin, &label.glyphs, &sweep, D2D1_DRAW_TEXT_OPTIONS_NONE);
                }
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
        unsafe {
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
                    for idx in order {
                        let row = &snap.rows[idx];
                        let key = (row.index, row.text.clone());
                        if let Some(label) = self.cache.get(&key) {
                            let dist = row.index as f32 - snap.scroll_pos;
                            let is_active = Some(row.index) == snap.active_index;
                            self.draw_row(
                                label,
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
                                let sub_y = m.center_y + xf.dy + m.base_font * 0.90;
                                let sub_x = m.left_margin + xf.dx;
                                let origin = point(sub_x, sub_y - sub.height * 0.5);
                                let rim = self.solid(
                                    self.ink[1].edge,
                                    self.ink[1].outline(0.45 * xf.opacity).min(1.0),
                                )?;
                                let fill = self.solid(self.ink[1].sub, 0.88 * xf.opacity)?;
                                for (dx, dy) in [(-0.75, 0.0), (0.75, 0.0), (0.0, -0.75), (0.0, 0.75)]
                                {
                                    self.target.DrawTextLayout(
                                        point(origin.X + dx, origin.Y + dy),
                                        &sub.glyphs,
                                        &rim,
                                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                                    );
                                }
                                self.target.DrawTextLayout(
                                    origin,
                                    &sub.glyphs,
                                    &fill,
                                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                                );
                            }
                        }
                    }
                    Ok(())
                })();
                self.target.PopAxisAlignedClip();
                inner
            })();
            self.target.EndDraw(None, None)?;
            draw_result?;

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
