"""Linux 端本地 Bridge 服务零依赖 HTTP 客户端（插件、洛雪脚本、推荐搜索、音频歌词评论与跨端同步）。"""

from __future__ import annotations

import json
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

from .models import CommentItem, Song, format_quality_label


class BridgeClient:
    def __init__(self, base_url: str = 'http://127.0.0.1:4318') -> None:
        self.base_url = base_url.rstrip('/')

    def set_base_url(self, base_url: str) -> str:
        clean = base_url.strip().rstrip('/')
        self.base_url = clean or 'http://127.0.0.1:4318'
        return self.base_url

    def _request_json(self, method: str, path: str, payload: dict[str, Any] | None = None) -> dict[str, Any]:
        data = json.dumps(payload).encode('utf-8') if payload is not None else None
        headers = {'Content-Type': 'application/json'} if data is not None else {}
        req = urllib.request.Request(f'{self.base_url}{path}', data=data, headers=headers, method=method)
        with urllib.request.urlopen(req, timeout=15) as resp:
            return json.loads(resp.read().decode('utf-8'))

    def check_health(self) -> bool:
        try:
            res = self._request_json('GET', '/api/health')
            return bool(res.get('ok'))
        except (urllib.error.URLError, TimeoutError, ValueError):
            return False

    def list_plugins(self) -> list[dict[str, Any]]:
        try:
            return list(self._request_json('GET', '/api/plugins').get('plugins', []))
        except Exception:
            return []

    def set_plugin_mode(self, plugin_id: str, mode: str) -> bool:
        try:
            encoded = urllib.parse.quote(plugin_id, safe='')
            self._request_json('PATCH', f'/api/plugins/{encoded}/mode', {'mode': mode})
            return True
        except Exception:
            return False

    def install_plugin_zip(self, zip_path: str) -> bool:
        raw = Path(zip_path).read_bytes()
        req = urllib.request.Request(
            f'{self.base_url}/api/plugins/install-zip',
            data=raw,
            headers={'Content-Type': 'application/octet-stream'},
            method='POST',
        )
        try:
            with urllib.request.urlopen(req, timeout=25) as resp:
                return resp.status == 200
        except Exception:
            return False

    def install_lx_script(self, code: str, filename: str = 'custom-lx.js') -> bool:
        try:
            self._request_json('POST', '/api/lx-sources', {'code': code, 'filename': filename})
            return True
        except Exception:
            return False

    def _parse_song(self, item: dict[str, Any], fallback_source: str) -> Song:
        artists_raw = item.get('artists')
        if isinstance(artists_raw, list):
            artist_text = ' / '.join(str(a.get('name', '')) for a in artists_raw if isinstance(a, dict) and a.get('name')) or '未知歌手'
        else:
            artist_text = str(artists_raw or '未知歌手')
        return Song(
            id=str(item.get('id', '')),
            source_id=str(item.get('sourceId') or fallback_source),
            title=str(item.get('title', '')),
            artist_text=artist_text,
            duration_ms=int(item.get('durationMs') or 0),
            cover_url=item.get('coverUrl'),
        )

    def fetch_recommend(self) -> list[Song]:
        try:
            data = self._request_json('GET', '/api/recommend')
            return [self._parse_song(item, 'plugin') for item in data.get('tracks', [])]
        except Exception:
            return []

    def aggregate_search_songs(self, keyword: str) -> list[Song]:
        data = self._request_json(
            'POST',
            '/api/aggregate/search',
            {'keyword': keyword, 'type': 'songs', 'limit': 25, 'offset': 0},
        )
        songs: list[Song] = []
        for bucket in data.get('results', []):
            source_id = str(bucket.get('sourceId', 'plugin'))
            for item in bucket.get('items', []):
                songs.append(self._parse_song(item, source_id))
        return songs

    def resolve_audio(self, song: Song, quality: str = 'lossless') -> tuple[str, str] | None:
        try:
            res = self._request_json(
                'POST',
                '/api/playback/resolve',
                {
                    'song': {
                        'id': song.id,
                        'sourceId': song.source_id,
                        'title': song.title,
                        'artists': song.artist_text,
                        'durationMs': song.duration_ms,
                    },
                    'quality': quality,
                },
            )
            audio = res.get('audio') or {}
            url = audio.get('url')
            if not url:
                return None
            label = format_quality_label(str(audio.get('quality') or quality), audio.get('bitrate'))
            return str(url), label
        except Exception:
            return None

    def resolve_lyrics(self, song: Song) -> tuple[str | None, str | None, str | None]:
        try:
            res = self._request_json(
                'POST',
                '/api/lyrics/resolve',
                {
                    'song': {
                        'id': song.id,
                        'sourceId': song.source_id,
                        'title': song.title,
                        'artists': song.artist_text,
                        'durationMs': song.duration_ms,
                    },
                    'allowCommunityFallback': True,
                },
            )
            lyr = res.get('lyrics') or {}
            main_obj = lyr.get('main') if isinstance(lyr.get('main'), dict) else None
            lrc = main_obj.get('text') if main_obj and main_obj.get('text') else lyr.get('lrc')
            return lrc, lyr.get('translation'), lyr.get('romanization')
        except Exception:
            return None, None, None

    def fetch_comments(self, song: Song) -> list[CommentItem]:
        try:
            res = self._request_json(
                'POST',
                '/api/comments',
                {
                    'song': {
                        'id': song.id,
                        'sourceId': song.source_id,
                        'title': song.title,
                        'artists': song.artist_text,
                        'durationMs': song.duration_ms,
                    },
                    'limit': 20,
                    'offset': 0,
                },
            )
            items: list[CommentItem] = []
            for row in res.get('items', []):
                user = row.get('user') if isinstance(row.get('user'), dict) else {}
                items.append(
                    CommentItem(
                        id=str(row.get('id', '')),
                        nickname=str(user.get('nickname', '听友')),
                        content=str(row.get('content', '')),
                        liked_count=int(row.get('likedCount') or 0),
                    )
                )
            return items
        except Exception:
            return []

    def push_sync_snapshot(self, liked_songs: list[Song]) -> bool:
        snapshot = {
            'version': 1,
            'updatedAt': int(time.time() * 1000),
            'deviceId': 'linux-native',
            'likedSongs': [
                {'id': s.id, 'sourceId': s.source_id, 'title': s.title, 'artists': s.artist_text, 'durationMs': s.duration_ms}
                for s in liked_songs
            ],
            'playlists': [],
            'history': [],
            'preferences': {
                'preferredQuality': 'lossless',
                'alwaysHighestQuality': False,
                'preferSpatialAudio': False,
                'autoMixEnabled': True,
                'crossfadeSeconds': 4,
                'lyricsShowTranslation': True,
                'lyricsShowRomanization': True,
                'lyricsFilterMetadata': True,
                'lyricsFontScale': 1,
                'themeMode': 'dark',
                'volume': 0.85,
            },
            'pluginSources': [],
        }
        try:
            self._request_json('PUT', '/api/sync', {'snapshot': snapshot})
            return True
        except Exception:
            return False

    def pull_sync_liked_songs(self) -> list[Song]:
        try:
            res = self._request_json('GET', '/api/sync')
            snap = res.get('snapshot')
            if not isinstance(snap, dict):
                return []
            return [self._parse_song(item, 'sync') for item in snap.get('likedSongs', [])]
        except Exception:
            return []
