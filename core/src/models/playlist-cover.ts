// 歌单自选封面（coverImage）协议校验、尺寸/体积/总量限制与图片魔数尺寸探测工具。

import type { PlaylistCoverImage, PlaylistCoverMimeType } from './music.js';
import { verifyCleanJpeg, verifyCleanPng, verifyCleanWebp } from './playlist-cover-decode.js';

export const PLAYLIST_COVER_MAX_DIMENSION = 512;
export const PLAYLIST_COVER_MAX_BYTES = 128 * 1024;
export const PLAYLIST_COVER_TOTAL_MAX_BYTES = 4 * 1024 * 1024;

const ALLOWED_MIMES = new Set<PlaylistCoverMimeType>(['image/jpeg', 'image/png', 'image/webp']);
const BASE64_RE = /^[A-Za-z0-9+/]+={0,2}$/;

function decodeBase64Strict(raw: string): Uint8Array {
  if (!raw || raw.length % 4 !== 0 || !BASE64_RE.test(raw)) {
    throw new Error('歌单封面 dataBase64 编码非法');
  }
  const pad = raw.endsWith('==') ? 2 : raw.endsWith('=') ? 1 : 0;
  const estLen = (raw.length / 4) * 3 - pad;
  if (estLen <= 0 || estLen > PLAYLIST_COVER_MAX_BYTES) {
    throw new Error(`单张歌单封面体积超出限制（最大 ${PLAYLIST_COVER_MAX_BYTES / 1024} KiB）`);
  }
  if (typeof Buffer !== 'undefined') {
    const buf = Buffer.from(raw, 'base64');
    if (buf.length !== estLen) throw new Error('歌单封面 Base64 字节长度不一致');
    return new Uint8Array(buf.buffer, buf.byteOffset, buf.byteLength);
  }
  const bin = atob(raw);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) out[i] = bin.charCodeAt(i);
  if (out.length !== estLen) throw new Error('歌单封面 Base64 字节长度不一致');
  return out;
}

function readU16BE(b: Uint8Array, off: number): number {
  return ((b[off]! << 8) | b[off + 1]!) >>> 0;
}

function readU32BE(b: Uint8Array, off: number): number {
  return (((b[off]! << 24) | (b[off + 1]! << 16) | (b[off + 2]! << 8) | b[off + 3]!) >>> 0);
}

function readU16LE(b: Uint8Array, off: number): number {
  return (b[off]! | (b[off + 1]! << 8)) >>> 0;
}

function readU24LE(b: Uint8Array, off: number): number {
  return (b[off]! | (b[off + 1]! << 8) | (b[off + 2]! << 16)) >>> 0;
}

/** 探测 PNG / JPEG / WebP 真实魔数与宽高，不匹配或损坏返回 null。 */
export function probeImageDimensions(
  bytes: Uint8Array,
  mimeType: PlaylistCoverMimeType
): { width: number; height: number } | null {
  if (mimeType === 'image/png') {
    if (
      bytes.length < 24 ||
      bytes[0] !== 0x89 ||
      bytes[1] !== 0x50 ||
      bytes[2] !== 0x4e ||
      bytes[3] !== 0x47 ||
      bytes[4] !== 0x0d ||
      bytes[5] !== 0x0a ||
      bytes[6] !== 0x1a ||
      bytes[7] !== 0x0a
    ) {
      return null;
    }
    if (bytes[12] !== 0x49 || bytes[13] !== 0x48 || bytes[14] !== 0x44 || bytes[15] !== 0x52) {
      return null;
    }
    const width = readU32BE(bytes, 16);
    const height = readU32BE(bytes, 20);
    return width > 0 && height > 0 ? { width, height } : null;
  }

  if (mimeType === 'image/jpeg') {
    if (bytes.length < 4 || bytes[0] !== 0xff || bytes[1] !== 0xd8) return null;
    let i = 2;
    while (i + 3 < bytes.length) {
      if (bytes[i] !== 0xff) return null;
      while (i < bytes.length && bytes[i] === 0xff) i += 1;
      if (i >= bytes.length) return null;
      const marker = bytes[i++]!;
      if (marker === 0xd9 || marker === 0xda) break;
      if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
      if (i + 2 > bytes.length) return null;
      const segLen = readU16BE(bytes, i);
      if (segLen < 2 || i + segLen > bytes.length) return null;
      if (
        (marker >= 0xc0 && marker <= 0xc3) ||
        (marker >= 0xc5 && marker <= 0xc7) ||
        (marker >= 0xc9 && marker <= 0xcb) ||
        (marker >= 0xcd && marker <= 0xcf)
      ) {
        if (segLen < 7) return null;
        const height = readU16BE(bytes, i + 3);
        const width = readU16BE(bytes, i + 5);
        return width > 0 && height > 0 ? { width, height } : null;
      }
      i += segLen;
    }
    return null;
  }

  if (mimeType === 'image/webp') {
    if (
      bytes.length < 30 ||
      bytes[0] !== 0x52 ||
      bytes[1] !== 0x49 ||
      bytes[2] !== 0x46 ||
      bytes[3] !== 0x46 ||
      bytes[8] !== 0x57 ||
      bytes[9] !== 0x45 ||
      bytes[10] !== 0x42 ||
      bytes[11] !== 0x50
    ) {
      return null;
    }
    const chunk = String.fromCharCode(bytes[12]!, bytes[13]!, bytes[14]!, bytes[15]!);
    if (chunk === 'VP8X' && bytes.length >= 30) {
      return { width: readU24LE(bytes, 24) + 1, height: readU24LE(bytes, 27) + 1 };
    }
    if (chunk === 'VP8 ' && bytes.length >= 30 && bytes[23] === 0x9d && bytes[24] === 0x01 && bytes[25] === 0x2a) {
      return { width: readU16LE(bytes, 26) & 0x3fff, height: readU16LE(bytes, 28) & 0x3fff };
    }
    if (chunk === 'VP8L' && bytes.length >= 25 && bytes[20] === 0x2f) {
      const b0 = bytes[21]!;
      const b1 = bytes[22]!;
      const b2 = bytes[23]!;
      const b3 = bytes[24]!;
      const width = 1 + (((b1 & 0x3f) << 8) | b0);
      const height = 1 + (((b3 & 0x0f) << 10) | (b2 << 2) | ((b1 & 0xc0) >> 6));
      return { width, height };
    }
    return null;
  }

  return null;
}

export type PlaylistCoverPixelDecoder = (
  bytes: Uint8Array,
  mimeType: PlaylistCoverMimeType
) => { width: number; height: number } | null | undefined;

export interface PlaylistCoverValidateOptions {
  /** 由宿主端（如浏览器）显式声明紧接执行异步原生像素解码校验。 */
  deferPlatformDecode?: boolean;
  /** 可选同步像素解码器；返回 null/undefined、尺寸不符或抛错一律 fail-closed 拒绝。 */
  pixelDecoder?: PlaylistCoverPixelDecoder;
}

/** 严格校验 coverImage 字段并返回规范副本与解码字节数；缺少完整像素解码器、返回 null 或解码失败均 fail-closed 拒绝。 */
export function validatePlaylistCoverImage(
  raw: unknown,
  options?: PlaylistCoverValidateOptions
): {
  cover: PlaylistCoverImage;
  byteLength: number;
} {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) {
    throw new Error('歌单 coverImage 必须为对象');
  }
  const src = raw as Record<string, unknown>;
  const obj: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(src)) {
    if (!k) continue;
    const camel = k.charAt(0).toLowerCase() + k.slice(1);
    if (!(camel in obj)) obj[camel] = v;
  }
  for (const key of Object.keys(obj)) {
    if (key !== 'mimeType' && key !== 'width' && key !== 'height' && key !== 'dataBase64') {
      throw new Error(`歌单 coverImage 包含非法额外字段: ${key}`);
    }
  }
  const mimeType = typeof obj.mimeType === 'string' ? (obj.mimeType.trim().toLowerCase() as PlaylistCoverMimeType) : null;
  if (!mimeType || !ALLOWED_MIMES.has(mimeType)) {
    throw new Error(`不支持的歌单封面类型: ${String(obj.mimeType)}`);
  }
  const width = obj.width;
  const height = obj.height;
  if (
    typeof width !== 'number' ||
    !Number.isInteger(width) ||
    width < 1 ||
    width > PLAYLIST_COVER_MAX_DIMENSION ||
    typeof height !== 'number' ||
    !Number.isInteger(height) ||
    height < 1 ||
    height > PLAYLIST_COVER_MAX_DIMENSION
  ) {
    throw new Error(`歌单封面尺寸超出限制（要求 1–${PLAYLIST_COVER_MAX_DIMENSION} 像素）`);
  }
  if (typeof obj.dataBase64 !== 'string') {
    throw new Error('歌单封面缺少 dataBase64');
  }
  const dataBase64 = obj.dataBase64;
  const bytes = decodeBase64Strict(dataBase64);
  const probed = probeImageDimensions(bytes, mimeType);
  if (!probed) {
    throw new Error('歌单封面图片数据损坏或与声明的 mimeType 不符');
  }
  if (probed.width !== width || probed.height !== height) {
    throw new Error(`歌单封面声明尺寸 (${width}x${height}) 与实际尺寸 (${probed.width}x${probed.height}) 不符`);
  }
  if (probed.width > PLAYLIST_COVER_MAX_DIMENSION || probed.height > PLAYLIST_COVER_MAX_DIMENSION) {
    throw new Error(`歌单封面实际尺寸超出 ${PLAYLIST_COVER_MAX_DIMENSION}x${PLAYLIST_COVER_MAX_DIMENSION} 上限`);
  }
  const hasSyncDecoder = typeof options?.pixelDecoder === 'function';
  const allowDeferred = options?.deferPlatformDecode === true;
  const hasPixelDecoder = hasSyncDecoder || allowDeferred;
  if (mimeType === 'image/png') verifyCleanPng(bytes, width, height);
  else if (mimeType === 'image/jpeg') verifyCleanJpeg(bytes, width, height, hasPixelDecoder);
  else verifyCleanWebp(bytes, width, height, hasPixelDecoder);

  if (hasSyncDecoder) {
    let decoded: { width: number; height: number } | null | undefined;
    try {
      decoded = options.pixelDecoder!(bytes, mimeType);
    } catch (err) {
      throw new Error(
        `歌单封面完整像素解码失败: ${err instanceof Error ? err.message : String(err)}`
      );
    }
    if (!decoded) {
      throw new Error('歌单封面像素解码器返回空结果，拒绝接受该封面');
    }
    if (
      typeof decoded.width !== 'number' ||
      typeof decoded.height !== 'number' ||
      !Number.isInteger(decoded.width) ||
      !Number.isInteger(decoded.height) ||
      decoded.width !== width ||
      decoded.height !== height ||
      decoded.width > PLAYLIST_COVER_MAX_DIMENSION ||
      decoded.height > PLAYLIST_COVER_MAX_DIMENSION
    ) {
      throw new Error(
        `歌单封面实际像素解码尺寸 (${String(decoded.width)}x${String(decoded.height)}) 与声明 (${width}x${height}) 不符`
      );
    }
  }
  return {
    cover: { mimeType, width, height, dataBase64 },
    byteLength: bytes.length,
  };
}

/** 将已校验的歌单自选封面转为可直接渲染的 Data URI。 */
export function playlistCoverImageToDataUri(cover?: PlaylistCoverImage | null): string | undefined {
  if (!cover || !cover.mimeType || !cover.dataBase64) return undefined;
  return `data:${cover.mimeType};base64,${cover.dataBase64}`;
}
