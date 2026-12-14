"""Linux 端本地 Bridge 服务零依赖 HTTP 客户端（插件管理、聚合搜索、音源与歌词解析）。"""

from __future__ import annotations

import json
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

from .models import Song, format_quality_label


class BridgeClient:
    def __init__(self, base_url: str = 'http://127.0.0.1:4318') -> None:
        self.base_url = base_url.rstrip('/')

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

    def set_base_url(self, base_url: str) -> str:
        clean = base_url.strip().rstrip('/')
        self.base_url = clean or 'http://127.0.0.1:4318'
        return self.base_url

    def fetch_recommend(self) -> list[Song]:
        try:
            data = self._request_json('GET', '/api/recommend')
        except Exception:
            return []
        songs: list[Song] = []
        for item in data.get('tracks', []):
            artists_raw = item.get('artists')
            if isinstance(artists_raw, list):
                artist_text = ' / '.join(str(a.get('name', '')) for a in artists_raw if a.get('name')) or '未知歌手'
            else:
                artist_text = str(artists_raw or '未知歌手')
            songs.append(
                Song(
                    id=str(item.get('id', '')),
                    source_id=str(item.get('sourceId', 'plugin')),
                    title=str(item.get('title', '')),
                    artist_text=artist_text,
                    duration_ms=int(item.get('durationMs') or 0),
                    cover_url=item.get('coverUrl'),
                )
            )
        return songs

    def list_plugins(self) -> list[dict[str, Any]]:
        try:
            return list(self._request_json('GET', '/api/plugins').get('plugins', []))
        except Exception:
            return []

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
                artists_raw = item.get('artists')
                if isinstance(artists_raw, list):
                    artist_text = ' / '.join(str(a.get('name', '')) for a in artists_raw if a.get('name')) or '未知歌手'
                else:
                    artist_text = str(artists_raw or '未知歌手')
                songs.append(
                    Song(
                        id=str(item.get('id', '')),
                        source_id=source_id,
                        title=str(item.get('title', '')),
                        artist_text=artist_text,
                        duration_ms=int(item.get('durationMs') or 0),
                        cover_url=item.get('coverUrl'),
                    )
                )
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

    def resolve_lyrics(self, song: Song) -> tuple[str | None, str | None]:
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
            return lyr.get('lrc'), lyr.get('translation')
        except Exception:
            return None, None
