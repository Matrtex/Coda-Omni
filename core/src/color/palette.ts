// 封面动态主色调量化与流光背景色板提取算法（纯数值计算，跨端通用）

export interface RGBColor {
  r: number;
  g: number;
  b: number;
}

export interface ArtworkPalette {
  /** 4 个用于流光背景的层次色（HEX） */
  blobs: [string, string, string, string];
  /** 页面高亮强调色（HEX） */
  accent: string;
  /** 详情页底色（HEX） */
  surface: string;
  /** 封面整体是否偏浅色 */
  isLight: boolean;
}

export const DEFAULT_PALETTE: ArtworkPalette = {
  blobs: ['#2d3a6e', '#59336e', '#1b4965', '#15192b'],
  accent: '#fc3c44',
  surface: '#161822',
  isLight: false,
};

function clamp(v: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, v));
}

export function rgbToHex({ r, g, b }: RGBColor): string {
  const hex = (n: number) => clamp(Math.round(n), 0, 255).toString(16).padStart(2, '0');
  return `#${hex(r)}${hex(g)}${hex(b)}`;
}

function rgbToHsl({ r, g, b }: RGBColor): { h: number; s: number; l: number } {
  const rn = r / 255;
  const gn = g / 255;
  const bn = b / 255;
  const max = Math.max(rn, gn, bn);
  const min = Math.min(rn, gn, bn);
  const l = (max + min) / 2;
  let h = 0;
  let s = 0;
  if (max !== min) {
    const d = max - min;
    s = l > 0.5 ? d / (2 - max - min) : d / (max + min);
    switch (max) {
      case rn:
        h = (gn - bn) / d + (gn < bn ? 6 : 0);
        break;
      case gn:
        h = (bn - rn) / d + 2;
        break;
      default:
        h = (rn - gn) / d + 4;
        break;
    }
    h /= 6;
  }
  return { h, s, l };
}

function hslToRgb(h: number, s: number, l: number): RGBColor {
  if (s === 0) {
    const v = Math.round(l * 255);
    return { r: v, g: v, b: v };
  }
  const hue2rgb = (p: number, q: number, t: number) => {
    let tn = t;
    if (tn < 0) tn += 1;
    if (tn > 1) tn -= 1;
    if (tn < 1 / 6) return p + (q - p) * 6 * tn;
    if (tn < 1 / 2) return q;
    if (tn < 2 / 3) return p + (q - p) * (2 / 3 - tn) * 6;
    return p;
  };
  const q = l < 0.5 ? l * (1 + s) : l + s - l * s;
  const p = 2 * l - q;
  return {
    r: Math.round(hue2rgb(p, q, h + 1 / 3) * 255),
    g: Math.round(hue2rgb(p, q, h) * 255),
    b: Math.round(hue2rgb(p, q, h - 1 / 3) * 255),
  };
}

/** 校正流光色彩，避免纯黑或过曝白导致文字不可读 */
function tuneFluidColor(rgb: RGBColor, targetLightness: number, minSat = 0.28): RGBColor {
  const hsl = rgbToHsl(rgb);
  const s = hsl.s < 0.08 ? hsl.s : clamp(Math.max(hsl.s * 1.15, minSat), 0.15, 0.78);
  const l = clamp(hsl.l * 0.55 + targetLightness * 0.45, 0.14, 0.52);
  return hslToRgb(hsl.h, s, l);
}

/**
 * 从 RGBA 像素数组提取封面动态调色板
 * 使用 4-bit 色彩空间桶量化 + 饱和度加权排序，速度快、无随机抖动
 */
export function extractPaletteFromPixels(rgba: Uint8ClampedArray | Uint8Array): ArtworkPalette {
  if (rgba.length < 4) return DEFAULT_PALETTE;

  const buckets = new Map<number, { r: number; g: number; b: number; count: number }>();
  let totalLuma = 0;
  let validPixels = 0;

  // 步进采样，兼顾精度与极速响应
  const stride = Math.max(1, Math.floor(rgba.length / 4 / 1024)) * 4;
  for (let i = 0; i + 3 < rgba.length; i += stride) {
    const a = rgba[i + 3]!;
    if (a < 128) continue;
    const r = rgba[i]!;
    const g = rgba[i + 1]!;
    const b = rgba[i + 2]!;
    totalLuma += 0.2126 * r + 0.7152 * g + 0.0722 * b;
    validPixels++;

    const key = ((r >> 4) << 8) | ((g >> 4) << 4) | (b >> 4);
    const entry = buckets.get(key);
    if (entry) {
      entry.r += r;
      entry.g += g;
      entry.b += b;
      entry.count += 1;
    } else {
      buckets.set(key, { r, g, b, count: 1 });
    }
  }

  if (validPixels === 0 || buckets.size === 0) return DEFAULT_PALETTE;

  const avgLuma = totalLuma / validPixels;
  const candidates = Array.from(buckets.values()).map((entry) => {
    const rgb: RGBColor = {
      r: entry.r / entry.count,
      g: entry.g / entry.count,
      b: entry.b / entry.count,
    };
    const hsl = rgbToHsl(rgb);
    // 给适中亮度与高饱和颜色加权，让流光更有封面氛围
    const vibrancy = (0.35 + hsl.s * 1.4) * (1 - Math.abs(hsl.l - 0.45));
    const score = entry.count * Math.max(0.15, vibrancy);
    return { rgb, hsl, score };
  });

  candidates.sort((a, b) => b.score - a.score);

  const picked: RGBColor[] = [];
  for (const cand of candidates) {
    if (picked.length >= 4) break;
    const tooClose = picked.some((p) => {
      const dr = p.r - cand.rgb.r;
      const dg = p.g - cand.rgb.g;
      const db = p.b - cand.rgb.b;
      return Math.sqrt(dr * dr + dg * dg + db * db) < 42;
    });
    if (!tooClose) picked.push(cand.rgb);
  }

  while (picked.length < 4) {
    const base = picked[0] ?? { r: 65, g: 82, b: 145 };
    const hsl = rgbToHsl(base);
    picked.push(hslToRgb((hsl.h + 0.09 * picked.length) % 1, clamp(hsl.s, 0.25, 0.7), 0.25));
  }

  const c0 = tuneFluidColor(picked[0]!, 0.34);
  const c1 = tuneFluidColor(picked[1]!, 0.28);
  const c2 = tuneFluidColor(picked[2]!, 0.22);
  const c3 = tuneFluidColor(picked[3]!, 0.16, 0.18);

  const accentHsl = rgbToHsl(picked[0]!);
  const accentRgb = hslToRgb(
    accentHsl.h,
    clamp(Math.max(accentHsl.s, 0.58), 0.58, 0.9),
    clamp(accentHsl.l, 0.52, 0.66)
  );
  const surfaceRgb = hslToRgb(accentHsl.h, clamp(accentHsl.s * 0.55, 0.1, 0.42), 0.12);

  return {
    blobs: [rgbToHex(c0), rgbToHex(c1), rgbToHex(c2), rgbToHex(c3)],
    accent: rgbToHex(accentRgb),
    surface: rgbToHex(surfaceRgb),
    isLight: avgLuma > 165,
  };
}
