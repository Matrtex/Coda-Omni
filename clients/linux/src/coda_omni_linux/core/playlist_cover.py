"""Linux 共享歌单自选封面（coverImage）模型与严格协议校验：尺寸 <=512px、单图 <=128 KiB、总计 <=4 MiB。"""

from __future__ import annotations

import base64
import re
from dataclasses import dataclass
from typing import Any

PLAYLIST_COVER_MAX_DIMENSION = 512
PLAYLIST_COVER_MAX_BYTES = 128 * 1024
PLAYLIST_COVER_TOTAL_MAX_BYTES = 4 * 1024 * 1024

_ALLOWED_MIMES = {'image/jpeg', 'image/png', 'image/webp'}
_BASE64_RE = re.compile(r'^[A-Za-z0-9+/]+={0,2}$')


@dataclass(frozen=True)
class PlaylistCoverImage:
    mime_type: str
    width: int
    height: int
    data_base64: str


def decode_base64_strict(raw: str) -> bytes:
    if not isinstance(raw, str) or not raw or len(raw) % 4 != 0 or not _BASE64_RE.match(raw):
        raise ValueError('歌单封面 dataBase64 编码非法')
    pad = 2 if raw.endswith('==') else (1 if raw.endswith('=') else 0)
    est = (len(raw) // 4) * 3 - pad
    if est <= 0 or est > PLAYLIST_COVER_MAX_BYTES:
        raise ValueError('单张歌单封面体积超出限制（最大 128 KiB）')
    try:
        data = base64.b64decode(raw, validate=True)
    except Exception as exc:
        raise ValueError('歌单封面 Base64 解码失败') from exc
    if len(data) != est or len(data) > PLAYLIST_COVER_MAX_BYTES:
        raise ValueError('歌单封面 Base64 字节长度不一致')
    return data


def probe_image_dimensions(data: bytes, mime_type: str) -> tuple[int, int] | None:
    if mime_type == 'image/png':
        if len(data) < 24 or data[:8] != b'\x89PNG\r\n\x1a\n' or data[12:16] != b'IHDR':
            return None
        w = int.from_bytes(data[16:20], 'big')
        h = int.from_bytes(data[20:24], 'big')
        return (w, h) if w > 0 and h > 0 else None

    if mime_type == 'image/jpeg':
        if len(data) < 4 or data[0] != 0xFF or data[1] != 0xD8:
            return None
        i = 2
        n = len(data)
        while i + 3 < n:
            if data[i] != 0xFF:
                return None
            while i < n and data[i] == 0xFF:
                i += 1
            if i >= n:
                return None
            marker = data[i]
            i += 1
            if marker in (0xD9, 0xDA):
                break
            if marker == 0x01 or 0xD0 <= marker <= 0xD7:
                continue
            if i + 2 > n:
                return None
            seg_len = int.from_bytes(data[i : i + 2], 'big')
            if seg_len < 2 or i + seg_len > n:
                return None
            if marker in (
                0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF,
            ):
                if seg_len < 7:
                    return None
                h = int.from_bytes(data[i + 3 : i + 5], 'big')
                w = int.from_bytes(data[i + 5 : i + 7], 'big')
                return (w, h) if w > 0 and h > 0 else None
            i += seg_len
        return None

    if mime_type == 'image/webp':
        if len(data) < 30 or data[:4] != b'RIFF' or data[8:12] != b'WEBP':
            return None
        chunk = data[12:16]
        if chunk == b'VP8X' and len(data) >= 30:
            w = (data[24] | (data[25] << 8) | (data[26] << 16)) + 1
            h = (data[27] | (data[28] << 8) | (data[29] << 16)) + 1
            return (w, h)
        if chunk == b'VP8 ' and len(data) >= 30 and data[23:26] == b'\x9d\x01\x2a':
            w = int.from_bytes(data[26:28], 'little') & 0x3FFF
            h = int.from_bytes(data[28:30], 'little') & 0x3FFF
            return (w, h) if w > 0 and h > 0 else None
        if chunk == b'VP8L' and len(data) >= 25 and data[20] == 0x2F:
            b0, b1, b2, b3 = data[21], data[22], data[23], data[24]
            w = 1 + (((b1 & 0x3F) << 8) | b0)
            h = 1 + (((b3 & 0x0F) << 10) | (b2 << 2) | ((b1 & 0xC0) >> 6))
            return (w, h)
        return None

    return None


def validate_cover_image(cover: PlaylistCoverImage) -> tuple[PlaylistCoverImage, int]:
    mime = cover.mime_type.strip().lower() if isinstance(cover.mime_type, str) else ''
    if mime not in _ALLOWED_MIMES:
        raise ValueError(f'不支持的歌单封面类型: {cover.mime_type}')
    if (
        isinstance(cover.width, bool)
        or isinstance(cover.height, bool)
        or not isinstance(cover.width, int)
        or not isinstance(cover.height, int)
        or not (1 <= cover.width <= PLAYLIST_COVER_MAX_DIMENSION)
        or not (1 <= cover.height <= PLAYLIST_COVER_MAX_DIMENSION)
    ):
        raise ValueError('歌单封面尺寸超出 1–512 像素限制')
    data = decode_base64_strict(cover.data_base64)
    probed = probe_image_dimensions(data, mime)
    if probed is None:
        raise ValueError('歌单封面图片数据损坏或与声明的 mimeType 不符')
    if probed != (cover.width, cover.height):
        raise ValueError(f'歌单封面声明尺寸 ({cover.width}x{cover.height}) 与实际尺寸 ({probed[0]}x{probed[1]}) 不符')
    return PlaylistCoverImage(mime, cover.width, cover.height, cover.data_base64), len(data)


def validate_cover_dict(raw: Any) -> tuple[PlaylistCoverImage, int]:
    if not isinstance(raw, dict):
        raise ValueError('歌单 coverImage 必须为对象')
    norm: dict[str, Any] = {}
    for k, v in raw.items():
        if not isinstance(k, str) or not k:
            continue
        camel = k[0].lower() + k[1:]
        if camel not in norm:
            norm[camel] = v
    for k in norm:
        if k not in ('mimeType', 'width', 'height', 'dataBase64'):
            raise ValueError(f'歌单 coverImage 包含非法额外字段: {k}')
    mime = norm.get('mimeType')
    w = norm.get('width')
    h = norm.get('height')
    b64 = norm.get('dataBase64')
    if not isinstance(mime, str) or not isinstance(b64, str):
        raise ValueError('歌单封面缺少 mimeType 或 dataBase64')
    return validate_cover_image(PlaylistCoverImage(mime, w, h, b64))


def cover_to_dict(cover: PlaylistCoverImage) -> dict[str, Any]:
    return {
        'mimeType': cover.mime_type,
        'width': cover.width,
        'height': cover.height,
        'dataBase64': cover.data_base64,
    }
