// 标准 LRC 时间轴，支持多时间戳、[offset:±ms] 偏移、毫秒精度与间奏空行截断。

use std::sync::Arc;

const MAX_OFFSET_MS: i64 = 600_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: Arc<str>,
}

fn number(value: &str, max_digits: usize) -> Option<u64> {
    if value.len() > max_digits || !value.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn timestamp(value: &str) -> Option<u64> {
    let (minutes, rest) = value.split_once(':')?;
    let (seconds, millis) = match rest.split_once(['.', ':']) {
        Some((seconds, fraction)) => {
            let ms = number(fraction, 3)? * 10u64.pow(3 - fraction.len() as u32);
            (seconds, ms)
        }
        None => (rest, 0),
    };
    Some(number(minutes, 3)? * 60_000 + number(seconds, 2)? * 1000 + millis)
}

fn parse_offset_ms(raw: &str) -> i64 {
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
                return ms.clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS);
            }
        }
    }
    0
}

fn apply_offset(ms: u64, offset_ms: i64) -> u64 {
    if offset_ms >= 0 {
        ms.saturating_sub(offset_ms as u64)
    } else {
        ms.saturating_add(offset_ms.unsigned_abs())
    }
}

pub fn parse_lrc(raw: &str) -> Vec<Line> {
    let offset_ms = parse_offset_ms(raw);
    let mut events = Vec::new();
    let mut times = Vec::new();
    for row in raw.lines() {
        let mut content = String::new();
        let mut copied = 0;
        times.clear();
        for (index, _) in row.match_indices('[') {
            let tag = &row[index + 1..];
            let Some(close) = tag.bytes().take(11).position(|b| b == b']') else {
                continue;
            };
            if let Some(time) = timestamp(&tag[..close]) {
                times.push(apply_offset(time, offset_ms));
                content.push_str(&row[copied..index]);
                copied = index + close + 2;
            }
        }
        if times.is_empty() {
            continue;
        }
        content.push_str(&row[copied..]);
        let text = Arc::<str>::from(content.trim());
        for &start_ms in &times {
            events.push(Line {
                start_ms,
                end_ms: 0,
                text: text.clone(),
            });
        }
    }

    events.sort_by_key(|line| line.start_ms);
    // 同一时刻的所有行共享下一个严格递增的时间点，倒序扫描避免逐行搜索。
    let mut following = None;
    let mut previous = None;
    for line in events.iter_mut().rev() {
        if previous != Some(line.start_ms) {
            following = previous;
            previous = Some(line.start_ms);
        }
        line.end_ms = following
            .unwrap_or(line.start_ms + 5000)
            .max(line.start_ms + 200);
    }
    events.retain(|line| !line.text.is_empty());
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_multitags_preserving_breaks_and_unicode() {
        let lines = parse_lrc("[ar:歌手]\r\n[01:00.01][00:2:123]  你 🎶 好 \r\n[00:02.123]翻译\n[00:2.2]\n[00:3.4]下句");
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[0].start_ms, 2123);
        assert_eq!(lines[0].end_ms, 2323);
        assert_eq!(&*lines[0].text, "你 🎶 好");
        assert_eq!(lines[1].end_ms, lines[0].end_ms);
        assert_eq!(lines[2].start_ms, 3400);
        assert_eq!(lines[2].end_ms, 60010);
        assert_eq!(lines[3].end_ms, 65010);
    }

    #[test]
    fn retains_unknown_tags_and_ignores_invalid_times() {
        let lines = parse_lrc("[00:03.1234]无效\n[00:03]前[合唱]后\n[00:07]\n[001:12]结束");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].end_ms, 7000);
        assert_eq!(&*lines[0].text, "前[合唱]后");
        assert_eq!(lines[1].start_ms, 72000);
    }

    #[test]
    fn applies_positive_and_negative_offset_clamped_to_zero() {
        let earlier = parse_lrc("[offset:500]\n[00:00.30]开头\n[00:02.00]第二句");
        assert_eq!(earlier.len(), 2);
        assert_eq!(earlier[0].start_ms, 0);
        assert_eq!(earlier[1].start_ms, 1500);

        let later = parse_lrc("[offset:-800]\n[00:01.00]延后");
        assert_eq!(later.len(), 1);
        assert_eq!(later[0].start_ms, 1800);
    }
}
