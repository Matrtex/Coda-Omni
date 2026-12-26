// 逐字歌词 DirectWrite 真实字形边界测算与主舞台平滑扫光渲染（供主舞台与桌面歌词共用）。
use super::{rgba, Paint, Rect};
use windows::{
    core::Result,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
    },
};
use windows_numerics::Vector2;

/// 利用 DirectWrite 真实字形命中盒计算当前音节的 `(line_top, line_bottom, sweep_x)` 像素位置，供主舞台与桌面歌词共用。
pub(crate) fn verbatim_sweep_band(
    layout: &IDWriteTextLayout,
    span: crate::media::VerbatimSpan,
) -> Option<(f32, f32, f32)> {
    unsafe {
        if span.utf16_len > 0 {
            let mut stack = [DWRITE_HIT_TEST_METRICS::default(); 8];
            let mut count = 0u32;
            let boxes: Vec<DWRITE_HIT_TEST_METRICS> = match layout.HitTestTextRange(
                span.utf16_start,
                span.utf16_len,
                0.0,
                0.0,
                Some(&mut stack),
                &mut count,
            ) {
                Ok(()) => stack[..(count as usize).min(stack.len())].to_vec(),
                Err(_) if count > 0 => {
                    let mut heap = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
                    let mut actual = 0u32;
                    layout
                        .HitTestTextRange(
                            span.utf16_start,
                            span.utf16_len,
                            0.0,
                            0.0,
                            Some(&mut heap),
                            &mut actual,
                        )
                        .ok()?;
                    heap.truncate(actual as usize);
                    heap
                }
                Err(_) => return None,
            };
            let total_w: f32 = boxes.iter().map(|b| b.width.max(0.0)).sum();
            let first = boxes.first()?;
            if total_w <= 0.001 {
                return Some((first.top, first.top + first.height.max(1.0), first.left));
            }
            let mut target = total_w * span.frac.clamp(0.0, 1.0);
            for b in &boxes {
                let bw = b.width.max(0.0);
                if target <= bw || std::ptr::eq(b, boxes.last()?) {
                    return Some((b.top, b.top + b.height.max(1.0), b.left + target.min(bw)));
                }
                target -= bw;
            }
            return Some((first.top, first.top + first.height.max(1.0), first.left));
        }
        if span.utf16_start == 0 {
            return None;
        }
        let mut px = 0.0f32;
        let mut py = 0.0f32;
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        layout
            .HitTestTextPosition(span.utf16_start - 1, true, &mut px, &mut py, &mut m)
            .ok()?;
        Some((m.top, m.top + m.height.max(1.0), px))
    }
}

impl Paint {
    /// 基于 DirectWrite 精确字形度量渲染逐字歌词扫光，确保宽汉字与窄空格/英文字母像素级对齐。
    pub(crate) fn lyrics_verbatim_scaled(
        &self,
        s: &str,
        r: Rect,
        span: crate::media::VerbatimSpan,
        scale: f32,
    ) -> Result<()> {
        if s.is_empty() || r.right <= r.left || r.bottom <= r.top {
            return Ok(());
        }
        let entry = self
            .lyrics
            .cached_layout(&self.factory, s, true, r.right - r.left, scale, true)?;
        let ramp = self.ramp()?;
        let max_shade = ramp.len().saturating_sub(1);
        let origin = Vector2 { X: r.left, Y: r.top };
        if span.completed {
            unsafe {
                self.dc.DrawTextLayout(
                    origin,
                    &entry.layout,
                    &ramp[max_shade],
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            return Ok(());
        }
        let Some((band_top, band_bottom, sweep_x)) = verbatim_sweep_band(&entry.layout, span)
        else {
            unsafe {
                self.dc.DrawTextLayout(
                    origin,
                    &entry.layout,
                    &ramp[0],
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
            }
            return Ok(());
        };
        let w = r.right - r.left;
        let feather = 5.5 * scale.clamp(1.0, 1.35);
        unsafe {
            self.dc.DrawTextLayout(
                origin,
                &entry.layout,
                &ramp[0],
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
            if band_top > 0.5 {
                let above = Rect {
                    left: r.left - 4.0,
                    top: r.top - 4.0,
                    right: r.right + 4.0,
                    bottom: r.top + band_top,
                };
                self.dc
                    .PushAxisAlignedClip(&above, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                self.dc.DrawTextLayout(
                    origin,
                    &entry.layout,
                    &ramp[max_shade],
                    D2D1_DRAW_TEXT_OPTIONS_NONE,
                );
                self.dc.PopAxisAlignedClip();
            }
            let lit_col = ramp[max_shade].GetColor();
            let transparent_lit = D2D1_COLOR_F { a: 0.0, ..lit_col };
            let stops_data = [
                D2D1_GRADIENT_STOP {
                    position: 0.0,
                    color: lit_col,
                },
                D2D1_GRADIENT_STOP {
                    position: 1.0,
                    color: transparent_lit,
                },
            ];
            let rt: &ID2D1RenderTarget = &self.dc;
            let stops = rt.CreateGradientStopCollection(
                &stops_data,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let grad = self.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: r.left + (sweep_x - feather).max(-w),
                        Y: r.top + band_top,
                    },
                    endPoint: Vector2 {
                        X: r.left + sweep_x + feather,
                        Y: r.top + band_top,
                    },
                },
                None,
                &stops,
            )?;
            let band = Rect {
                left: r.left - 4.0,
                top: r.top + band_top - 1.0,
                right: r.right + 4.0,
                bottom: r.top + band_bottom + 2.0,
            };
            self.dc
                .PushAxisAlignedClip(&band, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            self.dc
                .DrawTextLayout(origin, &entry.layout, &grad, D2D1_DRAW_TEXT_OPTIONS_NONE);
            self.dc.PopAxisAlignedClip();
        }
        let _ = rgba;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::VerbatimSpan;
    use windows::core::w;

    #[test]
    fn directwrite_verbatim_sweep_maps_wide_cjk_and_narrow_latin_spaces_by_exact_glyph_width()
    -> Result<()> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let fmt = factory.CreateTextFormat(
                w!("Microsoft YaHei UI"),
                None,
                DWRITE_FONT_WEIGHT_BOLD,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                30.0,
                w!("zh-CN"),
            )?;
            // 1. “早到的u”：3 个宽汉字 + 1 个窄字母 u，唱完“的”(utf16 2, frac 1.0) 后像素占比必须大于 0.75（均匀字数比）。
            let text1 = "早到的u";
            let wide1: Vec<u16> = text1.encode_utf16().collect();
            let layout1 = factory.CreateTextLayout(&wide1, &fmt, 600.0, 60.0)?;
            let mut m1 = DWRITE_TEXT_METRICS::default();
            layout1.GetMetrics(&mut m1)?;
            let (_, _, end_of_de) = verbatim_sweep_band(
                &layout1,
                VerbatimSpan {
                    utf16_start: 2,
                    utf16_len: 1,
                    frac: 1.0,
                    completed: false,
                },
            )
            .unwrap();
            let (_, _, end_of_u) = verbatim_sweep_band(
                &layout1,
                VerbatimSpan {
                    utf16_start: 3,
                    utf16_len: 1,
                    frac: 1.0,
                    completed: false,
                },
            )
            .unwrap();
            let ratio_de = end_of_de / end_of_u;
            assert!(
                ratio_de > 0.78 && ratio_de < 0.92,
                "3 个宽汉字相对末字母 u 的真实像素比应显著高于 0.75，实际={ratio_de}"
            );

            // 2. “沦为 说拜拜”：窄空格宽度必须显著小于单个汉字宽度。
            let text2 = "沦为 说拜拜";
            let wide2: Vec<u16> = text2.encode_utf16().collect();
            let layout2 = factory.CreateTextLayout(&wide2, &fmt, 600.0, 60.0)?;
            let (_, _, after_lun) = verbatim_sweep_band(
                &layout2,
                VerbatimSpan {
                    utf16_start: 0,
                    utf16_len: 1,
                    frac: 1.0,
                    completed: false,
                },
            )
            .unwrap();
            let (_, _, before_space) = verbatim_sweep_band(
                &layout2,
                VerbatimSpan {
                    utf16_start: 2,
                    utf16_len: 1,
                    frac: 0.0,
                    completed: false,
                },
            )
            .unwrap();
            let (_, _, after_space) = verbatim_sweep_band(
                &layout2,
                VerbatimSpan {
                    utf16_start: 2,
                    utf16_len: 1,
                    frac: 1.0,
                    completed: false,
                },
            )
            .unwrap();
            let cjk_w = after_lun;
            let space_w = after_space - before_space;
            assert!(
                space_w > 0.0 && space_w < cjk_w * 0.55,
                "空格像素宽应远小于汉字宽: space={space_w}, cjk={cjk_w}"
            );
            Ok(())
        }
    }
}
