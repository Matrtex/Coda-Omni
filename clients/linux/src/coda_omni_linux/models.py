"""Linux 原生端领域模型、音质格式化、LRC 歌词解析与多周期听歌报告引擎。"""

from __future__ import annotations

import bisect
import re
import time
from dataclasses import dataclass, field
from pathlib import Path

QUALITY_NAMES: dict[str, str] = {
    'standard': '标准',
    'higher': '较高',
    'exhigh': '极高',
    'lossless': '无损',
    'hires': 'Hi-Res',
    'jyeffect': '高清臻音',
    'sky': '全景声',
    'jymaster': '母带',
}

LRC_TIME_RE = re.compile(r'\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]')
META_LINE_RE = re.compile(r'^\s*(作词|作曲|编曲|制作人|混音|母带|出品|版权|Lyrics|Composed)\s*[:：]', re.I)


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

    @property
    def song_key(self) -> str:
        return f'{self.source_id}:{self.id}'


@dataclass
class LyricLine:
    start_ms: int
    end_ms: int
    text: str
    translation: str | None = None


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


def format_quality_label(quality: str, bitrate: float | None = None) -> str:
    name = QUALITY_NAMES.get(quality.lower(), quality)
    if bitrate and bitrate > 0:
        kbps = bitrate / 1000.0 if bitrate > 10000 else bitrate
        rounded = round(kbps, 1)
        num = str(int(rounded)) if rounded.is_integer() else f'{rounded:.1f}'
        return f'{name} · {num} kbps'
    return name


def _parse_lrc_raw(raw: str) -> list[LyricLine]:
    result: list[LyricLine] = []
    if not raw:
        return result
    for line in raw.splitlines():
        matches = list(LRC_TIME_RE.finditer(line))
        if not matches:
            continue
        text = LRC_TIME_RE.sub('', line).strip()
        if not text:
            continue
        for m in matches:
            minute = int(m.group(1))
            sec = int(m.group(2))
            frac = m.group(3) or '0'
            if len(frac) == 1:
                frac_ms = int(frac) * 100
            elif len(frac) == 2:
                frac_ms = int(frac) * 10
            else:
                frac_ms = int(frac[:3])
            start_ms = minute * 60_000 + sec * 1000 + frac_ms
            result.append(LyricLine(start_ms=start_ms, end_ms=start_ms + 4000, text=text))

    result.sort(key=lambda item: item.start_ms)
    for idx, item in enumerate(result):
        if idx + 1 < len(result):
            item.end_ms = max(item.start_ms + 200, result[idx + 1].start_ms)
        else:
            item.end_ms = item.start_ms + 5000
    return result


def parse_lrc(raw_lrc: str, translation_lrc: str | None = None, filter_metadata: bool = True) -> list[LyricLine]:
    lines = _parse_lrc_raw(raw_lrc)
    if translation_lrc:
        trans = _parse_lrc_raw(translation_lrc)
        for line in lines:
            candidates = [t for t in trans if abs(t.start_ms - line.start_ms) <= 350]
            if candidates:
                best = min(candidates, key=lambda t: abs(t.start_ms - line.start_ms))
                if best.text and best.text != '//':
                    line.translation = best.text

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
