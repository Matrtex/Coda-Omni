// 本地离线音频导入工具：支持 MP3/FLAC/M4A/WAV/OGG 音频解析、内嵌封面提取与伴生 LRC 歌词匹配

import type { Song } from '@coda-omni/core';

export interface ImportedLocalTrack {
  song: Song;
  objectUrl: string;
  lrcText?: string;
}

/** 为无封面的本地歌曲按曲名哈希生成柔和渐变矢量封面 */
export function generateCoverDataUri(title: string, subtitle = ''): string {
  let hash = 2166136261;
  const seed = `${title}|${subtitle}`;
  for (let i = 0; i < seed.length; i++) {
    hash ^= seed.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  const h1 = Math.abs(hash) % 360;
  const h2 = (h1 + 48) % 360;
  const h3 = (h1 + 112) % 360;
  const initial = (title.trim()[0] || '♪').replace(/[<>&"']/g, '');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 320">
    <defs>
      <linearGradient id="g" x1="0%" y1="0%" x2="100%" y2="100%">
        <stop offset="0%" stop-color="hsl(${h1},68%,46%)" />
        <stop offset="55%" stop-color="hsl(${h2},62%,32%)" />
        <stop offset="100%" stop-color="hsl(${h3},58%,22%)" />
      </linearGradient>
    </defs>
    <rect width="320" height="320" fill="url(#g)" />
    <circle cx="240" cy="84" r="96" fill="rgba(255,255,255,0.12)" />
    <circle cx="76" cy="246" r="110" fill="rgba(0,0,0,0.16)" />
    <text x="50%" y="54%" dominant-baseline="middle" text-anchor="middle" fill="rgba(255,255,255,0.86)" font-size="116" font-weight="700" font-family="system-ui,sans-serif">${initial}</text>
  </svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

/** 轻量读取 MP3 文件 ID3v2 APIC 内嵌专辑封面 */
async function tryExtractEmbeddedCover(file: File): Promise<string | undefined> {
  try {
    const header = new Uint8Array(await file.slice(0, 10).arrayBuffer());
    // 识别 "ID3" 文件头
    if (header[0] !== 0x49 || header[1] !== 0x44 || header[2] !== 0x33) return undefined;
    const tagSize =
      ((header[6]! & 0x7f) << 21) |
      ((header[7]! & 0x7f) << 14) |
      ((header[8]! & 0x7f) << 7) |
      (header[9]! & 0x7f);
    const limit = Math.min(tagSize + 10, 4 * 1024 * 1024);
    const bytes = new Uint8Array(await file.slice(0, limit).arrayBuffer());
    const version = header[3]!;
    let offset = 10;

    while (offset + 10 < bytes.length) {
      const frameId = String.fromCharCode(
        bytes[offset]!,
        bytes[offset + 1]!,
        bytes[offset + 2]!,
        bytes[offset + 3]!
      );
      if (!/^[A-Z0-9]{4}$/.test(frameId)) break;
      const frameSize =
        version === 4
          ? ((bytes[offset + 4]! & 0x7f) << 21) |
            ((bytes[offset + 5]! & 0x7f) << 14) |
            ((bytes[offset + 6]! & 0x7f) << 7) |
            (bytes[offset + 7]! & 0x7f)
          : (bytes[offset + 4]! << 24) |
            (bytes[offset + 5]! << 16) |
            (bytes[offset + 6]! << 8) |
            bytes[offset + 7]!;
      const bodyStart = offset + 10;
      const bodyEnd = Math.min(bytes.length, bodyStart + frameSize);
      if (frameId === 'APIC' && frameSize > 16) {
        const encoding = bytes[bodyStart]!;
        let p = bodyStart + 1;
        let mime = '';
        while (p < bodyEnd && bytes[p] !== 0) {
          mime += String.fromCharCode(bytes[p]!);
          p++;
        }
        p += 2; // 跳过 0x00 和 picture type
        // 跳过 description
        if (encoding === 1 || encoding === 2) {
          while (p + 1 < bodyEnd && !(bytes[p] === 0 && bytes[p + 1] === 0)) p += 2;
          p += 2;
        } else {
          while (p < bodyEnd && bytes[p] !== 0) p++;
          p += 1;
        }
        if (p < bodyEnd) {
          const blob = new Blob([bytes.slice(p, bodyEnd)], { type: mime || 'image/jpeg' });
          return URL.createObjectURL(blob);
        }
      }
      offset = bodyEnd;
    }
  } catch {
    return undefined;
  }
  return undefined;
}

/** 通过浏览器 Audio 元素探测定长 */
function probeAudioDurationMs(objectUrl: string): Promise<number | undefined> {
  return new Promise((resolve) => {
    const audio = new Audio();
    audio.preload = 'metadata';
    const timer = setTimeout(() => resolve(undefined), 3000);
    audio.onloadedmetadata = () => {
      clearTimeout(timer);
      resolve(Number.isFinite(audio.duration) ? Math.round(audio.duration * 1000) : undefined);
    };
    audio.onerror = () => {
      clearTimeout(timer);
      resolve(undefined);
    };
    audio.src = objectUrl;
  });
}

/** 批量解析用户选择或拖入的本地音频与伴生 .lrc 文件 */
export async function parseLocalFiles(fileList: FileList | File[]): Promise<ImportedLocalTrack[]> {
  const files = Array.from(fileList);
  const lrcMap = new Map<string, string>();
  const audioFiles: File[] = [];

  for (const f of files) {
    const lower = f.name.toLowerCase();
    if (lower.endsWith('.lrc') || lower.endsWith('.ttml')) {
      const stem = f.name.replace(/\.[^.]+$/, '').toLowerCase();
      lrcMap.set(stem, await f.text());
    } else if (
      f.type.startsWith('audio/') ||
      /\.(mp3|flac|m4a|aac|wav|ogg|opus|webm)$/i.test(lower)
    ) {
      audioFiles.push(f);
    }
  }

  const imported: ImportedLocalTrack[] = [];
  for (const file of audioFiles) {
    const baseName = file.name.replace(/\.[^.]+$/, '');
    const parts = baseName.split(/\s+-\s+/);
    const artist = parts.length >= 2 ? parts[0]!.trim() : '本地音乐';
    const title = parts.length >= 2 ? parts.slice(1).join(' - ').trim() : baseName;

    const objectUrl = URL.createObjectURL(file);
    const [durationMs, embeddedCover] = await Promise.all([
      probeAudioDurationMs(objectUrl),
      tryExtractEmbeddedCover(file),
    ]);

    const ext = file.name.split('.').pop()?.toLowerCase() || 'audio';
    const song: Song = {
      id: `local-${Date.now()}-${Math.random().toString(36).slice(2, 8)}`,
      sourceId: 'local',
      kind: 'local',
      title,
      artists: [{ name: artist }],
      album: { name: '本地离线曲库' },
      durationMs,
      coverUrl: embeddedCover || generateCoverDataUri(title, artist),
      data: {
        fileName: file.name,
        size: file.size,
        format: ext,
      },
    };

    imported.push({
      song,
      objectUrl,
      lrcText: lrcMap.get(baseName.toLowerCase()),
    });
  }

  return imported;
}
