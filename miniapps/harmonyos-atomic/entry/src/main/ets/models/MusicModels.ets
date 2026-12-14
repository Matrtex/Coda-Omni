// 鸿蒙元服务领域模型与原生 LRC 歌词解析器（ArkTS 强类型定义）。

export interface TrackItem {
  id: string;
  title: string;
  artist: string;
  album: string;
  coverUrl: string;
  duration: number;
  quality: string;
  pluginId: string;
  sourceName: string;
  audioUrl?: string;
}

export interface PluginBrief {
  id: string;
  name: string;
  version: string;
  enabled: boolean;
}

export interface LyricLine {
  time: number;
  text: string;
}

export type PlayMode = 'sequence' | 'single' | 'shuffle';

export interface PlayStats {
  totalPlays: number;
  totalSeconds: number;
  topArtist: string;
}

export function formatQualityLabel(quality: string): string {
  const key = (quality || '').toLowerCase();
  if (key === 'hires') return 'Hi-Res';
  if (key === 'lossless' || key === 'flac') return 'FLAC';
  if (key === 'high') return '320k';
  if (key === 'standard') return '128k';
  return 'HQ';
}

export function formatDuration(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds || 0));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return `${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}`;
}

export function parseLrcText(raw: string): LyricLine[] {
  if (!raw) return [];
  const rows: LyricLine[] = [];
  const timeRe = /\[(\d{1,3}):(\d{2})(?:\.(\d{1,3}))?\]/g;
  const rawLines = raw.split(/\r?\n/);

  for (let i = 0; i < rawLines.length; i++) {
    const line = rawLines[i].trim();
    if (!line) continue;
    const stamps: number[] = [];
    timeRe.lastIndex = 0;
    let match = timeRe.exec(line);
    while (match !== null) {
      const min = Number.parseInt(match[1], 10) || 0;
      const sec = Number.parseInt(match[2], 10) || 0;
      const ms = Number.parseInt((match[3] || '0').padEnd(3, '0').slice(0, 3), 10) || 0;
      stamps.push(min * 60 + sec + ms / 1000);
      match = timeRe.exec(line);
    }
    const text = line.replace(timeRe, '').trim();
    if (stamps.length === 0 || !text) continue;
    for (let j = 0; j < stamps.length; j++) {
      rows.push({ time: stamps[j], text });
    }
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

export function locateLyricIndex(lyrics: LyricLine[], currentTime: number, offsetSec: number): number {
  if (lyrics.length === 0) return -1;
  const target = currentTime + offsetSec;
  if (target < lyrics[0].time) return -1;

  let lo = 0;
  let hi = lyrics.length - 1;
  let ans = 0;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lyrics[mid].time <= target) {
      ans = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }
  return ans;
}
