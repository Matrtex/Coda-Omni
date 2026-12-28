// Web 端歌单自选封面处理：本地解码、1:1 居中裁剪缩放（<=512px）、Canvas 重编码去元数据与 128 KiB 体积控制。

import {
  PLAYLIST_COVER_MAX_BYTES,
  PLAYLIST_COVER_MAX_DIMENSION,
  playlistCoverImageToDataUri,
  validatePlaylistCoverImage,
} from '@coda-omni/core';
import type { LocalPlaylist, PlaylistCoverImage } from '@coda-omni/core';

async function verifySingleCoverInBrowser(cover: PlaylistCoverImage, title: string): Promise<PlaylistCoverImage> {
  const validated = validatePlaylistCoverImage(cover, { deferPlatformDecode: true }).cover;
  const bin = atob(validated.dataBase64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) bytes[i] = bin.charCodeAt(i);
  const blob = new Blob([bytes], { type: validated.mimeType });
  if (typeof createImageBitmap === 'function') {
    const bmp = await createImageBitmap(blob).catch(() => {
      throw new Error(`歌单「${title}」的封面图片解码失败或已损坏`);
    });
    try {
      if (
        bmp.width !== validated.width ||
        bmp.height !== validated.height ||
        bmp.width > PLAYLIST_COVER_MAX_DIMENSION ||
        bmp.height > PLAYLIST_COVER_MAX_DIMENSION
      ) {
        throw new Error(`歌单「${title}」的封面实际像素尺寸与声明不符`);
      }
    } finally {
      bmp.close();
    }
    return validated;
  }
  if (typeof Image === 'function' && typeof URL !== 'undefined' && typeof URL.createObjectURL === 'function') {
    await new Promise<void>((resolve, reject) => {
      const url = URL.createObjectURL(blob);
      const img = new Image();
      img.onload = () => {
        URL.revokeObjectURL(url);
        if (
          img.naturalWidth !== validated.width ||
          img.naturalHeight !== validated.height ||
          img.naturalWidth > PLAYLIST_COVER_MAX_DIMENSION ||
          img.naturalHeight > PLAYLIST_COVER_MAX_DIMENSION
        ) {
          reject(new Error(`歌单「${title}」的封面实际像素尺寸与声明不符`));
          return;
        }
        resolve();
      };
      img.onerror = () => {
        URL.revokeObjectURL(url);
        reject(new Error(`歌单「${title}」的封面图片解码失败或已损坏`));
      };
      img.src = url;
    });
    return validated;
  }
  throw new Error(`当前运行环境缺少图像像素解码器，无法校验歌单「${title}」的封面完整性`);
}

/** 在浏览器环境中对外部导入歌单的每个自选封面执行真实解码器核验（fail-closed，缺失或失败整批拒绝）。 */
export async function verifyImportedCoversInBrowser(playlists: LocalPlaylist[]): Promise<void> {
  const withCovers = playlists.filter((pl) => pl.coverImage !== undefined && pl.coverImage !== null);
  if (withCovers.length === 0) return;
  for (const pl of withCovers) {
    await verifySingleCoverInBrowser(pl.coverImage!, pl.title);
  }
}

const MAX_INPUT_IMAGE_BYTES = 16 * 1024 * 1024;
const JPEG_QUALITIES = [0.88, 0.8, 0.72, 0.62, 0.52, 0.42];
const FALLBACK_SIDES = [PLAYLIST_COVER_MAX_DIMENSION, 384, 256, 192];

/** 统一解析本地歌单封面：优先离线自选封面，其次远程封面或首曲封面。 */
export function resolveLocalPlaylistCover(
  playlist?: Pick<LocalPlaylist, 'coverImage' | 'coverUrl' | 'songs'> | null
): string | undefined {
  if (!playlist) return undefined;
  return playlistCoverImageToDataUri(playlist.coverImage) || playlist.coverUrl || playlist.songs[0]?.coverUrl;
}

function decodeImageElement(file: File): Promise<{ width: number; height: number; draw: (ctx: CanvasRenderingContext2D, sx: number, sy: number, sw: number, sh: number, dw: number, dh: number) => void; close: () => void }> {
  if (typeof createImageBitmap === 'function') {
    return createImageBitmap(file).then((bmp) => ({
      width: bmp.width,
      height: bmp.height,
      draw: (ctx, sx, sy, sw, sh, dw, dh) => ctx.drawImage(bmp, sx, sy, sw, sh, 0, 0, dw, dh),
      close: () => bmp.close(),
    }));
  }
  return new Promise((resolve, reject) => {
    const url = URL.createObjectURL(file);
    const img = new Image();
    img.onload = () => {
      resolve({
        width: img.naturalWidth,
        height: img.naturalHeight,
        draw: (ctx, sx, sy, sw, sh, dw, dh) => ctx.drawImage(img, sx, sy, sw, sh, 0, 0, dw, dh),
        close: () => URL.revokeObjectURL(url),
      });
    };
    img.onerror = () => {
      URL.revokeObjectURL(url);
      reject(new Error('图片解码失败，文件可能已损坏或不受支持'));
    };
    img.src = url;
  });
}

function encodeCanvasJpegBase64(canvas: HTMLCanvasElement, quality: number): string {
  const dataUrl = canvas.toDataURL('image/jpeg', quality);
  const prefix = 'data:image/jpeg;base64,';
  if (!dataUrl.startsWith(prefix)) {
    throw new Error('浏览器不支持 JPEG 封面重编码');
  }
  return dataUrl.slice(prefix.length);
}

/** 解码用户选择的本地图片，1:1 居中裁剪缩放并重编码为无元数据 JPEG（<=512px 且 <=128 KiB）。 */
export async function processLocalCoverImageFile(file: File): Promise<PlaylistCoverImage> {
  if (!file || file.size <= 0) {
    throw new Error('所选图片文件为空');
  }
  if (file.size > MAX_INPUT_IMAGE_BYTES) {
    throw new Error('所选图片文件超过 16 MiB 上限');
  }
  const source = await decodeImageElement(file).catch(() => {
    throw new Error('无法解码图片，请选择有效的 PNG / JPEG / WebP 图片');
  });
  try {
    const srcW = source.width;
    const srcH = source.height;
    if (!Number.isFinite(srcW) || !Number.isFinite(srcH) || srcW < 1 || srcH < 1) {
      throw new Error('图片尺寸无效');
    }
    const cropSide = Math.min(srcW, srcH);
    const sx = Math.floor((srcW - cropSide) / 2);
    const sy = Math.floor((srcH - cropSide) / 2);

    const sides = FALLBACK_SIDES.map((limit) => Math.min(cropSide, limit)).filter(
      (v, idx, arr) => v >= 1 && arr.indexOf(v) === idx
    );

    for (const targetSide of sides) {
      const canvas = document.createElement('canvas');
      canvas.width = targetSide;
      canvas.height = targetSide;
      const ctx = canvas.getContext('2d');
      if (!ctx) throw new Error('无法初始化图像画布');
      ctx.fillStyle = '#000000';
      ctx.fillRect(0, 0, targetSide, targetSide);
      ctx.imageSmoothingEnabled = true;
      ctx.imageSmoothingQuality = 'high';
      source.draw(ctx, sx, sy, cropSide, cropSide, targetSide, targetSide);

      for (const quality of JPEG_QUALITIES) {
        const base64 = encodeCanvasJpegBase64(canvas, quality);
        const pad = base64.endsWith('==') ? 2 : base64.endsWith('=') ? 1 : 0;
        const decodedBytes = (base64.length / 4) * 3 - pad;
        if (decodedBytes <= PLAYLIST_COVER_MAX_BYTES) {
          return await verifySingleCoverInBrowser(
            {
              mimeType: 'image/jpeg',
              width: targetSide,
              height: targetSide,
              dataBase64: base64,
            },
            '自选封面'
          );
        }
      }
    }
    throw new Error('封面压缩后仍超过 128 KiB 限制，请换用更简洁的图片');
  } finally {
    source.close();
  }
}
