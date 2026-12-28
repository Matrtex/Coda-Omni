// 左侧鱼眼桌面歌词的智能分词与最大显示宽度断行算法（字素簇安全、英文不拆词、中文避拆短语与标点）。

use super::lexicon::{
    grapheme_display_width, is_cjk, is_close_punct, is_common_cjk_phrase, is_open_punct,
    is_trailing_particle, is_word_core, is_word_joiner,
};
use unicode_segmentation::UnicodeSegmentation;

pub use super::lexicon::display_width;

/// 左侧鱼眼模式单行严格最大视觉宽度（汉字/全角=2.0、拉丁=1.0、空格=0.65，18.0 对应约 9 个汉字或 16~18 个英文字符）。
#[cfg(test)]
pub const MAX_DISPLAY_UNITS: f32 = 18.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TokenKind {
    Word,
    Cjk,
    Space,
    OpenPunct,
    ClosePunct,
    Other,
}

#[derive(Clone, Debug)]
struct Token {
    byte_start: usize,
    byte_end: usize,
    utf16_start: u32,
    utf16_end: u32,
    width: f32,
    kind: TokenKind,
}

#[derive(Clone, Copy)]
struct GraphemeUnit<'a> {
    byte_start: usize,
    byte_end: usize,
    utf16_start: u32,
    utf16_end: u32,
    text: &'a str,
    width: f32,
}

/// 智能断行后的文本片段，保留相对原始歌词行的精确 UTF-16 区间。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextPiece {
    pub text: String,
    pub utf16_start: u32,
    pub utf16_end: u32,
}

fn normalize_newlines(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\n' | '\r' | '\u{0085}' | '\u{2028}' | '\u{2029}' => ' ',
            _ => c,
        })
        .collect()
}

fn collect_graphemes(clean: &str) -> Vec<GraphemeUnit<'_>> {
    let mut out = Vec::new();
    let mut u16_pos = 0u32;
    for (byte_start, text) in clean.grapheme_indices(true) {
        let byte_end = byte_start + text.len();
        let u16_len = text.encode_utf16().count() as u32;
        let utf16_end = u16_pos + u16_len;
        out.push(GraphemeUnit {
            byte_start,
            byte_end,
            utf16_start: u16_pos,
            utf16_end,
            text,
            width: grapheme_display_width(text),
        });
        u16_pos = utf16_end;
    }
    out
}

fn is_space_grapheme(g: &str) -> bool {
    !g.is_empty() && g.chars().all(char::is_whitespace)
}

fn is_word_core_grapheme(g: &str) -> bool {
    g.chars().next().is_some_and(is_word_core)
}

fn is_word_joiner_grapheme(g: &str) -> bool {
    let mut it = g.chars();
    matches!((it.next(), it.next()), (Some(c), None) if is_word_joiner(c))
}

fn is_cjk_grapheme(g: &str) -> bool {
    g.chars().next().is_some_and(is_cjk)
}

fn is_open_punct_grapheme(g: &str) -> bool {
    let mut it = g.chars();
    matches!((it.next(), it.next()), (Some(c), None) if is_open_punct(c))
}

fn is_close_punct_grapheme(g: &str) -> bool {
    let mut it = g.chars();
    matches!((it.next(), it.next()), (Some(c), None) if is_close_punct(c))
}

fn tokenize(clean: &str, max_units: f32) -> Vec<Token> {
    let units = collect_graphemes(clean);
    let mut tokens = Vec::with_capacity(units.len());
    let mut i = 0;
    while i < units.len() {
        let u = units[i];
        if is_space_grapheme(u.text) {
            let mut j = i + 1;
            let mut w = u.width;
            while j < units.len() && is_space_grapheme(units[j].text) {
                w += units[j].width;
                j += 1;
            }
            tokens.push(Token {
                byte_start: u.byte_start,
                byte_end: units[j - 1].byte_end,
                utf16_start: u.utf16_start,
                utf16_end: units[j - 1].utf16_end,
                width: w,
                kind: TokenKind::Space,
            });
            i = j;
            continue;
        }
        if is_word_core_grapheme(u.text) {
            let mut j = i + 1;
            while j < units.len() {
                let g = units[j].text;
                if is_word_core_grapheme(g) {
                    j += 1;
                } else if is_word_joiner_grapheme(g) {
                    let next_core = units.get(j + 1).is_some_and(|n| is_word_core_grapheme(n.text));
                    let trailing_apos = matches!(g, "'" | "’")
                        && units.get(j + 1).is_none_or(|n| is_space_grapheme(n.text));
                    if next_core || trailing_apos {
                        j += 1;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            push_word_tokens(&mut tokens, &units[i..j], max_units);
            i = j;
            continue;
        }
        let kind = if is_open_punct_grapheme(u.text) {
            TokenKind::OpenPunct
        } else if is_close_punct_grapheme(u.text) {
            TokenKind::ClosePunct
        } else if is_cjk_grapheme(u.text) {
            TokenKind::Cjk
        } else {
            TokenKind::Other
        };
        tokens.push(Token {
            byte_start: u.byte_start,
            byte_end: u.byte_end,
            utf16_start: u.utf16_start,
            utf16_end: u.utf16_end,
            width: u.width,
            kind,
        });
        i += 1;
    }
    tokens
}

/// 正常词块保持不可拆原子；仅当单个超长词超过上限时按连字符或字素簇边界切分，绝不拆散组合字符。
fn push_word_tokens(out: &mut Vec<Token>, slice: &[GraphemeUnit<'_>], max_units: f32) {
    let total_w: f32 = slice.iter().map(|g| g.width).sum();
    if total_w <= max_units + 0.001 || slice.len() <= 1 {
        out.push(Token {
            byte_start: slice[0].byte_start,
            byte_end: slice[slice.len() - 1].byte_end,
            utf16_start: slice[0].utf16_start,
            utf16_end: slice[slice.len() - 1].utf16_end,
            width: total_w,
            kind: TokenKind::Word,
        });
        return;
    }
    let mut start = 0;
    while start < slice.len() {
        let mut w = 0.0;
        let mut end = start;
        let mut last_hyphen = None;
        while end < slice.len() {
            let cw = slice[end].width;
            if end > start && w + cw > max_units + 0.001 {
                break;
            }
            w += cw;
            if slice[end].text == "-" && end > start {
                last_hyphen = Some(end + 1);
            }
            end += 1;
        }
        let cut = if end < slice.len() {
            last_hyphen.filter(|&h| h > start && h <= end).unwrap_or(end)
        } else {
            end
        };
        let chunk_w: f32 = slice[start..cut].iter().map(|g| g.width).sum();
        out.push(Token {
            byte_start: slice[start].byte_start,
            byte_end: slice[cut - 1].byte_end,
            utf16_start: slice[start].utf16_start,
            utf16_end: slice[cut - 1].utf16_end,
            width: chunk_w,
            kind: TokenKind::Word,
        });
        start = cut;
    }
}

fn mark_cjk_phrase_interiors(clean: &str, tokens: &[Token]) -> Vec<bool> {
    let mut interior = vec![false; tokens.len() + 1];
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].kind != TokenKind::Cjk {
            i += 1;
            continue;
        }
        let mut matched = 0usize;
        for len in [3usize, 2] {
            if i + len <= tokens.len()
                && tokens[i..i + len].iter().all(|t| t.kind == TokenKind::Cjk)
            {
                let sub = &clean[tokens[i].byte_start..tokens[i + len - 1].byte_end];
                if is_common_cjk_phrase(sub) {
                    matched = len;
                    break;
                }
            }
        }
        if matched >= 2 {
            for cut in (i + 1)..(i + matched) {
                interior[cut] = true;
            }
            i += matched;
        } else {
            i += 1;
        }
    }
    interior
}

fn trimmed_range(tokens: &[Token], mut start: usize, mut end: usize) -> Option<(usize, usize)> {
    while start < end && tokens[start].kind == TokenKind::Space {
        start += 1;
    }
    while end > start && tokens[end - 1].kind == TokenKind::Space {
        end -= 1;
    }
    (start < end).then_some((start, end))
}

fn is_clause_break_punct(clean: &str, token: &Token) -> bool {
    token.kind == TokenKind::ClosePunct
        && clean[token.byte_start..token.byte_end]
            .chars()
            .next()
            .is_some_and(|c| {
                matches!(c, '，' | '。' | '！' | '？' | '；' | '：' | ',' | ';' | '!' | '?')
            })
}

fn break_penalty(
    clean: &str,
    tokens: &[Token],
    phrase_interior: &[bool],
    word_boundaries: &[u32],
    cut: usize,
) -> f32 {
    if cut == 0 || cut >= tokens.len() {
        return 0.0;
    }
    let mut left_idx = cut;
    let mut saw_space = false;
    while left_idx > 0 && tokens[left_idx - 1].kind == TokenKind::Space {
        left_idx -= 1;
        saw_space = true;
    }
    let mut right_idx = cut;
    while right_idx < tokens.len() && tokens[right_idx].kind == TokenKind::Space {
        right_idx += 1;
        saw_space = true;
    }
    if left_idx == 0 || right_idx >= tokens.len() {
        return 0.0;
    }
    let left = &tokens[left_idx - 1];
    let right = &tokens[right_idx];

    if right.kind == TokenKind::ClosePunct || left.kind == TokenKind::OpenPunct {
        return 500.0;
    }
    let mut pen: f32 = if left.kind == TokenKind::ClosePunct {
        0.0
    } else if saw_space {
        1.5
    } else if matches!(
        (left.kind, right.kind),
        (TokenKind::Word, TokenKind::Cjk) | (TokenKind::Cjk, TokenKind::Word)
    ) {
        2.5
    } else if right.kind == TokenKind::Cjk {
        let right_ch = clean[right.byte_start..right.byte_end].chars().next();
        if right_ch.is_some_and(is_trailing_particle) {
            24.0
        } else if phrase_interior[right_idx] {
            42.0
        } else {
            5.0
        }
    } else {
        4.0
    };

    if !word_boundaries.is_empty() {
        if word_boundaries.binary_search(&right.utf16_start).is_ok() {
            pen = (pen - 1.5).max(0.0);
        } else if left.kind == TokenKind::Cjk && right.kind == TokenKind::Cjk {
            pen += 14.0;
        }
    }
    pen
}

/// 将单行歌词按严格最大视觉宽度智能分词断行，保证字素簇完整、英文不拆词、中文尽量不拆短语与标点。
pub fn split_lyric_line(
    text: &str,
    max_units: f32,
    word_utf16_boundaries: &[u32],
) -> Vec<TextPiece> {
    let clean = normalize_newlines(text);
    let max_units = max_units.max(2.0);
    let tokens = tokenize(&clean, max_units);
    let Some((first, last)) = trimmed_range(&tokens, 0, tokens.len()) else {
        return Vec::new();
    };
    let slice = &tokens[first..last];
    let total_w: f32 = slice.iter().map(|t| t.width).sum();
    if total_w <= max_units + 0.001 {
        return vec![TextPiece {
            text: clean[slice[0].byte_start..slice[slice.len() - 1].byte_end].to_owned(),
            utf16_start: slice[0].utf16_start,
            utf16_end: slice[slice.len() - 1].utf16_end,
        }];
    }

    let n = slice.len();
    let mut prefix = vec![0.0f32; n + 1];
    for (i, t) in slice.iter().enumerate() {
        prefix[i + 1] = prefix[i] + t.width;
    }
    let phrase_interior = mark_cjk_phrase_interiors(&clean, slice);
    let mut sorted_bounds = word_utf16_boundaries.to_vec();
    sorted_bounds.sort_unstable();
    sorted_bounds.dedup();

    let min_segs = (total_w / max_units).ceil().max(2.0);
    let ideal_w = (total_w / min_segs).clamp(max_units.min(4.0), max_units);
    const SEG_BASE_COST: f32 = 18.0;
    let mut dp = vec![f32::INFINITY; n + 1];
    let mut prev = vec![0usize; n + 1];
    dp[0] = 0.0;

    for i in 0..n {
        if !dp[i].is_finite() {
            continue;
        }
        let mut s = i;
        while s < n && slice[s].kind == TokenKind::Space {
            s += 1;
        }
        if s >= n {
            continue;
        }
        let mut e = s + 1;
        while e <= n {
            if slice[e - 1].kind == TokenKind::Space {
                e += 1;
                continue;
            }
            let seg_w = prefix[e] - prefix[s];
            if seg_w > max_units + 0.001 {
                break;
            }
            let mut next_i = e;
            while next_i < n && slice[next_i].kind == TokenKind::Space {
                next_i += 1;
            }
            let bp = if next_i < n {
                break_penalty(&clean, slice, &phrase_interior, &sorted_bounds, e)
            } else {
                0.0
            };
            let crosses_clause = (s..e - 1).any(|k| is_clause_break_punct(&clean, &slice[k]));
            let clause_pen = if crosses_clause { 48.0 } else { 0.0 };
            let orphan = if seg_w < 4.0 && max_units >= 6.0 { 26.0 } else { 0.0 };
            let balance = (seg_w - ideal_w).powi(2) * 0.14;
            let cand = dp[i] + SEG_BASE_COST + bp + clause_pen + orphan + balance;
            if cand < dp[next_i] {
                dp[next_i] = cand;
                prev[next_i] = i;
            }
            e += 1;
        }
    }

    if !dp[n].is_finite() {
        return greedy_fallback(&clean, slice, max_units);
    }
    let mut cuts = Vec::new();
    let mut cur = n;
    while cur > 0 {
        cuts.push((prev[cur], cur));
        cur = prev[cur];
    }
    cuts.reverse();
    cuts.into_iter()
        .filter_map(|(a, b)| {
            let (s, e) = trimmed_range(slice, a, b)?;
            Some(TextPiece {
                text: clean[slice[s].byte_start..slice[e - 1].byte_end].to_owned(),
                utf16_start: slice[s].utf16_start,
                utf16_end: slice[e - 1].utf16_end,
            })
        })
        .collect()
}

/// 当估算宽度的片段在真实字体最低字号下仍超宽时，按实测宽度沿字素簇边界保底切分，杜绝尾字省略。
pub fn split_piece_by_measured_width(
    text: &str,
    max_width: f32,
    word_utf16_boundaries: &[u32],
    measure: &mut impl FnMut(&str) -> f32,
) -> Vec<TextPiece> {
    let clean = normalize_newlines(text);
    let initial_w = measure(&clean);
    if initial_w <= max_width + 0.001 {
        let end_u16 = clean.encode_utf16().count() as u32;
        return vec![TextPiece {
            text: clean,
            utf16_start: 0,
            utf16_end: end_u16,
        }];
    }
    let units = collect_graphemes(&clean);
    if units.len() <= 1 {
        let end_u16 = clean.encode_utf16().count() as u32;
        return vec![TextPiece {
            text: clean,
            utf16_start: 0,
            utf16_end: end_u16,
        }];
    }

    // 优先复用智能分词，按实测超宽比例收紧上限，保留英文词与中文短语完整性。
    let cur_units = display_width(&clean);
    let mut cap = (cur_units * (max_width / initial_w).clamp(0.15, 0.92) * 0.94).max(2.0);
    for _ in 0..4 {
        let pieces = split_lyric_line(&clean, cap, word_utf16_boundaries);
        if pieces.len() > 1 && pieces.iter().all(|p| measure(&p.text) <= max_width + 0.001) {
            return pieces;
        }
        let worst = pieces
            .iter()
            .map(|p| measure(&p.text))
            .fold(0.0f32, f32::max);
        if worst <= max_width + 0.001 && !pieces.is_empty() {
            return pieces;
        }
        cap = (cap * (max_width / worst.max(max_width + 1.0)).clamp(0.45, 0.85)).max(2.0);
    }

    // 极端窄屏或超长无空格宽字符：按字素簇贪心二分实测切分，绝不拆开组合字符/ZWJ。
    let mut out = Vec::new();
    let mut i = 0;
    while i < units.len() {
        while i < units.len() && is_space_grapheme(units[i].text) {
            i += 1;
        }
        if i >= units.len() {
            break;
        }
        let mut lo = i + 1;
        let mut hi = units.len();
        let mut best = i + 1;
        while lo <= hi {
            let mid = (lo + hi) / 2;
            let sub = &clean[units[i].byte_start..units[mid - 1].byte_end];
            if measure(sub) <= max_width + 0.001 {
                best = mid;
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        let mut e = best;
        while e > i + 1 && is_space_grapheme(units[e - 1].text) {
            e -= 1;
        }
        out.push(TextPiece {
            text: clean[units[i].byte_start..units[e - 1].byte_end].to_owned(),
            utf16_start: units[i].utf16_start,
            utf16_end: units[e - 1].utf16_end,
        });
        i = best;
    }
    out
}

fn greedy_fallback(clean: &str, slice: &[Token], max_units: f32) -> Vec<TextPiece> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < slice.len() {
        while i < slice.len() && slice[i].kind == TokenKind::Space {
            i += 1;
        }
        if i >= slice.len() {
            break;
        }
        let mut w = 0.0;
        let mut j = i;
        while j < slice.len() {
            if j > i && w + slice[j].width > max_units + 0.001 {
                break;
            }
            w += slice[j].width;
            j += 1;
        }
        if let Some((s, e)) = trimmed_range(slice, i, j) {
            out.push(TextPiece {
                text: clean[slice[s].byte_start..slice[e - 1].byte_end].to_owned(),
                utf16_start: slice[s].utf16_start,
                utf16_end: slice[e - 1].utf16_end,
            });
        }
        i = j;
    }
    out
}
