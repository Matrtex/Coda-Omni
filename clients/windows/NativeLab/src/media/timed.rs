// 解析已授权的纯文本 YRC、KRC、QRC、LRCX 和增强 LRC 时间标记，支持偏移、单调规整与 KRC 内嵌语言轨。

use super::{Line, MAX_CHARS};
use quick_xml::escape::unescape;
use serde_json::Value;

const MAX_OFFSET_MS: i64 = 600_000;
const MAX_KRC_LANGUAGE_LEN: usize = 512 * 1024;

pub(super) fn timestamp(value: &str) -> Option<f64> {
    let value = value.trim();
    if value.is_empty() || value.len() > 32 {
        return None;
    }
    let t = if let Some(ms) = value.strip_suffix("ms") {
        ms.parse::<f64>().ok()? / 1000.
    } else {
        let mut t = 0.;
        for part in value.strip_suffix('s').unwrap_or(value).split(':') {
            t = t * 60. + part.parse::<f64>().ok()?;
        }
        t
    };
    (0.0..=604_800.).contains(&t).then_some(t)
}

/// 解析 [offset:±ms] 标签（正值提前、负值延后），返回秒数。
pub(super) fn parse_offset_secs(raw: &str) -> f64 {
    for row in raw.lines() {
        let trimmed = row.trim();
        let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
            continue;
        };
        let Some((key, val)) = inner.split_once(':') else {
            continue;
        };
        if key.trim().eq_ignore_ascii_case("offset") {
            if let Ok(ms) = val.trim().parse::<i64>() {
                return ms.clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS) as f64 / 1000.;
            }
        }
    }
    0.
}

pub(super) fn shift_time(t: f64, offset_secs: f64) -> f64 {
    (t - offset_secs).max(0.)
}

pub(super) fn apply_offset(line: &mut Line, offset_secs: f64) {
    if offset_secs == 0. {
        return;
    }
    let dur = (line.end - line.begin).max(0.001);
    line.begin = shift_time(line.begin, offset_secs);
    line.end = shift_time(line.end, offset_secs).max(line.begin + dur.min(0.001));
    for (start, end, _) in &mut line.parts {
        let w_dur = (*end - *start).max(0.001);
        *start = shift_time(*start, offset_secs);
        *end = shift_time(*end, offset_secs).max(*start + w_dur.min(0.001));
    }
    normalize_parts(&mut line.parts);
    if let Some((_, last_end, _)) = line.parts.last() {
        line.end = line.end.max(*last_end);
    }
}

/// 保持字序不变，修正异常倒挂起始时间与重叠结束时间，避免游标卡顿或进度回跳。
pub(super) fn normalize_parts(parts: &mut [(f64, f64, String)]) {
    if parts.is_empty() {
        return;
    }
    parts[0].0 = parts[0].0.max(0.);
    parts[0].1 = parts[0].1.max(parts[0].0 + 0.001);
    for i in 1..parts.len() {
        let (prev_begin, prev_end) = (parts[i - 1].0, parts[i - 1].1);
        let cur_begin = parts[i].0.max(0.);
        if cur_begin < prev_begin {
            parts[i].0 = prev_end;
        } else {
            parts[i].0 = cur_begin;
            if prev_end > cur_begin && cur_begin > prev_begin {
                parts[i - 1].1 = cur_begin;
            }
        }
        parts[i].1 = parts[i].1.max(parts[i].0 + 0.001);
    }
}

/// 判断译文是否与原文实质完全一致（忽略首尾空白、多空格与 ASCII 大小写）。
pub(super) fn is_redundant_translation(main: &str, translation: &str) -> bool {
    let norm = |s: &str| {
        s.split(|c: char| c.is_whitespace() || c == '\u{3000}' || c == '\u{00a0}')
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    let m = norm(main);
    !m.is_empty() && m == norm(translation)
}

/// 解包 QQ 音乐原始 QRC XML 外壳中的 LyricContent 属性。
pub(super) fn unwrap_qrc_xml(raw: &str) -> Option<String> {
    let pos = raw.find("LyricContent=")?;
    let rest = &raw[pos + "LyricContent=".len()..];
    let quote = rest.bytes().next()?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let body = &rest[1..];
    let end = body.bytes().position(|b| b == quote)?;
    let inner = &body[..end];
    Some(unescape(inner).map_or_else(|_| inner.to_owned(), |s| s.into_owned()))
}

fn decode_base64_utf8(input: &str) -> Option<String> {
    if input.len() > MAX_KRC_LANGUAGE_LEN {
        return None;
    }
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        if b.is_ascii_whitespace() {
            continue;
        }
        if b == b'=' {
            break;
        }
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buf = (buf << 6) | val as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    String::from_utf8(out).ok()
}

/// 提取 KRC 头部 [language:<base64>] 内嵌翻译（type=1）与音译（type=0）。
pub(super) fn extract_krc_language(raw: &str) -> Option<(Vec<String>, Vec<String>)> {
    let encoded = raw.lines().find_map(|row| {
        let trimmed = row.trim();
        let inner = trimmed.strip_prefix('[')?.strip_suffix(']')?;
        let (key, val) = inner.split_once(':')?;
        key.trim().eq_ignore_ascii_case("language").then_some(val.trim())
    })?;
    let json_text = decode_base64_utf8(encoded)?;
    let parsed: Value = serde_json::from_str(&json_text).ok()?;
    let entries = parsed.get("content")?.as_array()?;
    let mut translations = Vec::new();
    let mut romanizations = Vec::new();
    for entry in entries {
        let Some(kind) = entry.get("type").and_then(Value::as_i64) else {
            continue;
        };
        let Some(rows) = entry.get("lyricContent").and_then(Value::as_array) else {
            continue;
        };
        if kind == 1 && translations.is_empty() {
            for row in rows {
                let text = row
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .collect::<String>()
                            .trim()
                            .to_owned()
                    })
                    .unwrap_or_default();
                let cleaned = if text == "//" {
                    String::new()
                } else {
                    unescape(&text).map(|s| s.into_owned()).unwrap_or(text)
                };
                translations.push(cleaned);
            }
        } else if kind == 0 && romanizations.is_empty() {
            for row in rows {
                let text = row
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default();
                let cleaned = if text == "//" {
                    String::new()
                } else {
                    unescape(&text).map(|s| s.into_owned()).unwrap_or(text)
                };
                romanizations.push(cleaned);
            }
        }
    }
    if translations.is_empty() && romanizations.is_empty() {
        None
    } else {
        Some((translations, romanizations))
    }
}

pub(super) fn attach_krc_language(line: &mut Line, idx: usize, lang: Option<&(Vec<String>, Vec<String>)>) {
    let Some((trans, roma)) = lang else {
        return;
    };
    if let Some(t) = trans.get(idx).filter(|s| !s.is_empty()) {
        if !is_redundant_translation(&line.text, t) {
            line.translation.clone_from(t);
        }
    }
    if let Some(r) = roma.get(idx).filter(|s| !s.is_empty()) {
        line.roman.clone_from(r);
    }
}

fn number(s: &str) -> Option<f64> {
    Some(s.trim().parse::<u64>().ok()? as f64 / 1000.)
}

fn split_tag(tag: &str) -> Option<(f64, f64, bool)> {
    let mut tokens = tag.split(',');
    let start = number(tokens.next()?)?;
    let dur = number(tokens.next()?)?.max(0.001);
    let before = if let Some(third) = tokens.next() {
        third.trim().parse::<i64>().ok()?;
        true
    } else {
        false
    };
    tokens.next().is_none().then_some((start, dur, before))
}

type TimedTag = (usize, usize, f64, f64, bool);

fn collect_tags(body: &str, begin: f64, left: char, right: char) -> Option<Vec<TimedTag>> {
    let mut tags = Vec::new();
    for (at, _) in body.match_indices(left) {
        let rest = &body[at + 1..];
        let Some(len) = rest.bytes().take(40).position(|b| b == right as u8) else {
            continue;
        };
        if let Some((t, dur, before)) = split_tag(&rest[..len]) {
            let t = if left == '<' { begin + t } else { t };
            tags.push((at, at + len + 2, t, t + dur, before));
            if tags.len() > MAX_CHARS {
                return None;
            }
        }
    }
    Some(tags)
}

pub(super) fn parse(raw: &str) -> Option<Line> {
    let (header, body) = raw.trim().strip_prefix('[')?.split_once(']')?;
    let (begin, end, has_range_header) = if let Some((t, dur)) = header.split_once(',') {
        let start = number(t)?;
        (start, start + number(dur)?.max(0.001), true)
    } else {
        let start = timestamp(header)?;
        (start, start, false)
    };
    // 优先探测 `<...>`（KRC/LRCX），未命中有效时间标记时回退 `(...)`（YRC/QRC），防止歌词正文含 `<` 误丢整行。
    let mut tags = collect_tags(body, begin, '<', '>')?;
    if tags.is_empty() {
        tags = collect_tags(body, begin, '(', ')')?;
    }
    if tags.is_empty() {
        let plain = body.trim();
        if has_range_header && !plain.is_empty() {
            let decoded = unescape(plain).map_or_else(|_| plain.to_owned(), |s| s.into_owned());
            return Some(Line {
                begin,
                end,
                text: decoded.trim_matches(super::padding).to_owned(),
                ..Default::default()
            });
        }
        return None;
    }
    let &(first, _, start, _, before) = tags.first()?;
    let mut line = Line {
        begin,
        end,
        ..Default::default()
    };
    if before && first > 0 && !body[..first].trim().is_empty() {
        line.parts
            .push((begin, start.max(begin + 0.001), body[..first].to_owned()));
    }
    for (i, &(left, right, start, end, pre)) in tags.iter().enumerate() {
        if before != pre {
            return None;
        }
        let text = if before {
            &body[right..tags.get(i + 1).map_or(body.len(), |t| t.0)]
        } else {
            &body[if i == 0 { 0 } else { tags[i - 1].1 }..left]
        };
        if !text.is_empty() {
            let decoded = unescape(text).map_or_else(|_| text.to_owned(), |s| s.into_owned());
            line.parts.push((start, end, decoded));
        }
    }
    // 保留 QRC / LRCX 末个时间标签之后的尾部标点或闭括号（如 `(甲(1000,500))`）。
    if !before {
        if let Some(&(_, last_right, _, _, _)) = tags.last() {
            if last_right < body.len() {
                if let Some((_, _, last_text)) = line.parts.last_mut() {
                    let tail = &body[last_right..];
                    let decoded = unescape(tail).map_or_else(|_| tail.to_owned(), |s| s.into_owned());
                    last_text.push_str(&decoded);
                }
            }
        }
    }
    line.compose_text();
    (!line.text.is_empty()).then_some(line)
}

pub(super) fn enhanced(item: &mut Line, offset_secs: f64) {
    let mut start = item.begin;
    let mut previous = 0;
    for (at, _) in item.text.match_indices('<') {
        let tail = &item.text[at + 1..];
        let Some(n) = tail.bytes().take(18).position(|b| b == b'>') else {
            continue;
        };
        let Some(raw_end) = timestamp(&tail[..n]) else {
            continue;
        };
        let end = shift_time(raw_end, offset_secs);
        if end < start {
            continue;
        }
        if previous < at {
            item.parts
                .push((start, end, item.text[previous..at].to_owned()));
        }
        previous = at + n + 2;
        start = end;
    }
    if previous > 0 && previous < item.text.len() {
        item.parts.push((
            start,
            item.end.max(start + 0.2),
            item.text[previous..].to_owned(),
        ));
    }
    item.compose_text();
}
