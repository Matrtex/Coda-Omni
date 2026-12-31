// DirectWrite 文本格式与布局缓存，按版面实测溢出决定硬件剪刀裁剪，避免 D2D 浮点裁剪退化。
use super::{Font, Rect};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
};
use windows::{
    core::{w, Result},
    Win32::Graphics::DirectWrite::*,
};

const LAYOUT_CACHE_LIMIT: usize = 2048;

#[test]
fn detail_title_centers_and_trims_after_two_lines() -> Result<()> {
    let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    let cache = TextCache::new(factory);
    for (title, rows) in [
        ("星河", 1),
        (
            "落日之前的海边散步（城市现场录音特别版及更多未公开曲目）",
            2,
        ),
        (
            "Extended edition (Includes unreleased live recordings and alternate mixes)",
            2,
        ),
    ] {
        let r = super::rect(0., 0., 220., 65.);
        let layout = cache.layout(title, Font::DetailTitle, 23., r)?.layout;
        let mut lines = [DWRITE_LINE_METRICS::default(); 16];
        let mut count = 0;
        unsafe {
            assert_eq!(layout.GetTextAlignment(), DWRITE_TEXT_ALIGNMENT_CENTER);
            layout.GetLineMetrics(Some(&mut lines), &mut count)?;
        }
        // DirectWrite 也返回省略号之后的逻辑行，这些行的可见高度为零。
        let lines = &lines[..count as usize];
        assert_eq!(lines.iter().filter(|line| line.height > 0.).count(), rows);
        assert!(!lines[0].isTrimmed.as_bool());
        assert_eq!(lines[rows - 1].isTrimmed.as_bool(), rows == 2);
    }
    Ok(())
}

type LayoutKey = (String, Font, u32, u32, u32);
type FormatKey = (bool, Font, u32);

#[derive(Clone)]
pub(super) struct CachedLayout {
    pub(super) layout: IDWriteTextLayout,
    pub(super) needs_clip: bool,
}

pub(super) struct TextCache {
    factory: IDWriteFactory,
    formats: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
    layouts: RefCell<HashMap<LayoutKey, CachedLayout>>,
    order: RefCell<VecDeque<LayoutKey>>,
}

impl TextCache {
    pub(super) fn new(factory: IDWriteFactory) -> Self {
        Self {
            factory,
            formats: RefCell::default(),
            layouts: RefCell::default(),
            order: RefCell::default(),
        }
    }

    fn format(&self, ascii: bool, font: Font, size: f32) -> Result<IDWriteTextFormat> {
        let key = (ascii, font, size.to_bits());
        if let Some(fmt) = self.formats.borrow().get(&key) {
            return Ok(fmt.clone());
        }
        unsafe {
            let family = if font == Font::Icon {
                w!("Segoe MDL2 Assets")
            } else if font == Font::Mono {
                w!("Cascadia Mono")
            } else if ascii {
                w!("Segoe UI Variable Text")
            } else {
                w!("Microsoft YaHei UI")
            };
            let weight = if matches!(font, Font::DetailTitle | Font::Semi) {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else if matches!(font, Font::Bold | Font::CenterBold | Font::CardTitle) {
                DWRITE_FONT_WEIGHT_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            };
            let fmt = self.factory.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-CN"),
            )?;
            fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if matches!(
                font,
                Font::Text | Font::Bold | Font::Semi | Font::Mono | Font::Center | Font::CenterBold
            ) {
                fmt.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &self.factory.CreateEllipsisTrimmingSign(&fmt)?,
                )?;
            }
            if matches!(font, Font::CardTitle | Font::DetailTitle) {
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
                if font == Font::DetailTitle {
                    fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                    fmt.SetLineSpacing(
                        DWRITE_LINE_SPACING_METHOD_UNIFORM,
                        size * 1.4,
                        size * 1.05,
                    )?;
                } else {
                    fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
                    fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 17., 13.)?;
                }
                fmt.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &self.factory.CreateEllipsisTrimmingSign(&fmt)?,
                )?;
            }
            if font == Font::Paragraph {
                fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
                fmt.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, 20., 15.)?;
            }
            if matches!(
                font,
                Font::Icon | Font::Center | Font::CenterBold | Font::Paragraph
            ) {
                fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            self.formats.borrow_mut().insert(key, fmt.clone());
            Ok(fmt)
        }
    }

    pub(super) fn layout(&self, s: &str, font: Font, size: f32, r: Rect) -> Result<CachedLayout> {
        let width = (r.right - r.left).max(1.);
        let height = (r.bottom - r.top).max(1.);
        let key = (
            s.to_string(),
            font,
            size.to_bits(),
            width.to_bits(),
            height.to_bits(),
        );
        if let Some(v) = self.layouts.borrow().get(&key) {
            return Ok(v.clone());
        }
        let fmt = self.format(s.is_ascii(), font, size)?;
        unsafe {
            let text: Vec<_> = s.encode_utf16().collect();
            let v = self.factory.CreateTextLayout(&text, &fmt, width, height)?;
            let mut metrics = DWRITE_TEXT_METRICS::default();
            let needs_clip = if v.GetMetrics(&mut metrics).is_ok() {
                let multi = matches!(font, Font::CardTitle | Font::Paragraph | Font::DetailTitle);
                metrics.widthIncludingTrailingWhitespace > width + 1.0
                    || (multi && metrics.height > height + 1.0)
            } else {
                false
            };
            let entry = CachedLayout {
                layout: v,
                needs_clip,
            };
            let mut layouts = self.layouts.borrow_mut();
            let mut order = self.order.borrow_mut();
            if order.len() >= LAYOUT_CACHE_LIMIT {
                if let Some(old) = order.pop_front() {
                    layouts.remove(&old);
                }
            }
            order.push_back(key.clone());
            layouts.insert(key, entry.clone());
            Ok(entry)
        }
    }
}
