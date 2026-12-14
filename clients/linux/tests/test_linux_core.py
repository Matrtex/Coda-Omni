"""Linux 原生端全量单元测试：覆盖 YRC/TTML 逐字解析、队列、报告、MPRIS 控制器及标准库 HTTP 服务器真端到端联调。"""

from __future__ import annotations

import json
import threading
import time
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from coda_omni_linux.audio_engine import NativeGStreamerEngine
from coda_omni_linux.bridge_client import BridgeClient
from coda_omni_linux.models import (
    ListeningRecord,
    Song,
    build_listening_report,
    find_active_lyric_index,
    format_duration,
    format_quality_label,
    parse_lrc,
)
from coda_omni_linux.mpris_service import MprisController


class LinuxCoreParityTest(unittest.TestCase):
    def test_format_helpers(self) -> None:
        self.assertEqual(format_duration(245_000), '4:05')
        self.assertEqual(format_quality_label('lossless', 935_088), '无损 · 935.1 kbps')
        self.assertEqual(format_quality_label('exhigh', 320_000), '极高 · 320 kbps')

    def test_lrc_yrc_ttml_and_cursor(self) -> None:
        lines = parse_lrc(
            '[00:00.00]作词：林夕\n[00:10.00]第一句正文\n[00:16.00]第二句正文\n[00:22.00]第三句正文\n[00:28.00]第四句正文',
            '[00:10.05]First line',
        )
        self.assertEqual(len(lines), 4)
        self.assertEqual(lines[0].text, '第一句正文')
        self.assertEqual(lines[0].translation, 'First line')
        self.assertEqual(find_active_lyric_index(lines, 17_000), 1)

        yrc = parse_lrc('[1000,2000](1000,500,0)春(1500,500,0)风')
        self.assertEqual(len(yrc), 1)
        self.assertEqual(yrc[0].text, '春风')
        self.assertEqual(len(yrc[0].words), 2)

        ttml = parse_lrc(
            '<tt><body><div><p begin="00:02.000" end="00:05.000" ttm:agent="v2">'
            '<span begin="00:02.000" end="00:03.000">夜</span><span begin="00:03.000" end="00:05.000">曲</span>'
            '<span ttm:role="x-translation">Nocturne</span>'
            '<span ttm:role="x-roman">ye qu</span></p></div></body></tt>'
        )
        self.assertEqual(len(ttml), 1)
        self.assertEqual(ttml[0].text, '夜曲')
        self.assertEqual(ttml[0].translation, 'Nocturne')
        self.assertEqual(ttml[0].romanization, 'ye qu')
        self.assertTrue(ttml[0].is_secondary_agent)

    def test_queue_report_and_mpris(self) -> None:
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

        mpris = MprisController(lambda: None, lambda: None, lambda: None)
        mpris.update_state('夜曲', '周杰伦', True)

    def test_bridge_client_end_to_end_http(self) -> None:
        state: dict[str, str] = {'sync': '{"snapshot":null}'}

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: object) -> None:
                return

            def _send(self, code: int, body: str) -> None:
                raw = body.encode('utf-8')
                self.send_response(code)
                self.send_header('Content-Type', 'application/json; charset=utf-8')
                self.send_header('Content-Length', str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)

            def do_GET(self) -> None:
                if self.path == '/api/health':
                    self._send(200, '{"ok":true}')
                elif self.path == '/api/recommend':
                    self._send(200, '{"tracks":[{"id":"rec1","sourceId":"p1","title":"Linux测试曲","artists":[{"name":"歌手A"}],"durationMs":200000}]}')
                elif self.path == '/api/sync':
                    self._send(200, state['sync'])
                else:
                    self._send(200, '{"plugins":[]}')

            def do_POST(self) -> None:
                length = int(self.headers.get('Content-Length', '0'))
                _ = self.rfile.read(length)
                if self.path == '/api/aggregate/search':
                    self._send(200, '{"results":[{"sourceId":"p1","items":[{"id":"s1","title":"搜索结果","artists":[{"name":"歌手B"}]}]}]}')
                elif self.path == '/api/playback/resolve':
                    self._send(200, '{"audio":{"url":"https://example.invalid/s1.flac","quality":"lossless","bitrate":960000}}')
                elif self.path == '/api/lyrics/resolve':
                    self._send(200, '{"lyrics":{"lrc":"[00:01.00]Linux真实联调歌词"}}')
                elif self.path == '/api/comments':
                    self._send(200, '{"items":[{"id":"c1","content":"清澈透亮","likedCount":18,"user":{"nickname":"企鹅用户"}}]}')
                else:
                    self._send(200, '{"ok":true}')

            def do_PUT(self) -> None:
                length = int(self.headers.get('Content-Length', '0'))
                state['sync'] = self.rfile.read(length).decode('utf-8')
                self._send(200, '{"ok":true}')

            def do_PATCH(self) -> None:
                self._send(200, '{"ok":true}')

        server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            client = BridgeClient(f'http://127.0.0.1:{server.server_address[1]}')
            self.assertTrue(client.check_health())
            rec = client.fetch_recommend()
            self.assertEqual(rec[0].title, 'Linux测试曲')
            searched = client.aggregate_search_songs('demo')
            self.assertEqual(searched[0].title, '搜索结果')
            audio = client.resolve_audio(searched[0])
            self.assertIsNotNone(audio)
            lrc, _, _ = client.resolve_lyrics(searched[0])
            self.assertIn('Linux真实联调歌词', lrc or '')
            cmts = client.fetch_comments(searched[0])
            self.assertEqual(cmts[0].nickname, '企鹅用户')
            self.assertTrue(client.set_plugin_mode('p1', 'match-only'))
            self.assertTrue(client.install_lx_script('// lx'))
            self.assertTrue(client.push_sync_snapshot(rec))
            pulled = client.pull_sync_liked_songs()
            self.assertEqual(json.loads(state['sync'])['snapshot']['deviceId'], 'linux-native')
            self.assertEqual(pulled[0].title, 'Linux测试曲')
        finally:
            server.shutdown()
            server.server_close()


if __name__ == '__main__':
    unittest.main()
