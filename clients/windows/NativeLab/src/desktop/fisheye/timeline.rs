// 左侧鱼眼队列的时间轴构建、逐字音节切分重映射、实测超宽二次断行与激活片段定位。

use super::{
    lexicon::{is_cjk, is_close_punct, is_open_punct},
    segment::{split_lyric_line, split_piece_by_measured_width, TextPiece},
};
use crate::media::{LyricWord, VerbatimSpan};
use unicode_segmentation::UnicodeSegmentation;

/// 片段内重映射后的逐字音节时间窗。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordSlice {
    pub begin: f64,
    pub end: f64,
    pub utf16_start: u32,
    pub utf16_len: u32,
}

/// 左侧鱼眼队列中的单条逻辑展示行。
#[derive(Clone, Debug, PartialEq)]
pub struct Segment {
    pub source_line: usize,
    pub text: String,
    pub translation: String,
    pub begin: f64,
    pub end: f64,
    pub words: Vec<WordSlice>,
}

impl Segment {
    /// 返回片段在指定时刻的精确逐字跨度；纯行级歌词返回 `None`。
    pub fn verbatim_span(&self, seconds: f64) -> Option<VerbatimSpan> {
        if self.words.is_empty() || !seconds.is_finite() {
            return None;
        }
        for w in &self.words {
            if seconds <= w.begin {
                return Some(VerbatimSpan {
                    utf16_start: w.utf16_start,
                    utf16_len: 0,
                    frac: 0.0,
                    completed: false,
                });
            }
            if seconds < w.end {
                let dur = (w.end - w.begin).max(0.001);
                let frac = ((seconds - w.begin) / dur).clamp(0.0, 1.0) as f32;
                return Some(VerbatimSpan {
                    utf16_start: w.utf16_start,
                    utf16_len: w.utf16_len,
                    frac,
                    completed: false,
                });
            }
        }
        let last = self.words.last()?;
        Some(VerbatimSpan {
            utf16_start: last.utf16_start.saturating_add(last.utf16_len),
            utf16_len: 0,
            frac: 1.0,
            completed: true,
        })
    }

    /// 返回纯行级或逐字片段在指定时刻的 0..=1 进度；纯行级使用 sung_cursor 恢复平滑覆盖推进。
    pub fn fallback_progress(&self, seconds: f64) -> f32 {
        if !seconds.is_finite() || seconds < self.begin {
            return 0.0;
        }
        if self.words.is_empty() {
            let duration = if self.end.is_finite() && self.end > self.begin {
                (self.end - self.begin) as f32
            } else {
                4.2
            };
            let count = self.text.graphemes(true).count().max(1);
            let elapsed = (seconds - self.begin).max(0.0) as f32;
            return (crate::motion::sung_cursor(count, elapsed, duration) / count as f32)
                .clamp(0.0, 1.0);
        }
        let total = self.text.encode_utf16().count().max(1) as f32;
        for w in &self.words {
            if seconds <= w.begin {
                return (w.utf16_start as f32 / total).clamp(0.0, 1.0);
            }
            if seconds < w.end {
                let dur = (w.end - w.begin).max(0.001);
                let frac = ((seconds - w.begin) / dur).clamp(0.0, 1.0) as f32;
                return ((w.utf16_start as f32 + w.utf16_len as f32 * frac) / total)
                    .clamp(0.0, 1.0);
            }
        }
        1.0
    }
}

fn spoken_weight(text: &str) -> f64 {
    let mut w: f64 = 0.0;
    for ch in text.chars() {
        if ch.is_whitespace() || is_open_punct(ch) || is_close_punct(ch) {
            continue;
        }
        w += if is_cjk(ch) { 1.0 } else { 0.45 };
    }
    w.max(1.0)
}

fn distinct_translation(main: &str, aux: &str) -> String {
    let aux = aux.trim();
    let norm = |c: char| (!c.is_whitespace()).then(|| c.to_ascii_lowercase());
    if aux.is_empty() || main.chars().filter_map(norm).eq(aux.chars().filter_map(norm)) {
        String::new()
    } else {
        aux.to_owned()
    }
}

fn utf16_range_all_whitespace(text: &str, start: u32, end: u32) -> bool {
    if end <= start {
        return true;
    }
    let mut pos = 0u32;
    for ch in text.chars() {
        let next = pos + ch.len_utf16() as u32;
        if next > start && pos < end && !ch.is_whitespace() {
            return false;
        }
        pos = next;
    }
    true
}

fn push_pieces_with_timing(
    out: &mut Vec<Segment>,
    source_line: usize,
    raw_text: &str,
    translation: String,
    begin: f64,
    line_end: f64,
    words: &[WordSlice],
    pieces: Vec<TextPiece>,
) {
    if !words.is_empty() {
        let mut cursor_time = begin;
        for (pi, piece) in pieces.iter().enumerate() {
            let mut sliced = Vec::new();
            for w in words {
                let w_end_u16 = w.utf16_start.saturating_add(w.utf16_len);
                let ov_start = w.utf16_start.max(piece.utf16_start);
                let ov_end = w_end_u16.min(piece.utf16_end);
                if ov_end <= ov_start {
                    continue;
                }
                let total_len = w.utf16_len.max(1) as f64;
                // 断行时剥离词尾/词首纯空格不应压缩该音节本身的演唱时长。
                let f0 = if utf16_range_all_whitespace(raw_text, w.utf16_start, ov_start) {
                    0.0
                } else {
                    (ov_start - w.utf16_start) as f64 / total_len
                };
                let f1 = if utf16_range_all_whitespace(raw_text, ov_end, w_end_u16) {
                    1.0
                } else {
                    (ov_end - w.utf16_start) as f64 / total_len
                };
                let dur = (w.end - w.begin).max(0.001);
                sliced.push(WordSlice {
                    begin: w.begin + dur * f0,
                    end: (w.begin + dur * f1).max(w.begin + dur * f0 + 0.001),
                    utf16_start: ov_start - piece.utf16_start,
                    utf16_len: ov_end - ov_start,
                });
            }
            let seg_begin = if pi == 0 {
                begin
            } else {
                sliced
                    .first()
                    .map_or(cursor_time, |w| w.begin.max(cursor_time))
            };
            let seg_end = sliced
                .last()
                .map_or(line_end.max(seg_begin + 0.05), |w| w.end.max(seg_begin + 0.05));
            cursor_time = seg_end;
            out.push(Segment {
                source_line,
                text: piece.text.clone(),
                translation: translation.clone(),
                begin: seg_begin,
                end: seg_end,
                words: sliced,
            });
        }
    } else if pieces.len() == 1 {
        out.push(Segment {
            source_line,
            text: pieces[0].text.clone(),
            translation,
            begin,
            end: line_end,
            words: Vec::new(),
        });
    } else {
        let weights: Vec<f64> = pieces.iter().map(|p| spoken_weight(&p.text)).collect();
        let total_w: f64 = weights.iter().sum::<f64>().max(1.0);
        let dur = (line_end - begin).max(0.1);
        let mut acc = 0.0;
        for (piece, weight) in pieces.into_iter().zip(weights) {
            let seg_begin = begin + dur * (acc / total_w);
            acc += weight;
            let seg_end = begin + dur * (acc / total_w);
            out.push(Segment {
                source_line,
                text: piece.text,
                translation: translation.clone(),
                begin: seg_begin,
                end: seg_end.max(seg_begin + 0.02),
                words: Vec::new(),
            });
        }
    }
}

/// 将整首歌词时间轴切分为适合左侧鱼眼展示的短片段队列，继承逐字音节或按语速权重合理分配时间。
pub fn build_segments<'a>(
    lines: &[(f64, String)],
    ends: &[f64],
    translations: &[String],
    line_words: impl Fn(usize) -> &'a [LyricWord],
    backing: &[usize],
    show_translation: bool,
    max_units: f32,
) -> Vec<Segment> {
    let has_main = (0..lines.len()).any(|i| backing.binary_search(&i).is_err());
    let mut segments = Vec::with_capacity(lines.len() * 2);

    for (i, (begin, text)) in lines.iter().enumerate() {
        if has_main && backing.binary_search(&i).is_ok() {
            continue;
        }
        let words: Vec<WordSlice> = line_words(i)
            .iter()
            .map(|w| WordSlice {
                begin: w.begin,
                end: w.end,
                utf16_start: w.utf16_start,
                utf16_len: w.utf16_len,
            })
            .collect();
        let boundaries: Vec<u32> = words
            .iter()
            .filter(|w| w.utf16_len > 1)
            .map(|w| w.utf16_start)
            .collect();
        let pieces = split_lyric_line(text, max_units, &boundaries);
        if pieces.is_empty() {
            continue;
        }
        let next_begin = (i + 1..lines.len())
            .find(|j| !has_main || backing.binary_search(j).is_err())
            .map(|j| lines[j].0)
            .filter(|&nb| nb > *begin + 0.05);
        let explicit_end = ends.get(i).copied().filter(|&e| e > *begin + 0.05);
        let line_end = explicit_end.or(next_begin).unwrap_or(*begin + 4.0);
        let translation = if show_translation {
            translations
                .get(i)
                .map(|t| distinct_translation(text, t))
                .unwrap_or_default()
        } else {
            String::new()
        };
        push_pieces_with_timing(
            &mut segments,
            i,
            text,
            translation,
            *begin,
            line_end,
            &words,
            pieces,
        );
    }
    segments
}

/// 当估算断行后的片段在最低字号（18 DIP）下实际测量仍超过列宽时，按实测宽度继续断行并保持时间轴与逐字扫光完整。
pub fn refine_segments_by_width(
    segments: Vec<Segment>,
    max_width: f32,
    mut measure: impl FnMut(&str) -> f32,
) -> Vec<Segment> {
    if !max_width.is_finite() || max_width <= 1.0 {
        return segments;
    }
    let mut out = Vec::with_capacity(segments.len());
    for seg in segments {
        if measure(&seg.text) <= max_width + 0.001 {
            out.push(seg);
            continue;
        }
        let boundaries: Vec<u32> = seg
            .words
            .iter()
            .filter(|w| w.utf16_len > 1)
            .map(|w| w.utf16_start)
            .collect();
        let pieces = split_piece_by_measured_width(&seg.text, max_width, &boundaries, &mut measure);
        if pieces.len() <= 1 {
            out.push(seg);
            continue;
        }
        push_pieces_with_timing(
            &mut out,
            seg.source_line,
            &seg.text,
            seg.translation,
            seg.begin,
            seg.end,
            &seg.words,
            pieces,
        );
    }
    out
}

/// 根据当前播放时刻定位激活的鱼眼片段索引。
pub fn active_segment_index(segments: &[Segment], seconds: f64) -> Option<usize> {
    if segments.is_empty() {
        return None;
    }
    if !seconds.is_finite() {
        return Some(0);
    }
    let idx = segments.partition_point(|s| s.begin <= seconds);
    Some(idx.saturating_sub(1))
}
