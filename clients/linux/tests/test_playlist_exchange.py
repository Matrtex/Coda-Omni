"""Linux 共享歌单 JSON 协议单元测试：验证统一 v1、cloud+大整数、URL/递归防泄漏、16 MiB 边界与坏文件保护。"""

from __future__ import annotations

import json
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'clients' / 'linux' / 'src'))

from coda_omni_linux.core.playlist_exchange import (  # noqa: E402
    PLAYLIST_EXCHANGE_MAX_BYTES,
    PLAYLIST_EXCHANGE_SCHEMA,
    PLAYLIST_EXCHANGE_VERSION,
    decode_playlist_exchange,
    encode_all_playlists,
    encode_single_playlist,
    merge_playlists,
)

FIXTURES = ROOT / 'core' / 'fixtures' / 'playlist-exchange'


def read_fixture(name: str) -> str:
    return (FIXTURES / name).read_text(encoding='utf-8')


class TestLinuxPlaylistExchange(unittest.TestCase):
    def test_v1_single_and_all_roundtrip(self) -> None:
        single = decode_playlist_exchange(read_fixture('v1-single-mixed.json'))
        self.assertEqual(len(single), 1)
        self.assertEqual(
            [s.song_key for s in single[0].songs],
            ['source-alpha:1001', 'source-beta:1001', 'local:local-track-7'],
        )
        encoded_single = encode_single_playlist(single[0], 1735344000000)
        parsed = json.loads(encoded_single)
        self.assertEqual(parsed['schema'], PLAYLIST_EXCHANGE_SCHEMA)
        self.assertEqual(parsed['schemaVersion'], PLAYLIST_EXCHANGE_VERSION)
        self.assertEqual(parsed['kind'], 'playlist')
        self.assertEqual(
            [s.song_key for s in decode_playlist_exchange(encoded_single)[0].songs],
            ['source-alpha:1001', 'source-beta:1001', 'local:local-track-7'],
        )

        all_lists = decode_playlist_exchange(read_fixture('v1-all-playlists.json'))
        self.assertEqual(len(all_lists), 2)
        encoded_all = encode_all_playlists(all_lists, 1735344500000)
        self.assertEqual(json.loads(encoded_all)['kind'], 'playlists')
        self.assertEqual(len(decode_playlist_exchange(encoded_all)), 2)

    def test_cloud_bigint_and_leak_sanitization(self) -> None:
        cloud_lists = decode_playlist_exchange(read_fixture('v1-cloud-bigint-edge.json'))
        self.assertEqual(len(cloud_lists), 1)
        self.assertEqual(
            [s.song_key for s in cloud_lists[0].songs],
            [
                'source-alpha:9007199254740993',
                'cloud:source-alpha:9007199254740993',
                'source-beta:18446744073709551615',
            ],
        )
        reencoded = encode_single_playlist(cloud_lists[0], 1735345000000)
        redecoded = decode_playlist_exchange(reencoded)
        self.assertEqual(
            [s.song_key for s in redecoded[0].songs],
            [s.song_key for s in cloud_lists[0].songs],
        )

        leaks = decode_playlist_exchange(read_fixture('legacy-bigint-and-leaks.json'))
        self.assertEqual(leaks[0].songs[0].id, '9007199254740993')
        self.assertEqual(leaks[0].songs[1].id, '18446744073709551615')
        self.assertEqual(leaks[0].songs[1].cover_url, 'https://example.invalid/covers/clean.jpg?param=300y300')
        exported = encode_all_playlists(leaks, 1735348000000)
        for forbidden in (
            'user:pass@', 'X-Amz-Signature', 'vkey=', 'Users', '/Users/alice',
            '/storage/emulated', 'eyJhbGciOiJIUzI1NiJ9', '/api/proxy/', 'sig=deadbeef',
            'stream.flac', 'emptyAfterStrip',
        ):
            self.assertNotIn(forbidden, exported)
        self.assertIn('param=300y300', exported)

    def test_legacy_merge_idempotency_and_sanitization(self) -> None:
        base = decode_playlist_exchange(read_fixture('v1-single-mixed.json'))
        wpf = decode_playlist_exchange(read_fixture('legacy-wpf-playlists.json'))
        web = decode_playlist_exchange(read_fixture('legacy-web-local-playlists.json'))
        android_legacy = decode_playlist_exchange(read_fixture('legacy-android-array.json'))

        merged = merge_playlists(base, wpf + web + android_legacy, 1735346000000)
        self.assertEqual(len(merged.playlists), 2)
        self.assertEqual(merged.playlists[0].title, '夜航混合歌单')
        self.assertEqual(
            [s.song_key for s in merged.playlists[0].songs],
            ['source-alpha:1001', 'source-beta:1001', 'local:local-track-7', 'local:win-local-9', 'source-delta:3003'],
        )

        exported = encode_all_playlists(merged.playlists, 1735346000000)
        for forbidden in (
            'SESSION=secret', 'SUQzAwAAAA==', 'should-be-removed', 'tok-123',
            'ticket=', 'private.flac', 'stream.mp3', 'secret.flac', 'content://',
        ):
            self.assertNotIn(forbidden, exported)

        again = merge_playlists(merged.playlists, wpf + web + android_legacy, 1735347000000)
        self.assertEqual(again.added_playlists, 0)
        self.assertEqual(again.merged_playlists, 0)
        self.assertEqual(again.added_songs, 0)

    def test_invalid_cases_and_16mib_boundary(self) -> None:
        invalid = json.loads(read_fixture('invalid-cases.json'))
        for case in invalid['cases']:
            with self.subTest(case=case['name']):
                with self.assertRaises(Exception):
                    decode_playlist_exchange(case['raw'])
        deep = '[' * 70 + ']' * 70
        with self.assertRaises(ValueError):
            decode_playlist_exchange(deep)

        prefix = '{"schema":"coda-omni.playlist-exchange","schemaVersion":1,"kind":"playlist","exportedAt":1,"playlists":[{"id":"p","title":"big","description":"'
        suffix = '","songs":[]}]}'
        exact_pad = PLAYLIST_EXCHANGE_MAX_BYTES - len(prefix.encode('utf-8')) - len(suffix.encode('utf-8'))
        exact_payload = prefix + ('a' * exact_pad) + suffix
        self.assertEqual(len(exact_payload.encode('utf-8')), PLAYLIST_EXCHANGE_MAX_BYTES)
        self.assertEqual(len(decode_playlist_exchange(exact_payload)), 1)
        with self.assertRaises(ValueError):
            decode_playlist_exchange(prefix + ('a' * (exact_pad + 1)) + suffix)

    def test_custom_cover_roundtrip_and_total_budget(self) -> None:
        custom = decode_playlist_exchange(read_fixture('v1-custom-cover.json'))
        self.assertEqual(len(custom), 1)
        self.assertIsNotNone(custom[0].cover_image)
        self.assertEqual(custom[0].cover_image.width, 64)
        reencoded = encode_single_playlist(custom[0], 1735349600000)
        redecoded = decode_playlist_exchange(reencoded)
        self.assertEqual(redecoded[0].cover_image, custom[0].cover_image)

        import base64
        import struct
        import zlib

        def chunk(ctype: bytes, data: bytes) -> bytes:
            return struct.pack('>I', len(data)) + ctype + data + struct.pack('>I', zlib.crc32(ctype + data) & 0xFFFFFFFF)

        w = h = 192
        raw_rows = bytearray()
        for y in range(h):
            raw_rows.append(0)
            for x in range(w):
                raw_rows.extend(((x * 255) // w, (y * 255) // h, ((x + y) * 127) // (w + h)))
        ihdr = struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)
        valid_big_png = (
            b'\x89PNG\r\n\x1a\n'
            + chunk(b'IHDR', ihdr)
            + chunk(b'IDAT', zlib.compress(bytes(raw_rows), 0))
            + chunk(b'IEND', b'')
        )
        self.assertGreater(len(valid_big_png), 100 * 1024)
        big_b64 = base64.b64encode(valid_big_png).decode('ascii')
        over_budget = {
            'schema': PLAYLIST_EXCHANGE_SCHEMA,
            'schemaVersion': PLAYLIST_EXCHANGE_VERSION,
            'kind': 'playlists',
            'exportedAt': 1,
            'playlists': [
                {
                    'id': f'p-{i}',
                    'title': f'预算-{i}',
                    'coverImage': {'mimeType': 'image/png', 'width': w, 'height': h, 'dataBase64': big_b64},
                    'songs': [],
                }
                for i in range(40)
            ],
        }
        with self.assertRaises(ValueError):
            decode_playlist_exchange(json.dumps(over_budget))

    def test_missing_pillow_fails_closed_without_mutating_existing(self) -> None:
        import builtins
        from unittest import mock

        existing = decode_playlist_exchange(read_fixture('v1-single-mixed.json'))
        snapshot = list(existing)
        raw_cover = read_fixture('v1-custom-cover.json')
        real_import = builtins.__import__

        def blocked_pil_import(name, globals=None, locals=None, fromlist=(), level=0):
            if name == 'PIL' or name.startswith('PIL.'):
                raise ImportError('simulated missing Pillow')
            return real_import(name, globals, locals, fromlist, level)

        with mock.patch('builtins.__import__', side_effect=blocked_pil_import):
            with self.assertRaisesRegex(ValueError, 'Pillow'):
                decode_playlist_exchange(raw_cover)
        self.assertEqual(existing, snapshot)


if __name__ == '__main__':
    unittest.main()
