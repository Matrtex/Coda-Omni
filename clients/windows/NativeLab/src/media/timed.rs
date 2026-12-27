// 解析已授权的纯文本 YRC、KRC、QRC、LRCX 和增强 LRC 时间标记。

use super::{Line, MAX_CHARS};
use quick_xml::escape::unescape;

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
    line.compose_text();
    (!line.text.is_empty()).then_some(line)
}

pub(super) fn enhanced(item: &mut Line) {
    let mut start = item.begin;
    let mut previous = 0;
    for (at, _) in item.text.match_indices('<') {
        let tail = &item.text[at + 1..];
        let Some(n) = tail.bytes().take(18).position(|b| b == b'>') else {
            continue;
        };
        let Some(end) = timestamp(&tail[..n]) else {
            continue;
        };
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
