// 主舞台多行折行歌词的变高纵向排布、滚动焦点映射、逐字合并染色区间与可见裁剪。

use crate::{
    model::ROW,
    motion,
    paint::{rect, Rect},
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) const PRIMARY_FONT_SIZE: f32 = 26.5;
pub(crate) const PRIMARY_LINE_HEIGHT: f32 = 37.0;
pub(crate) const PRIMARY_BASELINE: f32 = 29.0;
pub(crate) const SUB_FONT_SIZE: f32 = 14.5;
pub(crate) const SUB_LINE_HEIGHT: f32 = 21.0;
pub(crate) const SUB_BASELINE: f32 = 16.5;
pub(crate) const SUB_GAP: f32 = 5.0;
pub(crate) const BASE_ROW_CHROME: f32 = 32.0;
pub(crate) const MAX_SCALE: f32 = 1.14;
pub(crate) const SECONDARY_INSET: f32 = 41.0;
const EXTRA_SCALE_GAP: f32 = 16.0;
const BLUR_CULL_MARGIN: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowMetrics {
    pub primary_h: f32,
    pub sub_h: f32,
    pub content_h: f32,
    pub slot_h: f32,
    pub center_y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowBoxes {
    pub primary: Rect,
    pub sub: Option<Rect>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct LyricsFlow {
    pub rows: Vec<RowMetrics>,
    pub max_half_h: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct KaraokeRun {
    pub start_utf16: u32,
    pub len_utf16: u32,
    pub shade: usize,
}

/// 将宽度量化到 0.5 DIP，避免窗口微抖导致排版缓存抖动。
pub(crate) fn quantize_width(width: f32) -> u32 {
    (width.max(1.0) * 2.0).round() as u32
}

/// 将宽屏歌词缩放倍率量化到 0.02 步进，避免窗口拖拽时频繁重建 DirectWrite 字体格式与缓存。
pub(crate) fn quantize_scale(scale: f32) -> u16 {
    (scale.clamp(1.0, 1.35) * 50.0).round() as u16
}

/// 按最大聚焦缩放 1.14x 预留水平宽度并量化至 0.5 DIP，确保折行布局与景深位图尺寸严格一致。
pub(crate) fn row_text_width(column_width: f32, secondary: bool) -> f32 {
    row_text_width_scaled(column_width, secondary, 1.0)
}

/// 按宽屏字号倍率预留最大聚焦宽度，避免宽屏副声部缩进或折行裁切。
pub(crate) fn row_text_width_scaled(column_width: f32, secondary: bool, scale: f32) -> f32 {
    let s = quantize_scale(scale) as f32 / 50.0;
    let inset = if secondary { SECONDARY_INSET * s } else { 0.0 };
    let raw = (column_width.max(1.0) / MAX_SCALE - inset).max(1.0);
    (quantize_width(raw) as f32 * 0.5).max(1.0)
}

/// 依据实测主歌词与译文折行高度计算单行槽位高度，单行无译文与 ROW(69) 精确一致，超长多行预留 1.14x 缩放安全间隙。
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn compute_row_metrics(primary_h: f32, sub_h: f32) -> RowMetrics {
    compute_row_metrics_scaled(primary_h, sub_h, 1.0)
}

/// 按宽屏字号倍率等比放大行高与行距，标准窗口（scale=1.0）与 ROW(69) 完全一致。
pub(crate) fn compute_row_metrics_scaled(primary_h: f32, sub_h: f32, scale: f32) -> RowMetrics {
    let s = quantize_scale(scale) as f32 / 50.0;
    let primary_h = primary_h.max(PRIMARY_LINE_HEIGHT * s);
    let sub_h = if sub_h > 0.0 {
        sub_h.max(SUB_LINE_HEIGHT * s)
    } else {
        0.0
    };
    let content_h = if sub_h > 0.0 {
        primary_h + SUB_GAP * s + sub_h
    } else {
        primary_h
    };
    let slot_h = (content_h + BASE_ROW_CHROME * s).max(content_h * MAX_SCALE + EXTRA_SCALE_GAP * s);
    RowMetrics {
        primary_h,
        sub_h,
        content_h,
        slot_h,
        center_y: 0.0,
    }
}

impl RowMetrics {
    /// 以局部纵坐标 0 为行垂直中心构造主歌词与译文矩形，对齐 WPF RenderTransformOrigin=(0, 0.5)。
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn local_boxes(&self, inset: f32, text_w: f32) -> RowBoxes {
        self.local_boxes_scaled(inset, text_w, 1.0)
    }

    /// 按宽屏倍率构造主歌词与译文局部矩形，保持副行间距随字号等比呼吸。
    pub(crate) fn local_boxes_scaled(&self, inset: f32, text_w: f32, scale: f32) -> RowBoxes {
        let s = quantize_scale(scale) as f32 / 50.0;
        let top = -self.content_h * 0.5;
        let width = text_w.max(1.0);
        let primary = rect(inset, top, width, self.primary_h);
        let sub = (self.sub_h > 0.0)
            .then(|| rect(inset, top + self.primary_h + SUB_GAP * s, width, self.sub_h));
        RowBoxes { primary, sub }
    }

    /// 计算与相邻行严丝合缝、零重叠的点击命中矩形（裁剪至歌词视口内）。
    pub(crate) fn hit_rect(
        &self,
        lx: f32,
        end_x: f32,
        center: f32,
        viewport: Rect,
    ) -> Option<Rect> {
        let top = (center - self.slot_h * 0.5).max(viewport.top);
        let bottom = (center + self.slot_h * 0.5).min(viewport.bottom);
        (bottom > top).then_some(Rect {
            left: lx,
            top,
            right: end_x.max(lx + 1.0),
            bottom,
        })
    }
}

impl LyricsFlow {
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn from_heights(heights: impl IntoIterator<Item = (f32, f32)>) -> Self {
        Self::from_heights_scaled(heights, 1.0)
    }

    pub(crate) fn from_heights_scaled(
        heights: impl IntoIterator<Item = (f32, f32)>,
        scale: f32,
    ) -> Self {
        let s = quantize_scale(scale) as f32 / 50.0;
        let mut rows: Vec<RowMetrics> = Vec::new();
        let mut max_half_h = ROW * s * 0.5 + BLUR_CULL_MARGIN;
        for (primary_h, sub_h) in heights {
            let mut row = compute_row_metrics_scaled(primary_h, sub_h, scale);
            if let Some(prev) = rows.last() {
                row.center_y = prev.center_y + 0.5 * (prev.slot_h + row.slot_h);
            }
            max_half_h = max_half_h.max(row.slot_h * 0.5 + BLUR_CULL_MARGIN);
            rows.push(row);
        }
        Self { rows, max_half_h }
    }

    /// 将状态机中的固定行步长滚动偏移连续映射至变高流布局的视觉焦点纵坐标。
    pub(crate) fn focal_y(&self, offset: f32) -> f32 {
        if self.rows.is_empty() {
            return 0.0;
        }
        if self.rows.len() == 1 {
            return self.rows[0].center_y;
        }
        let pos = (offset / ROW).clamp(0.0, (self.rows.len() - 1) as f32);
        let idx = (pos.floor() as usize).min(self.rows.len() - 1);
        let frac = pos - idx as f32;
        if idx + 1 < self.rows.len() && frac > 0.0 {
            self.rows[idx].center_y + (self.rows[idx + 1].center_y - self.rows[idx].center_y) * frac
        } else {
            self.rows[idx].center_y
        }
    }

    /// 二分查找与视口相交的歌词行区间，保留跨视口边缘的多行长歌词以避免突兀消失。
    pub(crate) fn visible_range(&self, focal_y: f32, origin: f32, viewport: Rect) -> Range<usize> {
        if self.rows.is_empty() {
            return 0..0;
        }
        let min_y = focal_y + (viewport.top - origin) - self.max_half_h;
        let max_y = focal_y + (viewport.bottom - origin) + self.max_half_h;
        let lo = self.rows.partition_point(|r| r.center_y < min_y);
        let hi = self.rows.partition_point(|r| r.center_y <= max_y);
        lo..hi
    }

    /// 计算手动浏览态最接近视野聚焦带的行索引，用于左侧时间戳参考。
    pub(crate) fn focus_index(&self, offset: f32) -> Option<usize> {
        if self.rows.is_empty() {
            return None;
        }
        let focal_y = self.focal_y(offset);
        let pos = self.rows.partition_point(|r| r.center_y < focal_y);
        let idx = if pos == 0 {
            0
        } else if pos >= self.rows.len() {
            self.rows.len() - 1
        } else if (self.rows[pos].center_y - focal_y).abs()
            < (focal_y - self.rows[pos - 1].center_y).abs()
        {
            pos
        } else {
            pos - 1
        };
        Some(idx)
    }
}

/// 合并连续同色阶的逐字 UTF-16 区间，兼顾中英混排、emoji 代理对与多行折行零闪烁推进。
pub(crate) fn karaoke_runs(text: &str, cursor: f32, max_shade: usize) -> (usize, Vec<KaraokeRun>) {
    if text.is_empty() || max_shade == 0 || cursor <= 0.005 {
        return (0, Vec::new());
    }
    let mut utf16_pos = 0u32;
    let mut runs: Vec<KaraokeRun> = Vec::new();
    for (i, ch) in text.graphemes(true).enumerate() {
        let len = ch.encode_utf16().count() as u32;
        let shade = ((motion::illumination(i, cursor).clamp(0.0, 1.0) * max_shade as f32).round()
            as usize)
            .min(max_shade);
        if shade > 0 {
            if let Some(last) = runs
                .last_mut()
                .filter(|r| r.shade == shade && r.start_utf16 + r.len_utf16 == utf16_pos)
            {
                last.len_utf16 += len;
            } else {
                runs.push(KaraokeRun {
                    start_utf16: utf16_pos,
                    len_utf16: len,
                    shade,
                });
            }
        }
        utf16_pos += len;
    }
    if runs.len() == 1
        && runs[0].shade == max_shade
        && runs[0].start_utf16 == 0
        && runs[0].len_utf16 == utf16_pos
    {
        return (max_shade, Vec::new());
    }
    (0, runs)
}
