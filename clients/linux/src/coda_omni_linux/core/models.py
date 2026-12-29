"""Linux 原生端领域模型、音质格式化、LRC/YRC/TTML 歌词解析、评论与多周期听歌报告引擎。"""

from __future__ import annotations

import bisect
import html
import re
import time
from dataclasses import dataclass, field
from pathlib import Path

QUALITY_NAMES: dict[str, str] = {
    'standard': '标准',
    'higher': '较高',
    'aac-256': '高质量',
    'aac256': '高质量',
    'aac_256': '高质量',
    'exhigh': '极高',
    'alac': '无损',
    'lossless': '无损',
    'trial': '试听',
    'preview': '试听',
    'hires': 'Hi-Res',
    'jyeffect': '高清臻音',
    'sky': '全景声',
    'jymaster': '超清母带',
}

LRC_TIME_RE = re.compile(r'\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]')
YRC_LINE_RE = re.compile(r'^\[(\d+),(\d+)\](.*)$')
HEADER_TAG_RE = re.compile(r'^\[[a-zA-Z]+:')
YRC_WORD_RE = re.compile(r'\((\d+),(\d+),\d+\)(.*?)(?=\(\d+,\d+,\d+\)|$)')
QRC_WORD_RE = re.compile(r'([\s\S]*?)\((\d+),(\d+)\)')
KRC_WORD_RE = re.compile(r'<(\d+),(\d+),\d+>([^<]*)')
TTML_P_RE = re.compile(r'<p\b([^>]*)>([\s\S]*?)</p>', re.I)
TTML_SPAN_RE = re.compile(r'<span\b([^>]*)>([\s\S]*?)</span>', re.I)
HTML_TAG_RE = re.compile(r'<[^>]+>')
META_LINE_RE = re.compile(r'^\s*(作词|作曲|编曲|词|曲|制作人|混音|母带|出品|版权|Lyrics|Composed|Arranged)\s*[:：]', re.I)


@dataclass
class Song:
    id: str
    source_id: str
    title: str
    artist_text: str = '未知歌手'
    album_name: str = ''
    duration_ms: int = 0
    cover_url: str | None = None
    local_path: str | None = None
    local_lrc_path: str | None = None
    kind: str = 'song'
    data: object | None = field(default=None, repr=False, compare=False)

    @property
    def normalized_kind(self) -> str:
        k = (self.kind or '').strip().lower()
        if k in ('song', 'cloud', 'local'):
            return k
        return 'local' if self.source_id.lower() == 'local' else 'song'

    @property
    def song_key(self) -> str:
        if self.normalized_kind == 'cloud':
            return f'cloud:{self.source_id}:{self.id}'
        return f'{self.source_id}:{self.id}'


@dataclass
class LyricWord:
    text: str
    start_ms: int
    end_ms: int


@dataclass
class LyricLine:
    start_ms: int
    end_ms: int
    text: str
    words: list[LyricWord] = field(default_factory=list)
    translation: str | None = None
    romanization: str | None = None
    is_secondary_agent: bool = False


@dataclass
class CommentItem:
    id: str
    nickname: str
    content: str
    liked_count: int = 0
    time_label: str = ''
    avatar_url: str | None = None


@dataclass
class ListeningRecord:
    song_key: str
    song: Song
    played_at_ms: int
    listened_ms: int
    completed: bool = True


@dataclass
class ReportSummary:
    total_plays: int
    total_minutes: int
    unique_songs: int
    peak_hour: int
    top_songs: list[tuple[Song, int]] = field(default_factory=list)


def format_duration(ms: int) -> str:
    if ms <= 0:
        return '0:00'
    total_sec = ms // 1000
    hours = total_sec // 3600
    minutes = (total_sec % 3600) // 60
    seconds = total_sec % 60
    return f'{hours}:{minutes:02d}:{seconds:02d}' if hours > 0 else f'{minutes}:{seconds:02d}'


def known_quality_name(quality: str) -> str | None:
    key = quality.strip().lower()
    if not key:
        return None
    return QUALITY_NAMES.get(key)


def valid_catalog_quality_label(key: str, raw_label: str, *, allow_trial: bool = False) -> str | None:
    label = raw_label.strip()
    if not label:
        return None
    trimmed_key = key.strip()
    if trimmed_key and label.isascii() and label.lower() == trimmed_key.lower():
        return None
    low = label.lower()
    if not allow_trial and ('试听' in label or 'trial' in low or 'preview' in low):
        return None
    return known_quality_name(label) or label


def format_quality_label(quality: str, bitrate: float | None = None, label: str = '') -> str:
    key = quality.strip()
    name = (
        label.strip()
        or known_quality_name(key)
        or (key if key and not key.isascii() else '未知音质')
    )
    if bitrate and bitrate > 0:
        kbps = bitrate / 1000.0 if bitrate > 10000 else bitrate
        rounded = round(kbps, 1)
        num = str(int(rounded)) if rounded.is_integer() else f'{rounded:.1f}'
        return f'{name} · {num} kbps'
    return name


def format_comment_count_compact(total: int | None) -> str:
    """将评论总数格式化为紧凑角标（999 / 999+ / 2.2万 / 10万+）。"""
    if total is None or total <= 0:
        return ''
    if total >= 100_000:
        return '10万+'
    if total >= 10_000:
        val = round(total / 10_000.0, 1)
        return f'{int(val)}万' if val.is_integer() else f'{val:.1f}万'
    if total > 999:
        return '999+'
    return str(int(total))


def _parse_timestamp_ms(raw: str) -> int:
    s = raw.strip()
    if s.endswith('ms'):
        return int(float(s[:-2] or 0))
    if s.endswith('s'):
        return int(round(float(s[:-1] or 0) * 1000))
    parts = s.split(':')
    if len(parts) == 3:
        return int(round((float(parts[0]) * 3600 + float(parts[1]) * 60 + float(parts[2])) * 1000))
    if len(parts) == 2:
        return int(round((float(parts[0]) * 60 + float(parts[1])) * 1000))
    return int(round(float(s or 0) * 1000))


def _get_attr(attrs: str, name: str) -> str | None:
    m = re.search(rf'(?:^|\s){re.escape(name)}\s*=\s*"([^"]*)"', attrs, re.I)
    return html.unescape(m.group(1)) if m else None


def _normalize_trimmed_words(words: list[LyricWord]) -> str:
    while words and not words[0].text.strip():
        words.pop(0)
    while words and not words[-1].text.strip():
        words.pop()
    if not words:
        return ''
    words[0].text = words[0].text.lstrip()
    words[-1].text = words[-1].text.rstrip()
    return ''.join(w.text for w in words)


def parse_yrc(yrc_text: str) -> list[LyricLine]:
    lines: list[LyricLine] = []
    for raw in yrc_text.splitlines():
        trimmed = raw.strip()
        if not trimmed or trimmed.startswith('{'):
            continue
        lm = YRC_LINE_RE.match(trimmed)
        if not lm:
            continue
        start_ms = int(lm.group(1))
        dur_ms = int(lm.group(2))
        body = lm.group(3)
        words: list[LyricWord] = []
        for wm in YRC_WORD_RE.finditer(body):
            ws = int(wm.group(1))
            wd = int(wm.group(2))
            wt = html.unescape(wm.group(3))
            if wt:
                words.append(LyricWord(text=wt, start_ms=ws, end_ms=ws + max(wd, 1)))
        text = _normalize_trimmed_words(words)
        if text:
            end_ms = max(start_ms + max(dur_ms, 1), words[-1].end_ms)
            lines.append(LyricLine(start_ms=start_ms, end_ms=end_ms, text=text, words=words))
    lines.sort(key=lambda item: item.start_ms)
    return lines


def parse_qrc(qrc_text: str) -> list[LyricLine]:
    candidates: list[tuple[int, int, list[LyricWord], str]] = []
    has_qrc_token = False
    for raw in qrc_text.splitlines():
        trimmed = raw.strip()
        if not trimmed or trimmed.startswith('{') or HEADER_TAG_RE.match(trimmed):
            continue
        lm = YRC_LINE_RE.match(trimmed)
        if not lm:
            continue
        start_ms = int(lm.group(1))
        dur_ms = int(lm.group(2))
        body = lm.group(3)
        words: list[LyricWord] = []
        for wm in QRC_WORD_RE.finditer(body):
            has_qrc_token = True
            wt = html.unescape(wm.group(1))
            ws = int(wm.group(2))
            wd = int(wm.group(3))
            if wt:
                words.append(LyricWord(text=wt, start_ms=ws, end_ms=ws + max(wd, 1)))
        fallback = html.unescape(body).strip() if not words and not body.startswith(('(', '<')) else ''
        candidates.append((start_ms, dur_ms, words, fallback))

    if not has_qrc_token:
        return []
    lines: list[LyricLine] = []
    for start_ms, dur_ms, words, fallback in candidates:
        if words:
            text = _normalize_trimmed_words(words)
            if text:
                end_ms = max(start_ms + max(dur_ms, 1), words[-1].end_ms)
                lines.append(LyricLine(start_ms=start_ms, end_ms=end_ms, text=text, words=words))
        elif fallback:
            lines.append(LyricLine(start_ms=start_ms, end_ms=start_ms + max(dur_ms, 1), text=fallback))
    lines.sort(key=lambda item: item.start_ms)
    return lines


def parse_krc(krc_text: str) -> list[LyricLine]:
    lines: list[LyricLine] = []
    for raw in krc_text.splitlines():
        trimmed = raw.strip()
        lm = YRC_LINE_RE.match(trimmed)
        if not lm:
            continue
        start_ms = int(lm.group(1))
        dur_ms = int(lm.group(2))
        body = lm.group(3)
        words: list[LyricWord] = []
        first_tag_idx = body.find('<')
        if first_tag_idx > 0:
            lead = html.unescape(body[:first_tag_idx])
            if lead.strip():
                words.append(LyricWord(text=lead, start_ms=start_ms, end_ms=start_ms + 1))
        for wm in KRC_WORD_RE.finditer(body):
            offset = int(wm.group(1))
            wd = int(wm.group(2))
            wt = html.unescape(wm.group(3))
            ws = start_ms + offset
            if len(words) == 1 and first_tag_idx > 0 and words[0].end_ms == start_ms + 1 and ws > start_ms:
                words[0].end_ms = ws
            if wt:
                words.append(LyricWord(text=wt, start_ms=ws, end_ms=ws + max(wd, 1)))
        text = _normalize_trimmed_words(words)
        if text:
            end_ms = max(start_ms + max(dur_ms, 1), words[-1].end_ms)
            lines.append(LyricLine(start_ms=start_ms, end_ms=end_ms, text=text, words=words))
    lines.sort(key=lambda item: item.start_ms)
    return lines


def parse_ttml(xml_text: str) -> list[LyricLine]:
    lines: list[LyricLine] = []
    for pm in TTML_P_RE.finditer(xml_text):
        p_attrs, p_inner = pm.group(1), pm.group(2)
        begin_raw = _get_attr(p_attrs, 'begin')
        if not begin_raw:
            continue
        start_ms = _parse_timestamp_ms(begin_raw)
        end_raw = _get_attr(p_attrs, 'end')
        end_ms = _parse_timestamp_ms(end_raw) if end_raw else start_ms + 4000
        is_secondary = 'v2' in (_get_attr(p_attrs, 'ttm:agent') or '')

        words: list[LyricWord] = []
        translation: str | None = None
        romanization: str | None = None

        for sm in TTML_SPAN_RE.finditer(p_inner):
            s_attrs = sm.group(1)
            content = html.unescape(HTML_TAG_RE.sub('', sm.group(2)))
            role = _get_attr(s_attrs, 'ttm:role')
            if role == 'x-translation':
                clean = content.strip()
                if clean:
                    translation = f'{translation} {clean}' if translation else clean
                continue
            if role == 'x-roman':
                clean = content.strip()
                if clean:
                    romanization = f'{romanization} {clean}' if romanization else clean
                continue
            if role == 'x-bg':
                continue
            wb = _get_attr(s_attrs, 'begin')
            if wb and content:
                ws = _parse_timestamp_ms(wb)
                we_raw = _get_attr(s_attrs, 'end')
                we = _parse_timestamp_ms(we_raw) if we_raw else ws + 200
                words.append(LyricWord(text=content, start_ms=ws, end_ms=max(we, ws + 1)))

        plain = ''.join(w.text for w in words).strip() if words else html.unescape(HTML_TAG_RE.sub('', p_inner)).strip()
        if plain:
            lines.append(
                LyricLine(
                    start_ms=start_ms,
                    end_ms=max(end_ms, start_ms + 100),
                    text=plain,
                    words=words,
                    translation=translation,
                    romanization=romanization,
                    is_secondary_agent=is_secondary,
                )
            )
    lines.sort(key=lambda item: item.start_ms)
    return lines


def _parse_lrc_raw(raw: str) -> list[LyricLine]:
    timeline: list[tuple[int, str]] = []
    if not raw:
        return []
    for line in raw.splitlines():
        matches = list(LRC_TIME_RE.finditer(line))
        if not matches:
            continue
        text = html.unescape(LRC_TIME_RE.sub('', line)).strip()
        for m in matches:
            minute = int(m.group(1))
            sec = int(m.group(2))
            frac = m.group(3) or '0'
            frac_ms = int(frac) * 100 if len(frac) == 1 else (int(frac) * 10 if len(frac) == 2 else int(frac[:3]))
            start_ms = minute * 60_000 + sec * 1000 + frac_ms
            timeline.append((start_ms, text))

    timeline.sort(key=lambda item: item[0])
    result: list[LyricLine] = []
    for idx, (start_ms, text) in enumerate(timeline):
        if not text:
            continue
        end_ms = start_ms + 5000
        for j in range(idx + 1, len(timeline)):
            if timeline[j][0] > start_ms:
                end_ms = max(start_ms + 200, timeline[j][0])
                break
        result.append(LyricLine(start_ms=start_ms, end_ms=end_ms, text=text))
    return result


def _parse_auto_detect(raw: str) -> list[LyricLine]:
    trimmed = (raw or '').strip()
    if not trimmed:
        return []
    if '<tt' in trimmed or '<p ' in trimmed:
        ttml = parse_ttml(trimmed)
        if ttml:
            return ttml
    if '<' in trimmed and '>' in trimmed and ',' in trimmed:
        krc = parse_krc(trimmed)
        if krc:
            return krc
    if '](' in trimmed and ',' in trimmed:
        yrc = parse_yrc(trimmed)
        if yrc:
            return yrc
    if '(' in trimmed and ')' in trimmed and ',' in trimmed:
        qrc = parse_qrc(trimmed)
        if qrc:
            return qrc
    return _parse_lrc_raw(trimmed)


def _merge_aux_lines(lines: list[LyricLine], aux_lines: list[LyricLine], attr: str, tolerance_ms: int = 500) -> None:
    if not lines or not aux_lines:
        return
    valid_aux = sorted(
        (a for a in aux_lines if a.text.strip() and a.text.strip() != '//'),
        key=lambda item: item.start_ms,
    )
    if not valid_aux:
        return
    used_main = [bool(getattr(line, attr)) for line in lines]
    used_aux = [False] * len(valid_aux)

    for j, aux in enumerate(valid_aux):
        for i, line in enumerate(lines):
            if used_main[i]:
                continue
            if line.start_ms == aux.start_ms:
                setattr(line, attr, aux.text)
                used_main[i] = True
                used_aux[j] = True
                break
            if line.start_ms > aux.start_ms:
                break

    for j, aux in enumerate(valid_aux):
        if used_aux[j]:
            continue
        prev_bound = -10**12
        for p in range(j - 1, -1, -1):
            if valid_aux[p].start_ms < aux.start_ms:
                prev_bound = valid_aux[p].start_ms + 1
                break
        next_bound = 10**12
        for n in range(j + 1, len(valid_aux)):
            if valid_aux[n].start_ms > aux.start_ms:
                next_bound = valid_aux[n].start_ms - 1
                break
        lo = max(prev_bound, aux.start_ms - tolerance_ms)
        hi = min(next_bound, aux.start_ms + tolerance_ms)
        if lo > hi:
            continue
        best_idx = -1
        best_diff = tolerance_ms + 1
        for i, line in enumerate(lines):
            if used_main[i]:
                continue
            if line.start_ms < lo:
                continue
            if line.start_ms > hi:
                break
            diff = abs(line.start_ms - aux.start_ms)
            if diff < best_diff:
                best_diff = diff
                best_idx = i
        if best_idx >= 0:
            setattr(lines[best_idx], attr, aux.text)
            used_main[best_idx] = True
            used_aux[j] = True


def parse_lrc(
    raw_lrc: str,
    translation_lrc: str | None = None,
    filter_metadata: bool = False,
    romanization_lrc: str | None = None,
) -> list[LyricLine]:
    lines = _parse_auto_detect(raw_lrc)

    for aux_raw, attr in ((translation_lrc, 'translation'), (romanization_lrc, 'romanization')):
        if aux_raw:
            _merge_aux_lines(lines, _parse_auto_detect(aux_raw), attr)

    if filter_metadata and len(lines) > 3:
        start = 0
        while start < min(len(lines) - 1, 8) and META_LINE_RE.match(lines[start].text):
            start += 1
        lines = lines[start:]
    return lines


def find_active_lyric_index(lines: list[LyricLine], position_ms: int, offset_ms: int = 0) -> int:
    if not lines:
        return -1
    target = position_ms + offset_ms
    starts = [line.start_ms for line in lines]
    pos = bisect.bisect_right(starts, target) - 1
    return pos if pos >= 0 else -1


def scan_local_audio_files(paths: list[str]) -> list[Song]:
    supported = {'.mp3', '.flac', '.m4a', '.wav', '.aac', '.ogg', '.opus'}
    songs: list[Song] = []
    for raw in paths:
        p = Path(raw)
        if not p.is_file() or p.suffix.lower() not in supported:
            continue
        stem = p.stem
        parts = stem.split(' - ', 1)
        artist = parts[0].strip() if len(parts) == 2 else '本地音乐'
        title = parts[1].strip() if len(parts) == 2 else stem
        lrc_file = p.with_suffix('.lrc')
        songs.append(
            Song(
                id=f'linux-{abs(hash(str(p.resolve())))}',
                source_id='local',
                title=title,
                artist_text=artist,
                album_name='本地离线曲库',
                local_path=str(p.resolve()),
                local_lrc_path=str(lrc_file) if lrc_file.is_file() else None,
            )
        )
    return songs


def build_listening_report(records: list[ListeningRecord], window_days: int | None = 30) -> ReportSummary:
    now_ms = int(time.time() * 1000)
    cutoff = now_ms - window_days * 86_400_000 if window_days else 0
    filtered = [r for r in records if r.played_at_ms >= cutoff and r.listened_ms > 0]

    hour_counts = [0] * 24
    by_song: dict[str, tuple[Song, int]] = {}
    total_ms = 0

    for rec in filtered:
        total_ms += rec.listened_ms
        hour = time.localtime(rec.played_at_ms / 1000).tm_hour
        hour_counts[hour] += 1
        if rec.song_key in by_song:
            prev_song, prev_count = by_song[rec.song_key]
            by_song[rec.song_key] = (prev_song, prev_count + 1)
        else:
            by_song[rec.song_key] = (rec.song, 1)

    peak_hour = max(range(24), key=lambda h: hour_counts[h]) if filtered else 21
    top_songs = sorted(by_song.values(), key=lambda x: x[1], reverse=True)[:10]

    return ReportSummary(
        total_plays=len(filtered),
        total_minutes=round(total_ms / 60_000),
        unique_songs=len(by_song),
        peak_hour=peak_hour,
        top_songs=top_songs,
    )
