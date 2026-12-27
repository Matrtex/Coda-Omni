// 从逐字轨和普通轨提取带时间的片头署名，保持正文时间、声部和逐字信息。

use super::{Line, MAX_CHARS, MAX_LINES, MAX_LRC};
use serde_json::Value;
use std::collections::HashSet;

const MAX_CREDITS: usize = 64;

fn fields(text: &str) -> Option<(&'static str, &str)> {
    const ROLES: &[&str] = &[
        "作词",
        "作曲",
        "编曲",
        "词",
        "曲",
        "词曲",
        "填词",
        "制作人",
        "制作",
        "混音",
        "母带",
        "录音",
        "吉他",
        "贝斯",
        "鼓",
        "弦乐",
        "和声",
        "监制",
        "演唱",
        "出品",
        "发行",
        "统筹",
        "企划",
        "文案",
        "封面",
        "版权",
        "鸣谢",
        "作詞",
        "編曲",
        "填詞",
        "詞",
        "詞曲",
        "op",
        "sp",
        "lyrics",
        "lyrics by",
        "composer",
        "composed by",
        "arranged by",
        "produced by",
        "mixed by",
        "mastered by",
        "vocal",
    ];
    let (role, name) = text.trim().split_once([':', '：'])?;
    let name = name.trim();
    if name.is_empty() || name.contains(['\n', '\r']) {
        return None;
    }
    let role = role.trim();
    let canonical = ROLES.iter().find(|r| r.eq_ignore_ascii_case(role))?;
    Some((canonical, name))
}

pub(super) fn is_credit(text: &str) -> bool {
    fields(text).is_some()
}

fn json_header(row: &str) -> Option<(u64, String)> {
    let header: Value = serde_json::from_str(row).ok()?;
    let time = header["t"].as_u64()?;
    let mut text = String::new();
    for part in header["c"].as_array()? {
        text.push_str(part["tx"].as_str()?);
    }
    Some((time, text.trim().to_owned()))
}

/// 备用轨只携带署名，避免重复缓存正文或挤掉翻译。
pub(crate) fn credit_headers(raw: &str) -> Vec<(u64, String)> {
    if raw.len() > MAX_LRC {
        return Vec::new();
    }
    raw.trim_start_matches('\u{feff}')
        .lines()
        .take(MAX_LINES)
        .map(str::trim)
        .filter(|s| s.len() <= 16 * 1024)
        .filter_map(|row| {
            if row.starts_with('{') {
                return json_header(row);
            }
            let (_, text) = row.strip_prefix('[')?.split_once(']')?;
            if !is_credit(text) || text.contains('<') {
                return None;
            }
            let line = coda_native::lyrics::parse_lrc(row).into_iter().next()?;
            Some((line.start_ms, line.text.to_string()))
        })
        .filter(|(_, text)| text.chars().count() <= MAX_CHARS && is_credit(text))
        .take(MAX_CREDITS)
        .collect()
}

pub(super) fn merge(lines: &mut Vec<Line>, main: &str, extra: Option<&Value>) {
    let first = lines
        .iter()
        .find(|line| !is_credit(&line.text))
        .map_or(f64::INFINITY, |line| line.begin);
    let mut seen = HashSet::new();
    // 主轨已有的署名优先保留原来的字级时间。仅片头去重，不碰后续同文歌词。
    lines.retain(|line| {
        line.begin > first
            || fields(&line.text).is_none_or(|(role, name)| seen.insert((role, name.to_owned())))
    });
    let additions = extra
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_CREDITS)
        .filter_map(|item| Some((item[0].as_u64()?, item[1].as_str()?.to_owned())));
    for (ms, text) in credit_headers(main).into_iter().chain(additions) {
        let begin = ms as f64 / 1000.;
        if begin > first
            || begin > 604_800.
            || text.chars().count() > MAX_CHARS
            || lines.len() >= MAX_LINES
        {
            continue;
        }
        let Some((role, name)) = fields(&text) else {
            continue;
        };
        if seen.insert((role, name.to_owned())) {
            lines.push(Line {
                begin,
                text,
                ..Default::default()
            });
        }
    }
    if seen.is_empty() {
        return;
    }
    // 同刻先排署名，保证播放游标进入正文，零时刻的不同署名均可回看。
    lines.sort_by(|a, b| {
        a.begin.total_cmp(&b.begin).then_with(|| {
            if a.begin == first {
                is_credit(&b.text).cmp(&is_credit(&a.text))
            } else {
                std::cmp::Ordering::Equal
            }
        })
    });
    for i in 0..lines.len() {
        if lines[i].begin > first {
            break;
        }
        if lines[i].end == 0. && is_credit(&lines[i].text) {
            let start = lines[i].begin;
            let next = lines.partition_point(|line| line.begin <= start);
            lines[i].end = first.min(lines.get(next).map_or(start + 5., |line| line.begin));
        }
    }
}
