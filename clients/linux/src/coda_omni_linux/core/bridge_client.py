"""Linux 端本地 Bridge 服务零依赖 HTTP 客户端（插件、洛雪脚本、推荐搜索、音频歌词评论与跨端同步）。"""

from __future__ import annotations

import json
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

from .models import CommentItem, Song
from .quality import ResolvedAudio, TrackQualities, parse_track_qualities


class BridgeClient:
    def __init__(self, base_url: str = 'http://127.0.0.1:4318') -> None:
        self.base_url = base_url.rstrip('/')
        self._profiles: dict[str, dict[str, Any]] = {}

    def set_base_url(self, base_url: str) -> str:
        clean = base_url.strip().rstrip('/')
        self.base_url = clean or 'http://127.0.0.1:4318'
        self._profiles = {}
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
            plugins = list(self._request_json('GET', '/api/plugins').get('plugins', []))
        except Exception:
            plugins = []
        self._profiles = {
            source['id']: source['profile']
            for plugin in plugins
            if plugin.get('mode') != 'disabled' and plugin.get('active') is not False
            for source in (plugin.get('manifest') or {}).get('sources') or []
            if isinstance(source, dict) and isinstance(source.get('id'), str) and isinstance(source.get('profile'), dict)
        }
        return plugins

    def set_plugin_mode(self, plugin_id: str, mode: str) -> bool:
        try:
            encoded = urllib.parse.quote(plugin_id, safe='')
            self._request_json('PATCH', f'/api/plugins/{encoded}/mode', {'mode': mode})
            return True
        except Exception:
            return False

    def uninstall_plugin(self, plugin_id: str) -> bool:
        try:
            encoded = urllib.parse.quote(plugin_id, safe='')
            self._request_json('DELETE', f'/api/plugins/{encoded}')
            return True
        except Exception:
            return False

    def toggle_platform(self, source_id: str, enabled: bool) -> bool:
        try:
            encoded = urllib.parse.quote(source_id, safe='')
            self._request_json('PATCH', f'/api/platforms/{encoded}/toggle', {'enabled': enabled})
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
            data=item.get('data'),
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

    @staticmethod
    def _song_payload(song: Song) -> dict[str, Any]:
        payload: dict[str, Any] = {
            'id': song.id,
            'sourceId': song.source_id,
            'title': song.title,
            'artists': song.artist_text,
            'durationMs': song.duration_ms,
        }
        if song.data is not None:
            payload['data'] = song.data
        return payload

    def fetch_track_qualities(self, song: Song) -> TrackQualities:
        try:
            result = self._request_json('POST', '/api/playback/qualities', {'song': self._song_payload(song)})
        except (OSError, ValueError):
            result = {}
        return parse_track_qualities(result, song.source_id, self._profiles.get(song.source_id))

    def resolve_audio(
        self, song: Song, quality: str | None = None, *, allow_downgrade: bool = True
    ) -> ResolvedAudio | None:
        try:
            payload: dict[str, Any] = {
                'song': self._song_payload(song),
                'allowCrossSourceFallback': False,
                'allowQualityDowngrade': allow_downgrade,
            }
            if quality:
                payload['quality'] = quality
            res = self._request_json('POST', '/api/playback/resolve', payload)
            audio = res.get('audio') or {}
            if res.get('sourceId', song.source_id) != song.source_id or res.get('status') == 'unavailable':
                return None
            is_trial = bool(
                res.get('status') == 'trial_only'
                or audio.get('isTrial')
                or audio.get('trial')
                or audio.get('isPreview')
            )
            if not allow_downgrade and is_trial:
                return None
            proxied = audio.get('proxiedUrl')
            if isinstance(proxied, str) and proxied:
                url = proxied if proxied.startswith('http') else f'{self.base_url}{proxied}'
            else:
                url = audio.get('url')
            if not url:
                return None
            bitrate = audio.get('bitrate')
            logical = str(audio.get('quality') or '').strip()
            actual = str(audio.get('actualQuality') or audio.get('actual_quality') or '').strip()
            return ResolvedAudio(
                str(url),
                logical,
                bitrate if isinstance(bitrate, (float, int)) else None,
                actual_quality=actual,
                is_trial=is_trial,
            )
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

    def fetch_comments_with_total(self, song: Song, sort: str = 'hot') -> tuple[list[CommentItem], int]:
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
                    'sort': sort,
                    'limit': 25,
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
                        time_label=str(row.get('timeStr') or ''),
                        avatar_url=user.get('avatarUrl') or None,
                    )
                )
            raw_total = res.get('total')
            total = int(raw_total) if isinstance(raw_total, (int, float)) and raw_total > 0 else len(items)
            return items, total
        except Exception:
            return [], 0

    def fetch_comments(self, song: Song, sort: str = 'hot') -> list[CommentItem]:
        items, _ = self.fetch_comments_with_total(song, sort=sort)
        return items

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
                'lyricsFilterMetadata': False,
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

    def get_auth_summary(self) -> list[dict[str, Any]]:
        try:
            return list(self._request_json('GET', '/api/auth/summary').get('platforms', []))
        except Exception:
            return []

    def create_qr_login(self, source_id: str, channel: str | None = None) -> dict[str, Any]:
        encoded = urllib.parse.quote(source_id, safe='')
        payload: dict[str, Any] = {'channel': channel} if channel else {}
        return self._request_json('POST', f'/api/sources/{encoded}/auth/qr/create', payload)

    def poll_qr_login(self, source_id: str, key: str) -> dict[str, Any]:
        encoded = urllib.parse.quote(source_id, safe='')
        return self._request_json('POST', f'/api/sources/{encoded}/auth/qr/poll', {'key': key})

    def cancel_qr_login(self, source_id: str, key: str) -> None:
        try:
            encoded = urllib.parse.quote(source_id, safe='')
            self._request_json('POST', f'/api/sources/{encoded}/auth/qr/cancel', {'key': key})
        except Exception:
            pass

    def send_sms_code(self, source_id: str, phone: str, country_code: str = '86') -> bool:
        try:
            encoded = urllib.parse.quote(source_id, safe='')
            self._request_json(
                'POST',
                f'/api/sources/{encoded}/auth/sms/send',
                {'phone': phone.strip(), 'countryCode': country_code.strip() or '86'},
            )
            return True
        except Exception:
            return False

    def sms_login(self, source_id: str, phone: str, code: str, country_code: str = '86') -> dict[str, Any]:
        encoded = urllib.parse.quote(source_id, safe='')
        return self._request_json(
            'POST',
            f'/api/sources/{encoded}/auth/sms/login',
            {'phone': phone.strip(), 'code': code.strip(), 'countryCode': country_code.strip() or '86'},
        )

    def cookie_login(self, source_id: str, cookie: str) -> dict[str, Any]:
        encoded = urllib.parse.quote(source_id, safe='')
        return self._request_json('POST', f'/api/sources/{encoded}/auth/cookie', {'cookie': cookie.strip()})

    def logout_auth(self, source_id: str) -> None:
        try:
            encoded = urllib.parse.quote(source_id, safe='')
            self._request_json('POST', f'/api/sources/{encoded}/auth/logout', {})
        except Exception:
            pass

    def fetch_source_library_liked(self, source_id: str) -> list[Song]:
        try:
            encoded = urllib.parse.quote(source_id, safe='')
            res = self._request_json('GET', f'/api/sources/{encoded}/library')
            return [self._parse_song(item, source_id) for item in res.get('likedSongs', [])]
        except Exception:
            return []

    def get_bootstrap(self, refresh: bool = False) -> dict[str, Any]:
        try:
            path = '/api/bootstrap?refresh=1' if refresh else '/api/bootstrap'
            return self._request_json('GET', path)
        except Exception:
            return {'configured': False, 'discoveryMode': 'community', 'availablePlatforms': []}

    def get_plugin_update_status(self) -> dict[str, Any]:
        try:
            return self._request_json('GET', '/api/plugins/update-status')
        except Exception:
            return {'state': 'idle', 'blocking': False, 'message': ''}

    def trigger_force_plugin_update(self) -> dict[str, Any]:
        return self._request_json('POST', '/api/plugins/force-update', {'refresh': True})

    def set_bootstrap_config(self, repo_url: str, reset: bool = False) -> dict[str, Any]:
        return self._request_json('POST', '/api/bootstrap/config', {'repoUrl': repo_url, 'reset': reset})

    def connect_bootstrap_platforms(
        self,
        ids: list[str],
        force: bool = False,
        accept_disclaimer: bool = False,
    ) -> dict[str, Any]:
        return self._request_json(
            'POST',
            '/api/bootstrap/connect',
            {'ids': ids, 'force': force, 'acceptDisclaimer': accept_disclaimer},
        )

    def fetch_plugin_repo(self, repo_url: str) -> dict[str, Any]:
        self._request_json('POST', '/api/plugin-repos', {'url': repo_url})
        encoded = urllib.parse.quote(repo_url, safe='')
        return dict(self._request_json('GET', f'/api/plugin-repos/fetch?url={encoded}').get('feed', {}))

    def install_plugin_url(self, plugin_url: str, sha256: str | None = None) -> bool:
        try:
            payload: dict[str, Any] = {'url': plugin_url}
            if sha256:
                payload['sha256'] = sha256
            self._request_json('POST', '/api/plugins/install-url', payload)
            return True
        except Exception:
            return False

    def check_update(self, platform: str = 'linux', current_version: str = '0.1.22') -> dict[str, Any]:
        try:
            q = urllib.parse.urlencode({'platform': platform, 'currentVersion': current_version})
            return self._request_json('GET', f'/api/update/check?{q}')
        except Exception:
            return {
                'ok': False,
                'hasUpdate': False,
                'latestVersion': current_version,
                'message': '暂时无法连接本地更新网关，请稍后重试。',
            }

    def hot_refresh(self) -> str:
        try:
            res = self._request_json('POST', '/api/update/hot-refresh', {})
            return str(res.get('message') or '已完成配置与音源规则热刷新')
        except Exception:
            return '热刷新失败：本地桥接引擎未就绪。'

    def get_network_proxy(self) -> dict[str, Any]:
        try:
            return self._request_json('GET', '/api/network/proxy')
        except Exception:
            return {'ok': False, 'config': {'mode': 'system', 'protocol': 'http', 'host': '127.0.0.1', 'port': 7890, 'scope': 'overseas'}}

    def save_network_proxy(self, payload: dict[str, Any]) -> dict[str, Any]:
        return self._request_json('PUT', '/api/network/proxy', payload)

    def test_network_proxy(self, payload: dict[str, Any] | None = None) -> dict[str, Any]:
        return self._request_json('POST', '/api/network/proxy/test', payload or {})

    def password_login(self, source_id: str, phone: str, password: str, country_code: str = '86') -> dict[str, Any]:
        encoded = urllib.parse.quote(source_id, safe='')
        return self._request_json(
            'POST',
            f'/api/sources/{encoded}/auth/password',
            {'phone': phone.strip(), 'password': password, 'countryCode': country_code.strip() or '86'},
        )
