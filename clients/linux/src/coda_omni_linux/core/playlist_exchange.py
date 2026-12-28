"""Linux 原生端共享歌单 JSON（v1）协议编解码、旧格式兼容、混合来源去重合并与坏文件/敏感信息保护。"""

from __future__ import annotations

import json
import math
import time
from dataclasses import dataclass, field
from typing import Any

from .models import Song
from .playlist_cover import (
    PLAYLIST_COVER_MAX_BYTES,
    PLAYLIST_COVER_MAX_DIMENSION,
    PLAYLIST_COVER_TOTAL_MAX_BYTES,
    PlaylistCoverImage,
    cover_to_dict,
    validate_cover_dict,
    validate_cover_image,
)
from .playlist_sanitize import (
    PLAYLIST_EXCHANGE_MAX_BYTES,
    PLAYLIST_EXCHANGE_MAX_DEPTH,
    check_raw_limits,
    clean_text,
    sanitize_portable_cover_url,
    sanitize_portable_data,
)

PLAYLIST_EXCHANGE_SCHEMA = 'coda-omni.playlist-exchange'
PLAYLIST_EXCHANGE_VERSION = 1


@dataclass
class LocalPlaylist:
    id: str
    title: str
    songs: list[Song] = field(default_factory=list)
    description: str = ''
    cover_url: str | None = None
    cover_image: PlaylistCoverImage | None = None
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


def _normalize_dict(obj: dict[str, Any]) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for k, v in obj.items():
        if not k:
            continue
        camel = k[0].lower() + k[1:]
        if camel not in out:
            out[camel] = v
    return out


def _is_strict_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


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


def _parse_song_kind(obj: dict[str, Any], source_id: str) -> str:
    if 'kind' not in obj or obj['kind'] is None:
        return 'local' if source_id.lower() == 'local' else 'song'
    raw_kind = obj['kind']
    if not isinstance(raw_kind, str):
        raise ValueError('曲目 kind 必须为字符串')
    k = raw_kind.strip().lower()
    if k not in ('song', 'cloud', 'local'):
        raise ValueError(f'不支持的曲目类型 kind: {raw_kind}')
    return k


def _dedupe_songs(songs: list[Song]) -> list[Song]:
    seen: set[str] = set()
    out: list[Song] = []
    for song in songs:
        if song.song_key not in seen:
            seen.add(song.song_key)
            out.append(song)
    return out


def _song_to_portable(song: Song) -> dict[str, Any]:
    sid = clean_text(song.id, 512)
    source_id = clean_text(song.source_id, 128) or 'local'
    title = clean_text(song.title, 512)
    if not sid or not title:
        raise ValueError('导出曲目缺少 id 或 title')
    out: dict[str, Any] = {'id': sid, 'sourceId': source_id, 'title': title}
    artist_text = clean_text(song.artist_text, 512)
    if artist_text and artist_text != '未知歌手':
        parts = [p.strip() for p in artist_text.split('/') if p.strip()]
        if parts:
            out['artists'] = [{'name': name} for name in parts]
        out['artistText'] = artist_text
    album_name = clean_text(song.album_name, 512)
    if album_name:
        out['album'] = {'name': album_name}
        out['albumName'] = album_name
    if song.duration_ms > 0:
        out['durationMs'] = int(song.duration_ms)
    cover = sanitize_portable_cover_url(song.cover_url)
    if cover:
        out['coverUrl'] = cover
    out['kind'] = song.normalized_kind
    extra = sanitize_portable_data(song.data)
    if extra:
        out['data'] = extra
    return out


def _playlist_to_portable(
    playlist: LocalPlaylist,
    fallback_now: int,
    cover_budget: list[int],
) -> dict[str, Any]:
    title = clean_text(playlist.title, 100)
    if not title:
        raise ValueError('歌单标题不能为空')
    pid = clean_text(playlist.id, 256) or f'linux-pl-{fallback_now}'
    out: dict[str, Any] = {
        'id': pid,
        'title': title,
        'createdAt': int(playlist.created_at if playlist.created_at > 0 else fallback_now),
        'updatedAt': int(playlist.updated_at if playlist.updated_at > 0 else fallback_now),
        'songs': [_song_to_portable(s) for s in _dedupe_songs(playlist.songs)],
    }
    desc = clean_text(playlist.description, 2000)
    if desc:
        out['description'] = desc
    cover = sanitize_portable_cover_url(playlist.cover_url)
    if cover:
        out['coverUrl'] = cover
    if playlist.cover_image is not None:
        validated, byte_len = validate_cover_image(playlist.cover_image)
        cover_budget[0] += byte_len
        if cover_budget[0] > PLAYLIST_COVER_TOTAL_MAX_BYTES:
            raise ValueError('歌单内嵌封面总大小超出 4 MiB 限制')
        out['coverImage'] = cover_to_dict(validated)
    return out


def encode_single_playlist(playlist: LocalPlaylist, exported_at: int | None = None) -> str:
    ts = int(exported_at if exported_at is not None else time.time() * 1000)
    budget = [0]
    payload = {
        'schema': PLAYLIST_EXCHANGE_SCHEMA,
        'schemaVersion': PLAYLIST_EXCHANGE_VERSION,
        'kind': 'playlist',
        'exportedAt': ts,
        'playlists': [_playlist_to_portable(playlist, ts, budget)],
    }
    return json.dumps(payload, ensure_ascii=False, indent=2)


def encode_all_playlists(playlists: list[LocalPlaylist], exported_at: int | None = None) -> str:
    ts = int(exported_at if exported_at is not None else time.time() * 1000)
    budget = [0]
    payload = {
        'schema': PLAYLIST_EXCHANGE_SCHEMA,
        'schemaVersion': PLAYLIST_EXCHANGE_VERSION,
        'kind': 'playlists',
        'exportedAt': ts,
        'playlists': [_playlist_to_portable(pl, ts, budget) for pl in playlists],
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
    title = clean_text(obj.get('title'), 512)
    if not title:
        raise ValueError('曲目标题不能为空')

    artist_names: list[str] = []
    raw_artists = obj.get('artists')
    if isinstance(raw_artists, list):
        for item in raw_artists:
            if isinstance(item, str):
                name = clean_text(item, 256)
                if name:
                    artist_names.append(name)
            elif isinstance(item, dict):
                am = _normalize_dict(item)
                name = clean_text(am.get('name'), 256)
                if name:
                    artist_names.append(name)
    elif isinstance(raw_artists, str):
        name = clean_text(raw_artists, 256)
        if name:
            artist_names.append(name)

    artist_text = clean_text(obj.get('artistText') or obj.get('artist'), 512)
    if not artist_text:
        artist_text = ' / '.join(artist_names) if artist_names else '未知歌手'

    album_name = clean_text(obj.get('albumName'), 512)
    raw_album = obj.get('album')
    if not album_name:
        if isinstance(raw_album, str):
            album_name = clean_text(raw_album, 512)
        elif isinstance(raw_album, dict):
            am = _normalize_dict(raw_album)
            album_name = clean_text(am.get('name') or am.get('title'), 512)

    dur_raw = obj.get('durationMs')
    duration_ms = (
        int(round(dur_raw))
        if isinstance(dur_raw, (int, float)) and not isinstance(dur_raw, bool) and math.isfinite(dur_raw) and dur_raw > 0
        else 0
    )
    raw_extra = obj.get('data') if 'data' in obj else obj.get('extra')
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
        kind=_parse_song_kind(obj, source_id),
        data=sanitize_portable_data(raw_extra),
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
    total_cover_bytes = 0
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
        created_at = int(created) if _is_strict_int(created) and created >= 0 else fallback_now
        updated = obj.get('updatedAt')
        updated_at = int(updated) if _is_strict_int(updated) and updated >= 0 else created_at
        cover_img: PlaylistCoverImage | None = None
        if 'coverImage' in obj and obj['coverImage'] is not None:
            validated_cov, byte_len = validate_cover_dict(obj['coverImage'])
            total_cover_bytes += byte_len
            if total_cover_bytes > PLAYLIST_COVER_TOTAL_MAX_BYTES:
                raise ValueError('歌单内嵌封面总大小超出 4 MiB 限制')
            cover_img = validated_cov
        parsed.append(
            LocalPlaylist(
                id=pid,
                title=title,
                songs=songs,
                description=clean_text(obj.get('description'), 2000),
                cover_url=sanitize_portable_cover_url(obj.get('coverUrl')),
                cover_image=cover_img,
                created_at=created_at,
                updated_at=updated_at,
            )
        )
    return merge_playlists([], parsed, fallback_now).playlists


def decode_playlist_exchange(raw: str, now_ms: int | None = None) -> list[LocalPlaylist]:
    stripped = check_raw_limits(raw)
    root = json.loads(stripped)
    fallback_now = int(now_ms if now_ms is not None else time.time() * 1000)
    if isinstance(root, list):
        return _parse_playlist_array(root, fallback_now)
    if not isinstance(root, dict):
        raise ValueError('需要歌单或歌曲 JSON 对象/数组')
    obj = _normalize_dict(root)

    has_version_marker = any(k in obj for k in ('schema', 'schemaVersion', 'formatVersion', 'protocolVersion'))
    if has_version_marker:
        if 'formatVersion' in obj or 'protocolVersion' in obj:
            raise ValueError('不支持的歌单协议版本标记')
        if obj.get('schema') != PLAYLIST_EXCHANGE_SCHEMA:
            raise ValueError('不支持的歌单协议 schema')
        ver = obj.get('schemaVersion')
        if not _is_strict_int(ver) or ver != PLAYLIST_EXCHANGE_VERSION:
            raise ValueError('不支持的歌单协议版本')
        kind = obj.get('kind')
        if kind not in ('playlist', 'playlists'):
            raise ValueError('统一歌单 JSON 缺少或包含非法根 kind')
        if 'exportedAt' not in obj:
            raise ValueError('统一歌单 JSON 缺少 exportedAt')
        exp = obj.get('exportedAt')
        if not _is_strict_int(exp) or exp < 0:
            raise ValueError('统一歌单 JSON 包含非法 exportedAt')
        lists = obj.get('playlists')
        if not isinstance(lists, list):
            raise ValueError('统一歌单 JSON 缺少有效的 playlists 数组')
        if kind == 'playlist' and len(lists) != 1:
            raise ValueError('单歌单导出文件必须仅包含 1 个歌单')
        return _parse_playlist_array(lists, fallback_now)

    if 'version' in obj:
        snap_ver = obj.get('version')
        if not _is_strict_int(snap_ver) or snap_ver != 1 or not isinstance(obj.get('playlists'), list):
            raise ValueError('不支持的快照版本')
        return _parse_playlist_array(obj['playlists'], fallback_now)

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
            cover_image=p.cover_image,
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
                    cover_image=item.cover_image,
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
        if old.cover_image is None and item.cover_image is not None:
            old.cover_image = item.cover_image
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
