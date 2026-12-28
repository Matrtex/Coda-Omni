"""Linux 原生端共享歌单 JSON（v1）协议编解码、旧格式兼容、混合来源去重合并与坏文件/敏感信息保护。"""

from __future__ import annotations

import json
import math
import time
from dataclasses import dataclass, field
from typing import Any

from .models import Song

PLAYLIST_EXCHANGE_SCHEMA = 'coda-omni.playlist-exchange'
PLAYLIST_EXCHANGE_VERSION = 1
PLAYLIST_EXCHANGE_MAX_BYTES = 16 * 1024 * 1024
PLAYLIST_EXCHANGE_MAX_DEPTH = 64

_SENSITIVE_KEYS = {
    'cookie', 'cookies', 'setcookie', 'authorization', 'auth', 'bearer', 'credential',
    'credentials', 'password', 'passwd', 'secret', 'session', 'sessionid', 'headers',
    'ticket', 'token', 'accesstoken', 'refreshtoken', 'authtoken', 'csrftoken', 'apikey',
    'privatekey', 'proxypassword', 'proxyusername', 'url', 'audiourl', 'streamurl',
    'playurl', 'proxiedurl', 'audio', 'audiodata', 'audiobase64', 'blob', 'bytes',
    'encryption', 'localpath', 'localuri', 'locallrcpath', 'filepath', 'path',
}


@dataclass
class LocalPlaylist:
    id: str
    title: str
    songs: list[Song] = field(default_factory=list)
    description: str = ''
    cover_url: str | None = None
    created_at: int = field(default_factory=lambda: int(time.time() * 1000))
    updated_at: int = 0

    def __post_init__(self) -> None:
        if self.updated_at <= 0:
            self.updated_at = self.created_at


@dataclass
class PlaylistMergeSummary:
    playlists: list[LocalPlaylist]
    added_playlists: int = 0
    merged_playlists: int = 0
    added_songs: int = 0


def _is_sensitive_key(key: str) -> bool:
    norm = ''.join(ch.lower() for ch in key if ch.isalnum())
    return (
        norm in _SENSITIVE_KEYS
        or norm.endswith(('cookie', 'cookies', 'password', 'secret', 'accesstoken', 'refreshtoken'))
    )


def _is_sensitive_value(value: str) -> bool:
    lower = value.lower()
    return any(
        token in lower for token in ('bearer ', 'ticket=', 'cookie=', 'access_token=', 'authorization=')
    ) or lower.startswith(('data:audio/', 'file://', 'content://'))


def _clean_text(raw: Any, max_len: int) -> str:
    if not isinstance(raw, str):
        return ''
    return ''.join(ch for ch in raw if ord(ch) >= 0x20 and ord(ch) != 0x7F)[:max_len].strip()


def sanitize_portable_cover_url(raw: Any) -> str | None:
    if not isinstance(raw, str):
        return None
    trimmed = raw.strip()
    if (
        not trimmed
        or len(trimmed) > 2048
        or '\\' in trimmed
        or any(ord(ch) < 0x20 or ord(ch) == 0x7F for ch in trimmed)
        or _is_sensitive_value(trimmed)
    ):
        return None
    lower = trimmed.lower()
    return trimmed if lower.startswith(('https://', 'http://')) else None


def _sanitize_value(raw: Any, depth: int = 0) -> Any:
    if depth > 12:
        return None
    if raw is None or isinstance(raw, bool):
        return raw
    if isinstance(raw, (int, float)):
        return raw if math.isfinite(raw) else None
    if isinstance(raw, str):
        return raw if len(raw) <= 4096 and not _is_sensitive_value(raw) else None
    if isinstance(raw, list):
        out = []
        for item in raw:
            cleaned = _sanitize_value(item, depth + 1)
            if cleaned is not None:
                out.append(cleaned)
        return out
    if isinstance(raw, dict):
        out_dict: dict[str, Any] = {}
        for k, v in raw.items():
            if not isinstance(k, str) or _is_sensitive_key(k):
                continue
            cleaned = _sanitize_value(v, depth + 1)
            if cleaned is not None:
                out_dict[k] = cleaned
        return out_dict
    return None


def _sanitize_data(raw: Any) -> dict[str, Any] | None:
    if not isinstance(raw, dict):
        return None
    cleaned = _sanitize_value(raw, 0)
    return cleaned if isinstance(cleaned, dict) and cleaned else None


def _normalize_dict(obj: dict[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for k, v in obj.items():
        if not k:
            continue
        camel = k[0].lower() + k[1:]
        if camel not in out:
            out[camel] = v
    return out


def _read_identity(obj: dict[str, Any], key: str, max_len: int) -> str:
    if key not in obj:
        raise ValueError(f'缺少标识字段: {key}')
    val = obj[key]
    if isinstance(val, bool):
        raise ValueError(f'非法标识字段类型: {key}')
    if isinstance(val, str):
        text = val.strip()
    elif isinstance(val, int):
        text = str(val)
    else:
        raise ValueError(f'非法标识字段类型: {key}')
    if (
        not text
        or text.lower() == 'null'
        or len(text) > max_len
        or any(ord(ch) < 0x20 or ord(ch) == 0x7F for ch in text)
    ):
        raise ValueError(f'非法标识字段值: {key}')
    return text


def _check_raw_limits(raw: str) -> str:
    if len(raw.encode('utf-8')) > PLAYLIST_EXCHANGE_MAX_BYTES:
        raise ValueError('歌单 JSON 文件超过 16 MB 限制')
    stripped = raw[1:] if raw.startswith('\ufeff') else raw
    depth = 0
    quoted = False
    escaped = False
    for ch in stripped:
        if escaped:
            escaped = False
        elif quoted and ch == '\\':
            escaped = True
        elif ch == '"':
            quoted = not quoted
        elif not quoted:
            if ch in '{[':
                depth += 1
                if depth > PLAYLIST_EXCHANGE_MAX_DEPTH:
                    raise ValueError('JSON 嵌套深度超过安全上限')
            elif ch in '}]':
                depth -= 1
                if depth < 0:
                    raise ValueError('JSON 括号不匹配')
    if depth != 0 or quoted:
        raise ValueError('JSON 结构不完整')
    return stripped


def _dedupe_songs(songs: list[Song]) -> list[Song]:
    seen: set[str] = set()
    out: list[Song] = []
    for song in songs:
        if song.song_key not in seen:
            seen.add(song.song_key)
            out.append(song)
    return out


def _song_to_portable(song: Song) -> dict[str, Any]:
    sid = _clean_text(song.id, 512)
    source_id = _clean_text(song.source_id, 128) or 'local'
    title = _clean_text(song.title, 512)
    if not sid or not title:
        raise ValueError('导出曲目缺少 id 或 title')
    out: dict[str, Any] = {'id': sid, 'sourceId': source_id, 'title': title}
    artist_text = _clean_text(song.artist_text, 512)
    if artist_text and artist_text != '未知歌手':
        parts = [p.strip() for p in artist_text.split('/') if p.strip()]
        if parts:
            out['artists'] = [{'name': name} for name in parts]
        out['artistText'] = artist_text
    album_name = _clean_text(song.album_name, 512)
    if album_name:
        out['album'] = {'name': album_name}
        out['albumName'] = album_name
    if song.duration_ms > 0:
        out['durationMs'] = int(song.duration_ms)
    cover = sanitize_portable_cover_url(song.cover_url)
    if cover:
        out['coverUrl'] = cover
    out['kind'] = 'local' if source_id.lower() == 'local' else 'song'
    extra = _sanitize_data(song.data)
    if extra:
        out['data'] = extra
    return out


def _playlist_to_portable(playlist: LocalPlaylist, fallback_now: int) -> dict[str, Any]:
    title = _clean_text(playlist.title, 100)
    if not title:
        raise ValueError('歌单标题不能为空')
    pid = _clean_text(playlist.id, 256) or f'linux-pl-{fallback_now}'
    out: dict[str, Any] = {
        'id': pid,
        'title': title,
        'createdAt': int(playlist.created_at if playlist.created_at > 0 else fallback_now),
        'updatedAt': int(playlist.updated_at if playlist.updated_at > 0 else fallback_now),
        'songs': [_song_to_portable(s) for s in _dedupe_songs(playlist.songs)],
    }
    desc = _clean_text(playlist.description, 2000)
    if desc:
        out['description'] = desc
    cover = sanitize_portable_cover_url(playlist.cover_url)
    if cover:
        out['coverUrl'] = cover
    return out


def encode_single_playlist(playlist: LocalPlaylist, exported_at: int | None = None) -> str:
    ts = int(exported_at if exported_at is not None else time.time() * 1000)
    payload = {
        'schema': PLAYLIST_EXCHANGE_SCHEMA,
        'schemaVersion': PLAYLIST_EXCHANGE_VERSION,
        'kind': 'playlist',
        'exportedAt': ts,
        'playlists': [_playlist_to_portable(playlist, ts)],
    }
    return json.dumps(payload, ensure_ascii=False, indent=2)


def encode_all_playlists(playlists: list[LocalPlaylist], exported_at: int | None = None) -> str:
    ts = int(exported_at if exported_at is not None else time.time() * 1000)
    payload = {
        'schema': PLAYLIST_EXCHANGE_SCHEMA,
        'schemaVersion': PLAYLIST_EXCHANGE_VERSION,
        'kind': 'playlists',
        'exportedAt': ts,
        'playlists': [_playlist_to_portable(pl, ts) for pl in playlists],
    }
    return json.dumps(payload, ensure_ascii=False, indent=2)


def _parse_song(raw: Any) -> Song:
    if not isinstance(raw, dict):
        raise ValueError('曲目条目必须为对象')
    obj = _normalize_dict(raw)
    source_id = _read_identity(obj, 'sourceId', 128)
    sid = _read_identity(obj, 'id', 512)
    if not isinstance(obj.get('title'), str):
        raise ValueError('曲目缺少标题')
    title = _clean_text(obj.get('title'), 512)
    if not title:
        raise ValueError('曲目标题不能为空')

    artist_names: list[str] = []
    raw_artists = obj.get('artists')
    if isinstance(raw_artists, list):
        for item in raw_artists:
            if isinstance(item, str):
                name = _clean_text(item, 256)
                if name:
                    artist_names.append(name)
            elif isinstance(item, dict):
                am = _normalize_dict(item)
                name = _clean_text(am.get('name'), 256)
                if name:
                    artist_names.append(name)
    elif isinstance(raw_artists, str):
        name = _clean_text(raw_artists, 256)
        if name:
            artist_names.append(name)

    artist_text = _clean_text(obj.get('artistText') or obj.get('artist'), 512)
    if not artist_text:
        artist_text = ' / '.join(artist_names) if artist_names else '未知歌手'

    album_name = _clean_text(obj.get('albumName'), 512)
    raw_album = obj.get('album')
    if not album_name:
        if isinstance(raw_album, str):
            album_name = _clean_text(raw_album, 512)
        elif isinstance(raw_album, dict):
            am = _normalize_dict(raw_album)
            album_name = _clean_text(am.get('name') or am.get('title'), 512)

    dur_raw = obj.get('durationMs')
    duration_ms = int(round(dur_raw)) if isinstance(dur_raw, (int, float)) and not isinstance(dur_raw, bool) and math.isfinite(dur_raw) and dur_raw > 0 else 0
    return Song(
        id=sid,
        source_id=source_id,
        title=title,
        artist_text=artist_text,
        album_name=album_name,
        duration_ms=duration_ms,
        cover_url=sanitize_portable_cover_url(obj.get('coverUrl')),
        local_path=None,
        local_lrc_path=None,
        data=_sanitize_data(obj.get('data')),
    )


def _parse_playlist_array(rows: list[Any], fallback_now: int) -> list[LocalPlaylist]:
    if not rows:
        return []
    first = rows[0]
    if not isinstance(first, dict):
        raise ValueError('列表元素必须为对象')
    first_norm = _normalize_dict(first)
    if 'songs' not in first_norm and 'tracks' not in first_norm:
        songs = _dedupe_songs([_parse_song(item) for item in rows])
        return [
            LocalPlaylist(
                id=f'linux-import-{fallback_now}',
                title='导入的歌曲',
                songs=songs,
                created_at=fallback_now,
                updated_at=fallback_now,
            )
        ]

    parsed: list[LocalPlaylist] = []
    for idx, item in enumerate(rows):
        if not isinstance(item, dict):
            raise ValueError('歌单条目必须为对象')
        obj = _normalize_dict(item)
        if obj.get('isCloud') is True:
            continue
        raw_title = obj.get('title') if 'title' in obj else obj.get('name')
        if not isinstance(raw_title, str) or any(ord(ch) < 0x20 or ord(ch) == 0x7F for ch in raw_title):
            raise ValueError('歌单缺少有效标题')
        title = raw_title.strip()
        if not title or len(title) > 100:
            raise ValueError('歌单标题为空或过长')
        raw_songs = obj.get('songs') if 'songs' in obj else obj.get('tracks')
        if not isinstance(raw_songs, list):
            raise ValueError(f'歌单「{title}」缺少有效的 songs 数组')
        songs = _dedupe_songs([_parse_song(s) for s in raw_songs])
        pid = _read_identity(obj, 'id', 256) if obj.get('id') is not None else f'linux-import-{fallback_now}-{idx}'
        created = obj.get('createdAt')
        created_at = int(created) if isinstance(created, int) and not isinstance(created, bool) and created >= 0 else fallback_now
        updated = obj.get('updatedAt')
        updated_at = int(updated) if isinstance(updated, int) and not isinstance(updated, bool) and updated >= 0 else created_at
        parsed.append(
            LocalPlaylist(
                id=pid,
                title=title,
                songs=songs,
                description=_clean_text(obj.get('description'), 2000),
                cover_url=sanitize_portable_cover_url(obj.get('coverUrl')),
                created_at=created_at,
                updated_at=updated_at,
            )
        )
    return merge_playlists([], parsed, fallback_now).playlists


def decode_playlist_exchange(raw: str, now_ms: int | None = None) -> list[LocalPlaylist]:
    stripped = _check_raw_limits(raw)
    root = json.loads(stripped)
    fallback_now = int(now_ms if now_ms is not None else time.time() * 1000)
    if isinstance(root, list):
        return _parse_playlist_array(root, fallback_now)
    if not isinstance(root, dict):
        raise ValueError('需要歌单或歌曲 JSON 对象/数组')
    obj = _normalize_dict(root)
    if 'schema' in obj:
        if obj.get('schema') != PLAYLIST_EXCHANGE_SCHEMA:
            raise ValueError('不支持的歌单协议 schema')
        ver = obj.get('schemaVersion')
        if isinstance(ver, bool) or ver != PLAYLIST_EXCHANGE_VERSION:
            raise ValueError('不支持的歌单协议版本')
        kind = obj.get('kind')
        if kind is not None and kind not in ('playlist', 'playlists'):
            raise ValueError('不支持的歌单导出类型')
        if isinstance(obj.get('playlists'), list):
            if kind == 'playlist' and len(obj['playlists']) != 1:
                raise ValueError('单歌单导出文件必须仅包含 1 个歌单')
            return _parse_playlist_array(obj['playlists'], fallback_now)
        if kind == 'playlist' and isinstance(obj.get('playlist'), dict):
            return _parse_playlist_array([obj['playlist']], fallback_now)
        raise ValueError('统一歌单 JSON 缺少有效的 playlists 数组')
    if isinstance(obj.get('localPlaylists'), list):
        return _parse_playlist_array(obj['localPlaylists'], fallback_now)
    if isinstance(obj.get('playlists'), list):
        return _parse_playlist_array(obj['playlists'], fallback_now)
    if isinstance(obj.get('songs'), list) and 'title' not in obj and 'name' not in obj:
        return _parse_playlist_array(obj['songs'], fallback_now)
    return _parse_playlist_array([root], fallback_now)


def merge_playlists(
    existing: list[LocalPlaylist],
    incoming: list[LocalPlaylist],
    now_ms: int | None = None,
) -> PlaylistMergeSummary:
    ts = int(now_ms if now_ms is not None else time.time() * 1000)
    result = [
        LocalPlaylist(
            id=p.id,
            title=p.title,
            songs=_dedupe_songs(list(p.songs)),
            description=p.description,
            cover_url=p.cover_url,
            created_at=p.created_at,
            updated_at=p.updated_at,
        )
        for p in existing
    ]
    added_playlists = 0
    merged_playlists = 0
    added_songs = 0

    for item in incoming:
        clean_songs = _dedupe_songs(item.songs)
        match_idx = next((i for i, p in enumerate(result) if item.id and p.id == item.id), -1)
        if match_idx < 0:
            target = item.title.strip().lower()
            match_idx = next((i for i, p in enumerate(result) if p.title.strip().lower() == target), -1)
        if match_idx < 0:
            result.append(
                LocalPlaylist(
                    id=item.id,
                    title=item.title,
                    songs=clean_songs,
                    description=item.description,
                    cover_url=item.cover_url,
                    created_at=item.created_at,
                    updated_at=item.updated_at,
                )
            )
            added_playlists += 1
            added_songs += len(clean_songs)
            continue

        old = result[match_idx]
        seen = {s.song_key for s in old.songs}
        before = len(old.songs)
        for song in clean_songs:
            if song.song_key not in seen:
                seen.add(song.song_key)
                old.songs.append(song)
        delta = len(old.songs) - before
        meta_changed = False
        if not old.description.strip() and item.description.strip():
            old.description = item.description
            meta_changed = True
        if not (old.cover_url or '').strip() and item.cover_url:
            old.cover_url = item.cover_url
            meta_changed = True
        if delta > 0 or meta_changed:
            old.updated_at = max(old.updated_at, ts)
            merged_playlists += 1
            added_songs += delta

    return PlaylistMergeSummary(
        playlists=result,
        added_playlists=added_playlists,
        merged_playlists=merged_playlists,
        added_songs=added_songs,
    )
