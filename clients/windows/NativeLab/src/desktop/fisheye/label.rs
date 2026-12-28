// 左侧鱼眼单行 DirectWrite 字形布局与自适应缩字测量辅助。

use windows::{
    core::{w, Result},
    Win32::Graphics::DirectWrite::*,
};

pub(super) struct LeftLabel {
    pub(super) glyphs: IDWriteTextLayout,
    pub(super) width: f32,
    pub(super) height: f32,
}

pub(super) fn create_min_format(factory: &IDWriteFactory, min_size: f32) -> Result<IDWriteTextFormat> {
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

pub(super) fn create_left_label(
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
