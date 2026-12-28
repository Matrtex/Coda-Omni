// 在后台解析本地或远程歌词，保留逐字时间、双语对齐、声部和间奏边界。

#[path = "credits.rs"]
mod credits;
#[path = "timed.rs"]
mod timed;
#[path = "ttml.rs"]
mod ttml;

use super::library::regular;
use super::Media;
use encoding_rs::{Encoding, GBK};
use lofty::config::ParseOptions;
use lofty::prelude::{ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::thread;
use unicode_segmentation::UnicodeSegmentation;

pub(crate) use credits::credit_headers;
pub(crate) const MAX_LRC: usize = 1024 * 1024;
const MAX_LINES: usize = 8192;
const MAX_CHARS: usize = 512;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Source {
    File(PathBuf),
    Online(Arc<str>),
}

#[derive(Default)]
pub(super) struct Timeline {
    pub rows: Vec<(f64, String)>,
    pub ends: Vec<f64>,
    pub words: Vec<Vec<Word>>,
    pub translations: Vec<String>,
    pub romanizations: Vec<String>,
    pub secondary: Vec<bool>,
    pub backing: Vec<usize>,
}

pub(crate) struct Word {
    pub(crate) begin: f64,
    pub(crate) end: f64,
    from: f32,
    to: f32,
    pub(crate) utf16_start: u32,
    pub(crate) utf16_len: u32,
}

/// 逐字歌词在指定时刻的精确 UTF-16 音节跨度，供 DirectWrite 字形宽度映射做像素级扫光。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VerbatimSpan {
    pub utf16_start: u32,
    pub utf16_len: u32,
    pub frac: f32,
    pub completed: bool,
}

#[derive(Default)]
struct Line {
    begin: f64,
    end: f64,
    text: String,
    parts: Vec<(f64, f64, String)>,
    translation: String,
    roman: String,
    secondary: bool,
    backing: bool,
}

// 只在整行两端去除排版占位，保留词间空格和字素内部的连接符。
fn padding(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{feff}' | '\u{200b}')
}

impl Line {
    fn compose_text(&mut self) {
        if self.parts.is_empty() {
            self.text = self.text.trim_matches(padding).to_owned();
            return;
        }
        for (_, _, text) in &mut self.parts {
            let n = text.len() - text.trim_start_matches(padding).len();
            text.drain(..n);
            if !text.is_empty() {
                break;
            }
        }
        for (_, _, text) in self.parts.iter_mut().rev() {
            text.truncate(text.trim_end_matches(padding).len());
            if !text.is_empty() {
                break;
            }
        }
        self.text.clear();
        // 空片不占 UTF-16 长度，后续片仍按原始绝对时刻起唱。
        self.parts.retain(|(_, _, s)| !s.is_empty());
        timed::normalize_parts(&mut self.parts);
        for (_, end, s) in &self.parts {
            self.text.push_str(s);
            self.end = self.end.max(*end);
        }
    }

    fn words(&self) -> Vec<Word> {
        if self.parts.is_empty() {
            return Vec::new();
        }
        let total = self.text.graphemes(true).count().max(1) as f32;
        let mut at = 0.;
        let mut utf16 = 0u32;
        self.parts
            .iter()
            .map(|(begin, end, text)| {
                let from = at;
                at = (at + text.graphemes(true).count() as f32 / total).min(1.);
                let utf16_start = utf16;
                let utf16_len = text.encode_utf16().count() as u32;
                utf16 = utf16.saturating_add(utf16_len);
                Word {
                    begin: *begin,
                    end: end.max(begin + 0.001),
                    from,
                    to: at,
                    utf16_start,
                    utf16_len,
                }
            })
            .collect()
    }
}

impl Timeline {
    fn push(&mut self, line: Line) {
        if line.text.trim().is_empty() || line.text.chars().count() > MAX_CHARS {
            return;
        }
        if line.backing {
            self.backing.push(self.rows.len());
        }
        self.words.push(line.words());
        self.rows.push((line.begin, line.text));
        self.ends.push(line.end);
        self.translations
            .push(line.translation.trim_matches(padding).to_owned());
        self.romanizations
            .push(line.roman.trim_matches(padding).to_owned());
        self.secondary.push(line.secondary);
    }

    fn align(&mut self, aux: &str, roman: bool) {
        if aux.trim().is_empty() || aux.len() > MAX_LRC {
            return;
        }
        let lines: Vec<Line> = parse_lines(aux)
            .into_iter()
            .filter(|line| line.text.trim() != "//")
            .collect();
        let target = if roman {
            &mut self.romanizations
        } else {
            &mut self.translations
        };
        let mut used = vec![false; lines.len()];
        let intro = self
            .rows
            .iter()
            .take_while(|(_, text)| credits::is_credit(text))
            .count();
        // 先在同类行中精确、就近对齐，最后保留未标角色的同刻署名译文。
        for (window, fallback) in [(0.0005, false), (0.6, false), (0.0005, true)] {
            if fallback && intro == 0 {
                break;
            }
            for (i, line) in lines.iter().enumerate() {
                if used[i] {
                    continue;
                }
                let t = line.begin;
                let credit = intro > 0 && credits::is_credit(&line.text);
                // 跳过同刻邻行，取严格更早/更晚的辅助行作为邻域边界，避免同刻双行把窗口收缩为 0。
                let prev = lines[..i]
                    .iter()
                    .rev()
                    .find(|v| v.begin < t)
                    .map_or(f64::NEG_INFINITY, |v| v.begin);
                let next = lines[i + 1..]
                    .iter()
                    .find(|v| v.begin > t)
                    .map_or(f64::INFINITY, |v| v.begin);
                let min = (t - window).max(prev);
                let max = (t + window).min(next);
                let from = self.rows.partition_point(|(ts, _)| *ts < min);
                let to = self.rows.partition_point(|(ts, _)| *ts <= max);
                if let Some(j) = (from..to)
                    .take(128)
                    .filter(|j| self.backing.binary_search(j).is_ok() == line.backing)
                    .filter(|&j| target[j].is_empty() && (j < intro) == (credit || fallback))
                    .min_by(|&a, &b| {
                        (self.rows[a].0 - t)
                            .abs()
                            .total_cmp(&(self.rows[b].0 - t).abs())
                    })
                {
                    if roman || !timed::is_redundant_translation(&self.rows[j].1, &line.text) {
                        target[j].clone_from(&line.text);
                    }
                    used[i] = true;
                }
            }
        }
    }
}

impl Media {
    pub(crate) fn line_words(&self, i: usize) -> &[Word] {
        self.words.get(i).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn backing_indices(&self) -> &[usize] {
        &self.backing
    }

    pub fn is_backing(&self, i: usize) -> bool {
        self.backing.binary_search(&i).is_ok()
    }

    pub fn backing_active(&self, i: usize, now: f64) -> bool {
        self.is_backing(i)
            && self.lyrics.get(i).is_some_and(|row| row.0 <= now)
            && self.lyric_end.get(i).is_some_and(|&end| now < end)
    }

    // 叠唱时保留主句焦点，伴唱仍独立扫光。单独的伴唱可以正常获得焦点。
    pub fn lyric_focus(&self, current: usize, now: f64) -> usize {
        if self.is_backing(current) {
            if let Some(i) = (0..current).rev().find(|&i| !self.is_backing(i)) {
                if self
                    .lyric_end
                    .get(i)
                    .is_some_and(|&end| now < end || self.lyric_end[current] <= end)
                {
                    return i;
                }
            }
        }
        current
    }

    pub fn active_backing(&self, now: f64) -> impl Iterator<Item = usize> + '_ {
        self.backing
            .iter()
            .copied()
            .take_while(move |&i| self.lyrics[i].0 <= now)
            .filter(move |&i| now < self.lyric_end[i])
    }

    pub fn sweeping(&self, focus: usize, now: f64) -> bool {
        std::iter::once(focus)
            .chain(self.active_backing(now))
            .any(|i| {
                self.words.get(i).is_some_and(|words| {
                    words
                        .iter()
                        .take_while(|w| w.begin <= now)
                        .any(|w| now < w.end)
                })
            })
    }

    pub fn next_word_wake(&self, focus: usize, now: f64) -> Option<f64> {
        std::iter::once(focus)
            .chain(self.active_backing(now))
            .flat_map(|i| {
                let word = self
                    .words
                    .get(i)
                    .and_then(|words| words.iter().find(|w| w.begin > now));
                let end = self.lyric_end.get(i).copied().filter(|&end| end > now);
                word.map(|w| w.begin).into_iter().chain(end)
            })
            .min_by(f64::total_cmp)
    }

    #[cfg(test)]
    pub fn has_word_timing(&self, i: usize) -> bool {
        self.words.get(i).is_some_and(|w| !w.is_empty())
    }

    /// 返回当前时刻对应的精确音节 UTF-16 区间与音节内进度；纯行级 LRC 返回 `None`。
    pub fn verbatim_span(&self, i: usize, seconds: f64) -> Option<VerbatimSpan> {
        let words = self.words.get(i)?;
        if words.is_empty() || !seconds.is_finite() {
            return None;
        }
        for w in words {
            if seconds <= w.begin {
                return Some(VerbatimSpan {
                    utf16_start: w.utf16_start,
                    utf16_len: 0,
                    frac: 0.,
                    completed: false,
                });
            }
            if seconds < w.end {
                let frac = ((seconds - w.begin) / (w.end - w.begin)).clamp(0., 1.) as f32;
                return Some(VerbatimSpan {
                    utf16_start: w.utf16_start,
                    utf16_len: w.utf16_len,
                    frac,
                    completed: false,
                });
            }
        }
        let last = words.last()?;
        Some(VerbatimSpan {
            utf16_start: last.utf16_start.saturating_add(last.utf16_len),
            utf16_len: 0,
            frac: 1.,
            completed: true,
        })
    }

    pub fn word_progress(&self, i: usize, seconds: f64) -> Option<f32> {
        let words = self.words.get(i)?;
        if words.is_empty() || !seconds.is_finite() {
            return None;
        }
        let mut cursor = 0.;
        for w in words {
            if seconds <= w.begin {
                break;
            }
            if seconds < w.end {
                let k = ((seconds - w.begin) / (w.end - w.begin)) as f32;
                return Some(w.from + (w.to - w.from) * k);
            }
            cursor = w.to;
        }
        Some(cursor)
    }
}

pub(super) struct LyricsTask {
    pub requests: SyncSender<Source>,
    pub result: Receiver<Timeline>,
}

impl LyricsTask {
    pub fn start() -> Option<Self> {
        let (requests, jobs) = sync_channel(1);
        let (tx, result) = sync_channel(1);
        thread::Builder::new()
            .name("coda-lab-lyrics".into())
            .spawn(move || {
                for source in jobs {
                    let rows = match source {
                        Source::File(path) => from_disk(&path),
                        Source::Online(raw) => parse(&raw),
                    };
                    if tx.send(rows).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { requests, result })
    }
}

fn sidecar(path: &Path) -> Option<String> {
    let meta = regular(path)?;
    if !meta.is_file() || meta.len() > MAX_LRC as u64 {
        return None;
    }
    let mut data = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_LRC as u64 + 1)
        .read_to_end(&mut data)
        .ok()?;
    if data.len() > MAX_LRC {
        return None;
    }
    if let Some((encoding, bom)) = Encoding::for_bom(&data) {
        let (s, invalid) = encoding.decode_without_bom_handling(&data[bom..]);
        return (!invalid).then(|| s.into_owned());
    }
    match String::from_utf8(data) {
        Ok(s) => Some(s),
        Err(e) => {
            let (s, invalid) = GBK.decode_without_bom_handling(e.as_bytes());
            (!invalid).then(|| s.into_owned())
        }
    }
}

fn from_disk(path: &Path) -> Timeline {
    if !regular(path).is_some_and(|m| m.is_file()) {
        return Timeline::default();
    }
    // 同名普通 LRC 常与逐字文件共存。保留首个可用轨作降级，直到找到带正文时间片的轨道。
    let mut selected = Timeline::default();
    let mut headers = None;
    for ext in ["lrc", "ttml", "yrc", "krc", "qrc", "lrcx"] {
        let Some(raw) = sidecar(&path.with_extension(ext)) else {
            continue;
        };
        let mut rows = parse_with_headers(&raw, headers.as_ref());
        if rows.has_timed_body() {
            rows.align(&selected.translation_track(), false);
            selected = rows;
            break;
        }
        if selected.rows.is_empty() && !rows.rows.is_empty() {
            let credits = credit_headers(&raw);
            if !credits.is_empty() {
                headers = Some(serde_json::json!(credits));
            }
            selected = rows;
        }
    }
    if !selected.rows.is_empty() {
        for (suffix, roman) in [("trans.lrc", false), ("roma.lrc", true)] {
            if let Some(aux) = sidecar(&path.with_extension(suffix)) {
                selected.align(&aux, roman);
            }
        }
        return selected;
    }
    // 标签按需读取，曲库扫描阶段不解码图片和内嵌歌词。
    let options = ParseOptions::new()
        .read_cover_art(false)
        .read_properties(false);
    if let Ok(file) = Probe::open(path).and_then(|p| p.options(options).read()) {
        for tag in file.tags() {
            for key in [ItemKey::Lyrics, ItemKey::UnsyncLyrics] {
                if let Some(s) = tag.get_string(key) {
                    let rows = parse(s);
                    if !rows.rows.is_empty() {
                        return rows;
                    }
                }
            }
        }
    }
    Timeline::default()
}

pub(super) fn parse(raw: &str) -> Timeline {
    parse_with_headers(raw, None)
}

impl Timeline {
    fn has_timed_body(&self) -> bool {
        self.words.iter().enumerate().any(|(i, words)| {
            !words.is_empty()
                && self.backing.binary_search(&i).is_err()
                && !credits::is_credit(&self.rows[i].1)
        })
    }

    // 换用逐字主轨时，保留原行级 TTML 内嵌的译文，按原时间交给现有对齐逻辑。
    fn translation_track(&self) -> String {
        use std::fmt::Write;
        let mut track = String::new();
        for ((begin, _), text) in self.rows.iter().zip(&self.translations) {
            if !text.is_empty() {
                let ms = (begin * 1000.).round() as u64;
                let text = text.replace(['\n', '\r'], " ");
                let _ = writeln!(
                    track,
                    "[{}:{:02}.{:03}]{}",
                    ms / 60000,
                    ms / 1000 % 60,
                    ms % 1000,
                    text
                );
            }
        }
        track
    }
}

pub(crate) fn preferred_lyrics<'a>(
    candidates: impl Iterator<Item = &'a String>,
) -> Option<(&'a String, String)> {
    let mut candidates = candidates
        .filter(|s| !s.is_empty() && s.len() <= MAX_LRC)
        .peekable();
    let first = candidates.next()?;
    if candidates.peek().is_none() {
        return Some((first, String::new()));
    }
    let mut fallback: Option<(&String, Timeline)> = None;
    for raw in std::iter::once(first).chain(candidates) {
        let rows = parse(raw);
        if rows.has_timed_body() {
            let aux = fallback.map_or_else(String::new, |(_, prior)| prior.translation_track());
            return Some((raw, aux));
        }
        if fallback.is_none() && !rows.rows.is_empty() {
            fallback = Some((raw, rows));
        }
    }
    Some((fallback.map_or(first, |(raw, _)| raw), String::new()))
}

fn parse_with_headers(raw: &str, headers: Option<&serde_json::Value>) -> Timeline {
    let mut rows = Timeline::default();
    if raw.len() > MAX_LRC {
        return rows;
    }
    let packet = raw
        .trim_start()
        .starts_with('{')
        .then(|| serde_json::from_str::<serde_json::Value>(raw).ok())
        .flatten();
    let main = packet
        .as_ref()
        .and_then(|p| p["main"].as_str())
        .unwrap_or(raw);
    let mut lines = parse_lines(main);
    credits::merge(
        &mut lines,
        main,
        packet.as_ref().and_then(|p| p.get("credits")).or(headers),
    );
    for line in lines {
        rows.push(line);
    }
    if let Some(p) = packet {
        if let Some(aux) = p["translation"].as_str() {
            rows.align(aux, false);
        }
        if let Some(aux) = p["romanization"].as_str() {
            rows.align(aux, true);
        }
    }
    rows
}

fn parse_lines(raw: &str) -> Vec<Line> {
    let raw = raw.trim_start_matches('\u{feff}').trim();
    let unwrapped = raw
        .contains("LyricContent=")
        .then(|| timed::unwrap_qrc_xml(raw))
        .flatten();
    let source = unwrapped.as_deref().unwrap_or(raw);
    let offset_secs = timed::parse_offset_secs(source);
    let mut lines = if source.starts_with('<') {
        ttml::parse(source).unwrap_or_default()
    } else {
        Vec::new()
    };
    if lines.is_empty() && source.contains(',') {
        let krc_lang = timed::extract_krc_language(source);
        lines = source
            .lines()
            .filter(|s| s.len() <= 16 * 1024)
            .filter_map(timed::parse)
            .take(MAX_LINES)
            .enumerate()
            .map(|(idx, mut line)| {
                timed::apply_offset(&mut line, offset_secs);
                timed::attach_krc_language(&mut line, idx, krc_lang.as_ref());
                line
            })
            .collect();
    }
    if lines.is_empty() {
        lines = coda_native::lyrics::parse_lrc(source)
            .into_iter()
            .take(MAX_LINES)
            .map(|line| {
                let mut item = Line {
                    begin: line.start_ms as f64 / 1000.,
                    end: line.end_ms as f64 / 1000.,
                    text: line.text.chars().take(MAX_CHARS).collect(),
                    ..Default::default()
                };
                if item.text.contains('<') {
                    timed::enhanced(&mut item, offset_secs);
                } else {
                    item.compose_text();
                }
                item
            })
            .collect();
    }
    lines.sort_by(|a, b| a.begin.total_cmp(&b.begin).then(a.backing.cmp(&b.backing)));
    lines
}
