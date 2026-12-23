// 鸿蒙元服务领域模型与原生 LRC/YRC/TTML 歌词解析器（ArkTS 强类型定义）。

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
  translation: string;
}

export interface CommentBrief {
  id: string;
  nickname: string;
  content: string;
  likedCount: number;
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
  if (key === 'high' || key === 'exhigh') return '320k';
  if (key === 'standard') return '128k';
  return 'HQ';
}

export function formatDuration(seconds: number): string {
  const safe = Math.max(0, Math.floor(seconds || 0));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return `${m.toString().padStart(2, '0')}:${s.toString().padStart(2, '0')}`;
}

function parseTimestampSec(raw: string): number {
  const s = raw.trim();
  if (!s) return 0;
  if (s.endsWith('ms')) return (Number.parseFloat(s.slice(0, -2)) || 0) / 1000;
  if (s.endsWith('s')) return Number.parseFloat(s.slice(0, -1)) || 0;
  const parts = s.split(':');
  if (parts.length === 3) {
    return (Number.parseFloat(parts[0]) || 0) * 3600 + (Number.parseFloat(parts[1]) || 0) * 60 + (Number.parseFloat(parts[2]) || 0);
  }
  if (parts.length === 2) {
    return (Number.parseFloat(parts[0]) || 0) * 60 + (Number.parseFloat(parts[1]) || 0);
  }
  return Number.parseFloat(s) || 0;
}

function decodeHtmlEntities(raw: string): string {
  if (!raw.includes('&')) return raw;
  return raw
    .replace(/&nbsp;/gi, ' ')
    .replace(/&apos;/gi, "'")
    .replace(/&#39;/g, "'")
    .replace(/&quot;/gi, '"')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&amp;/gi, '&');
}

function parseYrcLines(raw: string): LyricLine[] {
  const rows: LyricLine[] = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const wordRe = /\((\d+),(\d+),\d+\)(.*?)(?=\(\d+,\d+,\d+\)|$)/g;
  const lines = raw.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('{')) continue;
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;
    const startSec = (Number.parseInt(lm[1], 10) || 0) / 1000;
    const body = lm[3] ?? '';
    wordRe.lastIndex = 0;
    let text = '';
    let wm = wordRe.exec(body);
    while (wm !== null) {
      text += decodeHtmlEntities(wm[3] ?? '');
      wm = wordRe.exec(body);
    }
    const clean = text.trim();
    if (clean.length > 0) rows.push({ time: startSec, text: clean, translation: '' });
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseQrcLines(raw: string): LyricLine[] {
  const rows: LyricLine[] = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const headerRe = /^\[[a-zA-Z]+:/;
  const wordRe = /([\s\S]*?)\((\d+),(\d+)\)/g;
  let hasQrcToken = false;
  const lines = raw.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('{') || headerRe.test(trimmed)) continue;
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;
    const startSec = (Number.parseInt(lm[1], 10) || 0) / 1000;
    const body = lm[3] ?? '';
    wordRe.lastIndex = 0;
    let text = '';
    let matched = false;
    let wm = wordRe.exec(body);
    while (wm !== null) {
      hasQrcToken = true;
      matched = true;
      text += decodeHtmlEntities(wm[1] ?? '');
      wm = wordRe.exec(body);
    }
    const clean = matched
      ? text.trim()
      : !body.startsWith('(') && !body.startsWith('<')
        ? decodeHtmlEntities(body).trim()
        : '';
    if (clean.length > 0) rows.push({ time: startSec, text: clean, translation: '' });
  }
  if (!hasQrcToken) return [];
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseKrcLines(raw: string): LyricLine[] {
  const rows: LyricLine[] = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const wordRe = /<(\d+),(\d+),\d+>([^<]*)/g;
  const lines = raw.split(/\r?\n/);
  for (let i = 0; i < lines.length; i++) {
    const trimmed = lines[i].trim();
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;
    const startSec = (Number.parseInt(lm[1], 10) || 0) / 1000;
    const body = lm[3] ?? '';
    const firstTag = body.indexOf('<');
    let text = firstTag > 0 ? decodeHtmlEntities(body.slice(0, firstTag)) : '';
    wordRe.lastIndex = 0;
    let matched = false;
    let wm = wordRe.exec(body);
    while (wm !== null) {
      matched = true;
      text += decodeHtmlEntities(wm[3] ?? '');
      wm = wordRe.exec(body);
    }
    const clean = text.trim();
    if (matched && clean.length > 0) rows.push({ time: startSec, text: clean, translation: '' });
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseTtmlLines(xmlText: string): LyricLine[] {
  const rows: LyricLine[] = [];
  const pRe = /<p\b([^>]*)>([\s\S]*?)<\/p>/gi;
  const spanRe = /<span\b([^>]*)>([\s\S]*?)<\/span>/gi;
  pRe.lastIndex = 0;
  let pm = pRe.exec(xmlText);
  while (pm !== null) {
    const beginM = /\bbegin\s*=\s*"([^"]*)"/i.exec(pm[1] ?? '');
    if (beginM !== null) {
      const startSec = parseTimestampSec(beginM[1]);
      let mainText = '';
      let trans = '';
      const pInner = pm[2] ?? '';
      spanRe.lastIndex = 0;
      let sm = spanRe.exec(pInner);
      while (sm !== null) {
        const roleM = /\bttm:role\s*=\s*"([^"]*)"/i.exec(sm[1] ?? '');
        const role = roleM ? roleM[1] : '';
        const content = decodeHtmlEntities((sm[2] ?? '').replace(/<[^>]+>/g, ''));
        if (role === 'x-translation') {
          trans = trans ? `${trans} ${content.trim()}` : content.trim();
        } else if (role !== 'x-roman' && role !== 'x-bg') {
          mainText += content;
        }
        sm = spanRe.exec(pInner);
      }
      const clean = (mainText || decodeHtmlEntities(pInner.replace(/<[^>]+>/g, ''))).trim();
      if (clean.length > 0) rows.push({ time: startSec, text: clean, translation: trans });
    }
    pm = pRe.exec(xmlText);
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseRawLrcLines(raw: string): LyricLine[] {
  if (!raw) return [];
  const rows: LyricLine[] = [];
  const timeRe = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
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
    const text = decodeHtmlEntities(line.replace(timeRe, '')).trim();
    if (stamps.length === 0 || !text) continue;
    for (let j = 0; j < stamps.length; j++) {
      rows.push({ time: stamps[j], text, translation: '' });
    }
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseAutoDetectLines(raw: string): LyricLine[] {
  const trimmed = raw.trim();
  if (!trimmed) return [];
  let rows: LyricLine[] = [];
  if (trimmed.includes('<tt') || trimmed.includes('<p ')) rows = parseTtmlLines(trimmed);
  if (rows.length === 0 && trimmed.includes('<') && trimmed.includes('>') && trimmed.includes(',')) {
    rows = parseKrcLines(trimmed);
  }
  if (rows.length === 0 && trimmed.includes('](') && trimmed.includes(',')) rows = parseYrcLines(trimmed);
  if (rows.length === 0 && trimmed.includes('(') && trimmed.includes(')') && trimmed.includes(',')) {
    rows = parseQrcLines(trimmed);
  }
  if (rows.length === 0) rows = parseRawLrcLines(trimmed);
  return rows;
}

export function parseLrcText(raw: string, translationRaw: string = ''): LyricLine[] {
  const rows = parseAutoDetectLines(raw);
  if (translationRaw) {
    const valid = parseAutoDetectLines(translationRaw)
      .filter((item) => item.text.trim().length > 0 && item.text.trim() !== '//')
      .sort((a, b) => a.time - b.time);
    const usedMain: boolean[] = rows.map((r) => r.translation.length > 0);
    const usedAux: boolean[] = valid.map(() => false);
    const tol = 0.5;

    for (let j = 0; j < valid.length; j++) {
      const aux = valid[j];
      for (let i = 0; i < rows.length; i++) {
        if (usedMain[i]) continue;
        if (Math.abs(rows[i].time - aux.time) < 0.001) {
          rows[i].translation = aux.text;
          usedMain[i] = true;
          usedAux[j] = true;
          break;
        }
        if (rows[i].time > aux.time + 0.001) break;
      }
    }

    for (let j = 0; j < valid.length; j++) {
      if (usedAux[j]) continue;
      const aux = valid[j];
      let prevBound = -1e12;
      for (let p = j - 1; p >= 0; p--) {
        if (valid[p].time < aux.time) {
          prevBound = valid[p].time + 0.001;
          break;
        }
      }
      let nextBound = 1e12;
      for (let n = j + 1; n < valid.length; n++) {
        if (valid[n].time > aux.time) {
          nextBound = valid[n].time - 0.001;
          break;
        }
      }
      const lo = Math.max(prevBound, aux.time - tol);
      const hi = Math.min(nextBound, aux.time + tol);
      if (lo > hi) continue;

      let bestIdx = -1;
      let bestDiff = tol + 0.001;
      for (let i = 0; i < rows.length; i++) {
        if (usedMain[i]) continue;
        if (rows[i].time < lo) continue;
        if (rows[i].time > hi) break;
        const diff = Math.abs(rows[i].time - aux.time);
        if (diff < bestDiff) {
          bestDiff = diff;
          bestIdx = i;
        }
      }
      if (bestIdx >= 0) {
        rows[bestIdx].translation = aux.text;
        usedMain[bestIdx] = true;
        usedAux[j] = true;
      }
    }
  }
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
