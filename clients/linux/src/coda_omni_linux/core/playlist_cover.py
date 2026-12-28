"""Linux 共享歌单自选封面（coverImage）模型与完整解码/隐私元数据拦截：单图 <=128 KiB、总量 <=4 MiB。"""

from __future__ import annotations

import base64
import io
import re
import struct
import zlib
from dataclasses import dataclass
from typing import Any

PLAYLIST_COVER_MAX_DIMENSION = 512
PLAYLIST_COVER_MAX_BYTES = 128 * 1024
PLAYLIST_COVER_TOTAL_MAX_BYTES = 4 * 1024 * 1024
_MAX_PNG_UNCOMPRESSED = 2 * 1024 * 1024

_ALLOWED_MIMES = {'image/jpeg', 'image/png', 'image/webp'}
_FORBIDDEN_PNG_CHUNKS = {b'eXIf', b'iCCP', b'tEXt', b'zTXt', b'iTXt', b'tIME', b'pCAL', b'sCAL'}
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


def _verify_clean_png(data: bytes, expected_w: int, expected_h: int) -> None:
    if len(data) < 33:
        raise ValueError('PNG 封面文件过短')
    off = 8
    seen_ihdr = False
    seen_iend = False
    bit_depth = 0
    color_type = 0
    interlace = 0
    idat_parts: list[bytes] = []
    while off + 12 <= len(data):
        length = int.from_bytes(data[off : off + 4], 'big')
        if off + 12 + length > len(data):
            raise ValueError('PNG 数据块截断')
        ctype = data[off + 4 : off + 8]
        chunk_data = data[off + 8 : off + 8 + length]
        expected_crc = int.from_bytes(data[off + 8 + length : off + 12 + length], 'big')
        if (zlib.crc32(ctype + chunk_data) & 0xFFFFFFFF) != expected_crc:
            raise ValueError('PNG 数据块 CRC 校验失败')
        if not seen_ihdr:
            if ctype != b'IHDR' or length != 13:
                raise ValueError('PNG 缺少合法 IHDR')
            w, h, bit_depth, color_type, comp, filt, interlace = struct.unpack('>IIBBBBB', chunk_data)
            if w != expected_w or h != expected_h or comp != 0 or filt != 0:
                raise ValueError('PNG IHDR 参数或尺寸非法')
            seen_ihdr = True
        elif ctype in _FORBIDDEN_PNG_CHUNKS:
            raise ValueError(f'歌单封面包含禁止保留的 PNG 隐私元数据块: {ctype.decode("ascii", "replace")}')
        elif ctype == b'IDAT':
            idat_parts.append(chunk_data)
        elif ctype == b'IEND':
            if length != 0:
                raise ValueError('PNG IEND 块非法')
            seen_iend = True
            off += 12
            break
        off += 12 + length
    if not seen_ihdr or not seen_iend or off != len(data) or not idat_parts:
        raise ValueError('PNG 封面结构不完整或存在尾随数据')
    decomp = zlib.decompressobj()
    try:
        raw = decomp.decompress(b''.join(idat_parts), _MAX_PNG_UNCOMPRESSED)
        raw += decomp.flush()
    except zlib.error as exc:
        raise ValueError('PNG IDAT 压缩流损坏或截断') from exc
    if decomp.unconsumed_tail or not decomp.eof:
        raise ValueError('PNG 解压像素超出上限或流未闭合')
    spp_map = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}
    if color_type not in spp_map:
        raise ValueError('PNG 色彩类型非法')
    bpp_bits = spp_map[color_type] * bit_depth
    if interlace == 0:
        row_bytes = 1 + (expected_w * bpp_bits + 7) // 8
        if len(raw) != row_bytes * expected_h:
            raise ValueError('PNG 解压像素长度与尺寸不符')
        for y in range(expected_h):
            if raw[y * row_bytes] > 4:
                raise ValueError('PNG 扫描行过滤类型非法')
    elif interlace != 1:
        raise ValueError('PNG 交错类型非法')


def _build_jpeg_huff(counts: list[int], syms: bytes) -> tuple[int, dict[tuple[int, int], int]]:
    code = 0
    idx = 0
    max_b = 0
    tbl: dict[tuple[int, int], int] = {}
    for bl in range(1, 17):
        cnt = counts[bl - 1]
        if cnt:
            max_b = bl
        for _ in range(cnt):
            tbl[(bl, code)] = syms[idx]
            idx += 1
            code += 1
        code <<= 1
    if code > (1 << 17):
        raise ValueError('JPEG Huffman 码表溢出')
    return max_b, tbl


def _verify_clean_jpeg(data: bytes, expected_w: int, expected_h: int) -> None:
    if len(data) < 32 or data[0] != 0xFF or data[1] != 0xD8:
        raise ValueError('JPEG 封面头部非法')
    i = 2
    n = len(data)
    dqt: set[int] = set()
    dc_huff: dict[int, tuple[int, dict[tuple[int, int], int]]] = {}
    ac_huff: dict[int, tuple[int, dict[tuple[int, int], int]]] = {}
    comps: list[tuple[int, int, int, int]] = []
    dri = 0
    sof_marker = 0
    seen_sos = seen_eoi = False
    while i < n:
        if data[i] != 0xFF:
            raise ValueError('JPEG 标记对齐损坏')
        while i < n and data[i] == 0xFF:
            i += 1
        if i >= n:
            raise ValueError('JPEG 标记截断')
        marker = data[i]
        i += 1
        if marker == 0xD9:
            seen_eoi = True
            break
        if marker == 0x01 or 0xD0 <= marker <= 0xD7:
            continue
        if i + 2 > n:
            raise ValueError('JPEG 段长度截断')
        seg_len = int.from_bytes(data[i : i + 2], 'big')
        if seg_len < 2 or i + seg_len > n:
            raise ValueError('JPEG 段内容截断')
        s0, s1 = i + 2, i + seg_len
        if marker in (0xE1, 0xEC, 0xED, 0xFE):
            raise ValueError('歌单封面包含禁止保留的 JPEG 隐私元数据段（EXIF/XMP/IPTC/COM）')
        if 0xE2 <= marker <= 0xEF:
            head = data[s0 : min(s1, s0 + 64)].lower()
            if any(tok in head for tok in (b'exif', b'xap', b'gps', b'photoshop', b'icc_profile')):
                raise ValueError('歌单封面包含禁止保留的 JPEG 元数据')
        elif marker == 0xDB:
            p = s0
            while p < s1:
                pq, tq = data[p] >> 4, data[p] & 0x0F
                p += 1
                if pq not in (0, 1) or tq > 3:
                    raise ValueError('JPEG DQT 参数非法')
                sz = 64 if pq == 0 else 128
                if p + sz > s1:
                    raise ValueError('JPEG DQT 表截断')
                dqt.add(tq)
                p += sz
        elif marker == 0xC4:
            p = s0
            while p < s1:
                if p + 17 > s1:
                    raise ValueError('JPEG DHT 表截断')
                tc, th = data[p] >> 4, data[p] & 0x0F
                p += 1
                if tc not in (0, 1) or th > 3:
                    raise ValueError('JPEG DHT 标识非法')
                counts = list(data[p : p + 16])
                p += 16
                total = sum(counts)
                if total > 256 or p + total > s1:
                    raise ValueError('JPEG DHT 符号表溢出')
                (dc_huff if tc == 0 else ac_huff)[th] = _build_jpeg_huff(counts, data[p : p + total])
                p += total
        elif marker == 0xDD:
            if seg_len != 4:
                raise ValueError('JPEG DRI 段非法')
            dri = int.from_bytes(data[s0 : s0 + 2], 'big')
        elif marker in (0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7):
            if seg_len < 8:
                raise ValueError('JPEG SOF 过短')
            prec = data[s0]
            h = int.from_bytes(data[s0 + 1 : s0 + 3], 'big')
            w = int.from_bytes(data[s0 + 3 : s0 + 5], 'big')
            nf = data[s0 + 5]
            if prec != 8 or w != expected_w or h != expected_h or nf not in (1, 3) or seg_len != 8 + nf * 3:
                raise ValueError('JPEG SOF 参数或尺寸非法')
            comps = []
            for k in range(nf):
                cid, hv, tq = data[s0 + 6 + k * 3], data[s0 + 7 + k * 3], data[s0 + 8 + k * 3]
                hs, vs = hv >> 4, hv & 0x0F
                if not (1 <= hs <= 4 and 1 <= vs <= 4) or tq > 3:
                    raise ValueError('JPEG SOF 分量采样参数非法')
                comps.append((cid, hs, vs, tq))
            sof_marker = marker
        elif marker == 0xDA:
            if not sof_marker or not comps or any(c[3] not in dqt for c in comps):
                raise ValueError('JPEG 缺少帧头或量化表')
            seen_sos = True
            if sof_marker not in (0xC0, 0xC1):
                i = s1
                while i < n:
                    if data[i] != 0xFF:
                        i += 1
                        continue
                    while i < n and data[i] == 0xFF:
                        i += 1
                    if i >= n:
                        raise ValueError('JPEG 熵流意外截断')
                    nxt = data[i]
                    i += 1
                    if nxt == 0x00 or 0xD0 <= nxt <= 0xD7:
                        continue
                    if nxt == 0xD9:
                        seen_eoi = True
                        break
                    i -= 2
                    break
                if seen_eoi:
                    break
                continue
            ns = data[s0]
            if not (1 <= ns <= len(comps)) or seg_len != 6 + ns * 2:
                raise ValueError('JPEG SOS 扫描头非法')
            scan_comps = []
            for k in range(ns):
                cs, td_ta = data[s0 + 1 + k * 2], data[s0 + 2 + k * 2]
                td, ta = td_ta >> 4, td_ta & 0x0F
                matched = [c for c in comps if c[0] == cs]
                if not matched or td not in dc_huff or ta not in ac_huff:
                    raise ValueError('JPEG SOS 分量或 Huffman 表缺失')
                scan_comps.append((1 if ns == 1 else matched[0][1] * matched[0][2], dc_huff[td], ac_huff[ta]))
            if data[s0 + 1 + ns * 2] != 0 or data[s0 + 2 + ns * 2] != 63 or data[s0 + 3 + ns * 2] != 0:
                raise ValueError('JPEG baseline SOS 谱参数非法')
            pos, bit_buf, bit_cnt = s1, 0, 0

            def next_bit() -> int:
                nonlocal pos, bit_buf, bit_cnt
                if bit_cnt == 0:
                    if pos >= n:
                        raise ValueError('JPEG 熵流意外截断')
                    b = data[pos]
                    pos += 1
                    if b == 0xFF:
                        if pos >= n:
                            raise ValueError('JPEG 熵流填充字节截断')
                        if data[pos] == 0x00:
                            pos += 1
                        else:
                            raise ValueError('JPEG 熵流提前遇到标记或像素体损坏')
                    bit_buf, bit_cnt = b, 8
                bit_cnt -= 1
                return (bit_buf >> bit_cnt) & 1

            def decode_h(ht: tuple[int, dict[tuple[int, int], int]]) -> int:
                max_b, tbl = ht
                code = 0
                for bl in range(1, max_b + 1):
                    code = (code << 1) | next_bit()
                    sym = tbl.get((bl, code))
                    if sym is not None:
                        return sym
                raise ValueError('JPEG Huffman 熵流编码损坏')

            max_h = 1 if ns == 1 else max(c[1] for c in comps)
            max_v = 1 if ns == 1 else max(c[2] for c in comps)
            total_mcus = ((expected_w + 8 * max_h - 1) // (8 * max_h)) * ((expected_h + 8 * max_v - 1) // (8 * max_v))
            rst_idx = 0
            for mcu in range(total_mcus):
                for bcnt, dct, act in scan_comps:
                    for _ in range(bcnt):
                        dc_len = decode_h(dct)
                        if dc_len > 11:
                            raise ValueError('JPEG DC 幅度越界')
                        for _ in range(dc_len):
                            next_bit()
                        k = 1
                        while k < 64:
                            rs = decode_h(act)
                            r, s = rs >> 4, rs & 0x0F
                            if s == 0:
                                if r == 0:
                                    break
                                if r == 15:
                                    k += 16
                                    if k > 64:
                                        raise ValueError('JPEG AC ZRL 越界')
                                    continue
                                raise ValueError('JPEG AC 保留符号非法')
                            if s > 10:
                                raise ValueError('JPEG AC 幅度越界')
                            k += r
                            if k >= 64:
                                raise ValueError('JPEG AC 系数索引越界')
                            for _ in range(s):
                                next_bit()
                            k += 1
                if dri and (mcu + 1) % dri == 0 and (mcu + 1) < total_mcus:
                    bit_cnt = 0
                    while pos < n and data[pos] == 0xFF:
                        pos += 1
                    if pos >= n or data[pos] != (0xD0 + (rst_idx & 7)):
                        raise ValueError('JPEG DRI 重启标记缺失或不匹配')
                    pos += 1
                    rst_idx += 1
            bit_cnt = 0
            i = pos
            continue
        i = s1
    if not (sof_marker and seen_sos and seen_eoi and i == n):
        raise ValueError('JPEG 封面截断、缺少 EOI 或存在尾随数据')


def _verify_clean_webp(data: bytes, expected_w: int, expected_h: int) -> None:
    if len(data) < 30 or int.from_bytes(data[4:8], 'little') + 8 != len(data):
        raise ValueError('WebP RIFF 容器长度不匹配')
    off = 12
    has_bitstream = False
    while off + 8 <= len(data):
        fourcc = data[off : off + 4]
        sz = int.from_bytes(data[off + 4 : off + 8], 'little')
        end = off + 8 + sz + (sz & 1)
        if off + 8 + sz > len(data) or end > len(data):
            raise ValueError('WebP 数据块截断')
        if fourcc in (b'EXIF', b'XMP ', b'ICCP'):
            raise ValueError(f'歌单封面包含禁止保留的 WebP 元数据块: {fourcc.decode("ascii", "replace").strip()}')
        if fourcc in (b'VP8 ', b'VP8L'):
            has_bitstream = True
        elif fourcc == b'VP8X':
            if sz < 10 or (data[off + 8] & 0x2C) != 0:
                raise ValueError('WebP VP8X 包含禁止保留的元数据标记')
            w = (data[off + 12] | (data[off + 13] << 8) | (data[off + 14] << 16)) + 1
            h = (data[off + 15] | (data[off + 16] << 8) | (data[off + 17] << 16)) + 1
            if w != expected_w or h != expected_h:
                raise ValueError('WebP VP8X 尺寸与声明不符')
        off = end
    if not has_bitstream or off != len(data):
        raise ValueError('WebP 封面缺少有效图像流')


def _verify_pil_full_decode(data: bytes, mime: str, expected_w: int, expected_h: int) -> None:
    try:
        from PIL import Image, ImageFile
    except ImportError as exc:
        raise ValueError('缺少 Pillow 图像解码器，拒绝仅凭结构接受歌单封面') from exc
    prev_max = Image.MAX_IMAGE_PIXELS
    prev_trunc = ImageFile.LOAD_TRUNCATED_IMAGES
    try:
        Image.MAX_IMAGE_PIXELS = PLAYLIST_COVER_MAX_DIMENSION * PLAYLIST_COVER_MAX_DIMENSION
        ImageFile.LOAD_TRUNCATED_IMAGES = False
        with Image.open(io.BytesIO(data)) as img:
            expected_fmt = {'image/jpeg': 'JPEG', 'image/png': 'PNG', 'image/webp': 'WEBP'}[mime]
            if img.format != expected_fmt or img.size != (expected_w, expected_h):
                raise ValueError('歌单封面完整解码格式或尺寸与声明不符')
            img.load()
    except ValueError:
        raise
    except Exception as exc:
        raise ValueError('歌单封面图像体损坏或截断，完整解码失败') from exc
    finally:
        Image.MAX_IMAGE_PIXELS = prev_max
        ImageFile.LOAD_TRUNCATED_IMAGES = prev_trunc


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
    if mime == 'image/png':
        _verify_clean_png(data, cover.width, cover.height)
    elif mime == 'image/jpeg':
        _verify_clean_jpeg(data, cover.width, cover.height)
    else:
        _verify_clean_webp(data, cover.width, cover.height)
    _verify_pil_full_decode(data, mime, cover.width, cover.height)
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
