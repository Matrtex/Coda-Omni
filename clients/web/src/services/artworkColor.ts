// 浏览器端封面动态取色（调用 @coda-omni/core 量化算法 + 内存缓存）

import { DEFAULT_PALETTE, extractPaletteFromPixels } from '@coda-omni/core';
import type { ArtworkPalette } from '@coda-omni/core';
import { buildProxiedImageUrl } from './bridgeApi';

const paletteCache = new Map<string, ArtworkPalette>();

export async function extractArtworkPalette(rawUrl?: string): Promise<ArtworkPalette> {
  if (!rawUrl) return DEFAULT_PALETTE;
  const cached = paletteCache.get(rawUrl);
  if (cached) return cached;

  const imgUrl = buildProxiedImageUrl(rawUrl) ?? rawUrl;
  return new Promise<ArtworkPalette>((resolve) => {
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      try {
        const size = 48;
        const canvas = document.createElement('canvas');
        canvas.width = size;
        canvas.height = size;
        const ctx = canvas.getContext('2d');
        if (!ctx) {
          resolve(DEFAULT_PALETTE);
          return;
        }
        ctx.drawImage(img, 0, 0, size, size);
        const { data } = ctx.getImageData(0, 0, size, size);
        const palette = extractPaletteFromPixels(data);
        paletteCache.set(rawUrl, palette);
        resolve(palette);
      } catch {
        resolve(DEFAULT_PALETTE);
      }
    };
    img.onerror = () => resolve(DEFAULT_PALETTE);
    img.src = imgUrl;
  });
}
