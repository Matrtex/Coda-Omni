"""Linux 原生端核心领域模型、歌词同步、队列状态机与听歌报告单元测试。"""

from __future__ import annotations

import time
import unittest

from coda_omni_linux.audio_engine import NativeGStreamerEngine
from coda_omni_linux.models import (
    ListeningRecord,
    Song,
    build_listening_report,
    find_active_lyric_index,
    format_duration,
    format_quality_label,
    parse_lrc,
)


class LinuxCoreParityTest(unittest.TestCase):
    def test_format_helpers(self) -> None:
        self.assertEqual(format_duration(245_000), '4:05')
        self.assertEqual(format_quality_label('lossless', 935_088), '无损 · 935.1 kbps')
        self.assertEqual(format_quality_label('exhigh', 320_000), '极高 · 320 kbps')

    def test_lyrics_parse_and_cursor(self) -> None:
        lines = parse_lrc(
            '[00:00.00]作词：林夕\n[00:10.00]第一句正文\n[00:16.00]第二句正文\n[00:22.00]第三句正文\n[00:28.00]第四句正文',
            '[00:10.05]First line',
        )
        self.assertEqual(len(lines), 4)
        self.assertEqual(lines[0].text, '第一句正文')
        self.assertEqual(lines[0].translation, 'First line')
        self.assertEqual(find_active_lyric_index(lines, 17_000), 1)

    def test_queue_and_report(self) -> None:
        s1 = Song(id='1', source_id='local', title='夜曲', artist_text='周杰伦')
        s2 = Song(id='2', source_id='local', title='海浪', artist_text='落日飞车')
        engine = NativeGStreamerEngine()
        engine.set_queue([s1, s2], 0)
        self.assertEqual(engine.current_song, s1)
        self.assertEqual(engine.move_next(), s2)
        self.assertEqual(engine.move_next(), s1)

        report = build_listening_report(
            [ListeningRecord(song_key=s1.song_key, song=s1, played_at_ms=int(time.time() * 1000), listened_ms=240_000)]
        )
        self.assertEqual(report.total_plays, 1)
        self.assertEqual(report.total_minutes, 4)


if __name__ == '__main__':
    unittest.main()
