// 主舞台歌词折行排版测量、逐字合并染色、景深副行与视口上下羽化遮罩。

use super::{
    lyrics_flow::{
        karaoke_runs, quantize_scale, quantize_width, row_scale, row_text_width, LyricsFlow,
        PRIMARY_BASELINE, PRIMARY_FONT_SIZE, PRIMARY_LINE_HEIGHT, SCALE_UNITS, SUB_BASELINE,
        SUB_FONT_SIZE, SUB_LINE_HEIGHT,
    },
    rgba, Paint, Rect,
};
use std::{cell::RefCell, collections::HashMap, mem::ManuallyDrop, rc::Rc};
use windows::{
    core::{w, Interface, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

const WRAPPED_CACHE_LIMIT: usize = 512;

type WrappedKey = (String, bool, u32, u16);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct WrappedMetrics {
    pub width: f32,
    pub height: f32,
    pub lines: u32,
}

#[derive(Clone)]
pub(super) struct CachedWrapped {
    pub(super) layout: IDWriteTextLayout,
    pub(super) metrics: WrappedMetrics,
}

struct CachedFlow {
    signature: (u32, bool, u64, u16),
    line_count: usize,
    flow: Rc<LyricsFlow>,
}

pub(crate) struct LyricsPaint {
    primary_fmt: RefCell<Option<(u16, IDWriteTextFormat)>>,
    sub_fmt: RefCell<Option<(u16, IDWriteTextFormat)>>,
    wrapped: RefCell<HashMap<WrappedKey, CachedWrapped>>,
    flow: RefCell<Option<CachedFlow>>,
}

impl LyricsPaint {
    pub(crate) fn new() -> Self {
        Self {
            primary_fmt: RefCell::new(None),
            sub_fmt: RefCell::new(None),
            wrapped: RefCell::default(),
            flow: RefCell::default(),
        }
    }

    fn format(
        &self,
        factory: &IDWriteFactory,
        primary: bool,
        scale_q: u16,
    ) -> Result<IDWriteTextFormat> {
        let slot = if primary {
            &self.primary_fmt
        } else {
            &self.sub_fmt
        };
        if let Some((cached_q, fmt)) = slot.borrow().as_ref() {
            if *cached_q == scale_q {
                return Ok(fmt.clone());
            }
        }
        let s = scale_q as f32 / SCALE_UNITS;
        let created = if primary {
            create_wrapped_format(
                factory,
                PRIMARY_FONT_SIZE * s,
                DWRITE_FONT_WEIGHT_BOLD,
                PRIMARY_LINE_HEIGHT * s,
                PRIMARY_BASELINE * s,
            )?
        } else {
            create_wrapped_format(
                factory,
                SUB_FONT_SIZE * s,
                DWRITE_FONT_WEIGHT_NORMAL,
                SUB_LINE_HEIGHT * s,
                SUB_BASELINE * s,
            )?
        };
        *slot.borrow_mut() = Some((scale_q, created.clone()));
        Ok(created)
    }

    fn build_layout(
        &self,
        factory: &IDWriteFactory,
        text: &str,
        primary: bool,
        max_width: f32,
        scale_q: u16,
    ) -> Result<CachedWrapped> {
        let width = (quantize_width(max_width) as f32 * 0.5).max(1.0);
        let s = scale_q as f32 / SCALE_UNITS;
        let line_height = if primary {
            PRIMARY_LINE_HEIGHT * s
        } else {
            SUB_LINE_HEIGHT * s
        };
        let fmt = self.format(factory, primary, scale_q)?;
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let layout = factory.CreateTextLayout(&wide, &fmt, width, 4096.0)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            let overhang = layout.GetOverhangMetrics()?;
            let height = (metrics.height.max(line_height) + overhang.bottom.max(0.0)).ceil();
            layout.SetMaxHeight(height)?;
            Ok(CachedWrapped {
                layout,
                metrics: WrappedMetrics {
                    width: metrics.widthIncludingTrailingWhitespace.min(width),
                    height,
                    lines: metrics.lineCount.max(1),
                },
            })
        }
    }

    pub(super) fn cached_layout(
        &self,
        factory: &IDWriteFactory,
        text: &str,
        primary: bool,
        max_width: f32,
        scale: f32,
        store: bool,
    ) -> Result<CachedWrapped> {
        let width_q = quantize_width(max_width);
        let scale_q = quantize_scale(scale);
        let key = (text.to_string(), primary, width_q, scale_q);
        if let Some(entry) = self.wrapped.borrow().get(&key) {
            return Ok(entry.clone());
        }
        let created = self.build_layout(factory, text, primary, max_width, scale_q)?;
        if store {
            let mut cache = self.wrapped.borrow_mut();
            if cache.len() >= WRAPPED_CACHE_LIMIT {
                cache.clear();
            }
            cache.insert(key, created.clone());
        }
        Ok(created)
    }
}

fn create_wrapped_format(
    factory: &IDWriteFactory,
    size: f32,
    weight: DWRITE_FONT_WEIGHT,
    line_height: f32,
    baseline: f32,
) -> Result<IDWriteTextFormat> {
    unsafe {
        let fmt = factory.CreateTextFormat(
            w!("Microsoft YaHei UI"),
            None,
            weight,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            w!("zh-CN"),
        )?;
        // 常规中英按词与汉字边界折行，超长无空格词紧急断行，杜绝横向裁剪溢出。
        fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
        fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
        fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line_height, baseline)?;
        Ok(fmt)
    }
}

impl Paint {
    /// 测量主歌词或译文在给定宽度下的折行尺寸与行数。
    #[cfg(test)]
    pub(crate) fn measure_lyric_wrapped(
        &self,
        text: &str,
        max_width: f32,
        primary: bool,
    ) -> Result<WrappedMetrics> {
        if text.is_empty() {
            return Ok(WrappedMetrics {
                width: 0.0,
                height: 0.0,
                lines: 0,
            });
        }
        Ok(self
            .lyrics
            .cached_layout(&self.factory, text, primary, max_width, 1.0, true)?
            .metrics)
    }

    /// 复用或重建整首歌词的变高纵向排布；内容与宽度未变时零测量开销直接命中缓存。
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn lyrics_flow<'a>(
        &self,
        column_width: f32,
        show_sub: bool,
        revision: u64,
        rows: impl Iterator<Item = (&'a str, Option<&'a str>, bool)>,
        line_count: usize,
    ) -> Result<Rc<LyricsFlow>> {
        self.lyrics_flow_scaled(column_width, show_sub, revision, 1.0, rows, line_count)
    }

    /// 按宽屏倍率复用或重建整首歌词的变高纵向排布；标准窗口（scale=1.0）与原布局完全一致。
    pub(crate) fn lyrics_flow_scaled<'a>(
        &self,
        column_width: f32,
        show_sub: bool,
        revision: u64,
        scale: f32,
        rows: impl Iterator<Item = (&'a str, Option<&'a str>, bool)>,
        line_count: usize,
    ) -> Result<Rc<LyricsFlow>> {
        let scale = row_scale(scale, false);
        let width_q = quantize_width(column_width);
        let scale_q = quantize_scale(scale);
        let s = scale_q as f32 / SCALE_UNITS;
        // 播放时只检查排版宽度、字号倍率与已交付的歌词版本，避免逐帧遍历整曲文本。
        let signature = (width_q, show_sub, revision, scale_q);
        if let Some(hit) = self
            .lyrics
            .flow
            .borrow()
            .as_ref()
            .filter(|c| c.signature == signature && c.line_count == line_count)
        {
            return Ok(Rc::clone(&hit.flow));
        }
        let store_layouts = line_count <= WRAPPED_CACHE_LIMIT / 2;
        let mut heights = Vec::with_capacity(line_count);
        let text_w = row_text_width(column_width);
        for (line, sub, backing) in rows {
            let scale = row_scale(scale, backing);
            let primary_h = if line.is_empty() {
                PRIMARY_LINE_HEIGHT * s
            } else {
                self.lyrics
                    .cached_layout(&self.factory, line, true, text_w, scale, store_layouts)?
                    .metrics
                    .height
            };
            let sub_h = match sub {
                Some(sub_txt) if !sub_txt.is_empty() => {
                    self.lyrics
                        .cached_layout(&self.factory, sub_txt, false, text_w, scale, store_layouts)?
                        .metrics
                        .height
                }
                _ => 0.0,
            };
            heights.push((primary_h, sub_h));
        }
        let flow = Rc::new(LyricsFlow::from_heights_scaled(heights, scale));
        *self.lyrics.flow.borrow_mut() = Some(CachedFlow {
            signature,
            line_count,
            flow: Rc::clone(&flow),
        });
        Ok(flow)
    }

    /// 绘制支持中英自动折行与光学景深模糊的主歌词行。
    pub(crate) fn faded_scaled(
        &self,
        s: &str,
        r: Rect,
        opacity: f32,
        blur: f32,
        scale: f32,
    ) -> Result<()> {
        if s.is_empty() || r.right <= r.left || r.bottom <= r.top {
            return Ok(());
        }
        let entry = self
            .lyrics
            .cached_layout(&self.factory, s, true, r.right - r.left, scale, true)?;
        self.depth.draw(&entry.layout, r, opacity, blur)
    }

    /// 绘制支持折行与景深模糊的译文/音译副行。
    pub(crate) fn faded_sub_scaled(
        &self,
        s: &str,
        r: Rect,
        opacity: f32,
        blur: f32,
        scale: f32,
    ) -> Result<()> {
        if s.is_empty() || r.right <= r.left || r.bottom <= r.top {
            return Ok(());
        }
        let entry = self
            .lyrics
            .cached_layout(&self.factory, s, false, r.right - r.left, scale, true)?;
        self.depth.draw(&entry.layout, r, opacity, blur)
    }

    /// 绘制当前聚焦行的清晰折行译文/音译，保持与激活主歌词一致的墨色极性。
    pub(crate) fn lyric_sub_sharp_scaled(
        &self,
        s: &str,
        r: Rect,
        col: u32,
        opacity: f32,
        scale: f32,
    ) -> Result<()> {
        if s.is_empty() || r.right <= r.left || r.bottom <= r.top || opacity <= 0.0 {
            return Ok(());
        }
        let entry = self
            .lyrics
            .cached_layout(&self.factory, s, false, r.right - r.left, scale, true)?;
        unsafe {
            self.brush.SetColor(&rgba(col, opacity.clamp(0.0, 1.0)));
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &entry.layout,
                &self.brush,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
        Ok(())
    }

    /// 绘制支持跨折行连续推进的 16 阶逐字羽化主歌词；同色阶合并为极少 COM 调用并自动复原缓存布局。
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn lyrics(&self, s: &str, r: Rect, cursor: f32) -> Result<()> {
        self.lyrics_scaled(s, r, cursor, 1.0)
    }

    pub(crate) fn lyrics_scaled(&self, s: &str, r: Rect, cursor: f32, scale: f32) -> Result<()> {
        if s.is_empty() || r.right <= r.left || r.bottom <= r.top {
            return Ok(());
        }
        let entry = self
            .lyrics
            .cached_layout(&self.factory, s, true, r.right - r.left, scale, true)?;
        let ramp = self.ramp()?;
        let max_shade = ramp.len().saturating_sub(1);
        let (base_shade, runs) = karaoke_runs(s, cursor, max_shade);
        let mut painted_end = 0u32;
        unsafe {
            for run in &runs {
                entry.layout.SetDrawingEffect(
                    &ramp[run.shade],
                    DWRITE_TEXT_RANGE {
                        startPosition: run.start_utf16,
                        length: run.len_utf16,
                    },
                )?;
                painted_end = painted_end.max(run.start_utf16 + run.len_utf16);
            }
            self.dc.DrawTextLayout(
                Vector2 {
                    X: r.left,
                    Y: r.top,
                },
                &entry.layout,
                &ramp[base_shade],
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            if painted_end > 0 {
                entry.layout.SetDrawingEffect(
                    None,
                    DWRITE_TEXT_RANGE {
                        startPosition: 0,
                        length: painted_end,
                    },
                )?;
            }
        }
        Ok(())
    }

    /// 压入与 WPF ScrollViewer.OpacityMask 一致的视口上下羽化遮罩层（0..14% 淡入，82%..100% 淡出）。
    pub(crate) fn push_lyrics_mask(&self, r: Rect) -> Result<bool> {
        if r.right <= r.left || r.bottom <= r.top {
            return Ok(false);
        }
        let stops_data =
            [(0.0, 0.0), (0.14, 1.0), (0.82, 1.0), (1.0, 0.0)].map(|(position, alpha)| {
                D2D1_GRADIENT_STOP {
                    position,
                    color: rgba(0xffffff, alpha),
                }
            });
        unsafe {
            let rt: &ID2D1RenderTarget = &self.dc;
            let stops = rt.CreateGradientStopCollection(
                &stops_data,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush: ID2D1Brush = self
                .dc
                .CreateLinearGradientBrush(
                    &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                        startPoint: Vector2 {
                            X: r.left,
                            Y: r.top,
                        },
                        endPoint: Vector2 {
                            X: r.left,
                            Y: r.bottom,
                        },
                    },
                    None,
                    &stops,
                )?
                .cast()?;
            let mut params = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r,
                opacity: 1.0,
                opacityBrush: ManuallyDrop::new(Some(brush)),
                maskTransform: Matrix3x2::identity(),
                ..Default::default()
            };
            self.dc.PushLayer(&params, None);
            // PushLayer 已持有画刷引用，释放本次参数结构体持有的引用计数。
            ManuallyDrop::drop(&mut params.opacityBrush);
        }
        Ok(true)
    }

    #[cfg(test)]
    pub(crate) fn wrapped_cache_len(&self) -> usize {
        self.lyrics.wrapped.borrow().len()
    }
}
