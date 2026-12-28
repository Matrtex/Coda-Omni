// 歌词辅助工具：HTML 实体解码、纯音乐判定、偏移与逐字单调性规整、KRC 内嵌语言轨与两阶段双轨对齐。

import type { LyricLine, LyricWord } from './parser.js';

const MAX_OFFSET_MS = 600_000;
const MAX_KRC_LANGUAGE_LEN = 512 * 1024;

/** 识别仅表示纯音乐/无人声的占位行 */
const PURE_MUSIC_PATTERNS: RegExp[] = [
  /^\s*纯音乐\s*[，,。!！\s]*请欣赏\s*[。!！]*\s*$/,
  /^\s*此歌曲为没有填词的纯音乐.*$/,
  /^\s*该歌曲为纯音乐.*$/,
  /^\s*没有填词的纯音乐.*$/,
  /^\s*纯音乐\s*$/,
  /^\s*pure\s+music\s*$/i,
  /^\s*instrumental\s*$/i,
];

/** 判断歌词文本是否为纯音乐提示占位句 */
export function isPureMusicNotice(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed) return false;
  return PURE_MUSIC_PATTERNS.some((re) => re.test(trimmed));
}

/** 归一化文本用于检测与原文实质完全一致的冗余译文 */
export function isRedundantTranslation(mainText: string, translation: string): boolean {
  const norm = (s: string) => s.replace(/[\s\u3000\u00a0]+/g, ' ').trim().toLowerCase();
  const m = norm(mainText);
  const t = norm(translation);
  return Boolean(m) && m === t;
}

/** 解析标准 [offset:±ms] 标签（正值提前、负值延后，限制在 ±10 分钟内） */
export function parseOffsetTag(raw: string): number {
  const match = /^\s*\[offset:\s*([+-]?\d+)\s*\]\s*$/im.exec(raw);
  if (!match) return 0;
  const parsed = parseInt(match[1]!, 10);
  if (!Number.isFinite(parsed)) return 0;
  return Math.max(-MAX_OFFSET_MS, Math.min(MAX_OFFSET_MS, parsed));
}

/** 将全局 [offset:±ms] 应用到毫秒时间戳并钳位到 >= 0 */
export function applyOffsetMs(ms: number, offsetMs: number): number {
  if (!offsetMs) return Math.max(0, ms);
  return Math.max(0, ms - offsetMs);
}

/** 解包 QQ 音乐原始 XML 外壳（<QrcInfos><Lyric_1 LyricContent="..."/>） */
export function unwrapQrcXml(raw: string): string {
  if (!raw.includes('LyricContent=')) return raw;
  const m = /LyricContent\s*=\s*(?:"([^"]*)"|'([^']*)')/i.exec(raw);
  if (!m) return raw;
  return decodeHtmlEntities(m[1] ?? m[2] ?? '');
}

/** 跨运行环境（Node / 浏览器）安全解码 Base64 为 UTF-8 字符串 */
function decodeBase64Utf8(b64: string): string | null {
  const clean = b64.replace(/\s+/g, '');
  if (!clean || clean.length > MAX_KRC_LANGUAGE_LEN) return null;
  try {
    if (typeof Buffer !== 'undefined') {
      return Buffer.from(clean, 'base64').toString('utf8');
    }
    if (typeof atob === 'function') {
      const bin = atob(clean);
      const bytes = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      return new TextDecoder('utf-8').decode(bytes);
    }
  } catch {
    return null;
  }
  return null;
}

/** 提取 KRC 头部 [language:<base64>] 内嵌翻译（type=1）与音译（type=0）轨 */
export function extractKrcLanguageTracks(
  krcText: string
): { translations: string[]; romanizations: string[] } | null {
  const match = /^\s*\[language:([^\]]+)\]\s*$/im.exec(krcText);
  if (!match) return null;
  const decoded = decodeBase64Utf8(match[1]!);
  if (!decoded) return null;
  try {
    const parsed = JSON.parse(decoded) as {
      content?: Array<{ type?: number; lyricContent?: unknown[] }>;
    };
    if (!Array.isArray(parsed?.content)) return null;
    const translations: string[] = [];
    const romanizations: string[] = [];
    for (const entry of parsed.content) {
      if (!Array.isArray(entry?.lyricContent)) continue;
      if (entry.type === 1 && translations.length === 0) {
        for (const row of entry.lyricContent) {
          const text = Array.isArray(row) ? row.map((s) => String(s ?? '')).join('').trim() : '';
          translations.push(text === '//' ? '' : decodeHtmlEntities(text));
        }
      } else if (entry.type === 0 && romanizations.length === 0) {
        for (const row of entry.lyricContent) {
          const parts = Array.isArray(row)
            ? row.map((s) => decodeHtmlEntities(String(s ?? '')).trim()).filter(Boolean)
            : [];
          const text = parts.join(' ').replace(/\s+/g, ' ').trim();
          romanizations.push(text === '//' ? '' : text);
        }
      }
    }
    if (translations.length === 0 && romanizations.length === 0) return null;
    return { translations, romanizations };
  } catch {
    return null;
  }
}

/** 保持字序不变，修正逐字数组中的倒挂起始时刻与重叠结束时刻，确保游标单调平滑推进 */
export function normalizeWordTimeline(words: LyricWord[]): void {
  if (words.length === 0) return;
  words[0]!.startMs = Math.max(0, words[0]!.startMs);
  words[0]!.endMs = Math.max(words[0]!.endMs, words[0]!.startMs + 1);
  for (let i = 1; i < words.length; i++) {
    const prev = words[i - 1]!;
    const cur = words[i]!;
    cur.startMs = Math.max(0, cur.startMs);
    if (cur.startMs < prev.startMs) {
      cur.startMs = prev.endMs;
    } else if (prev.endMs > cur.startMs && cur.startMs > prev.startMs) {
      prev.endMs = cur.startMs;
    }
    cur.endMs = Math.max(cur.endMs, cur.startMs + 1);
  }
}

/** 解码歌词正文与属性中常见的 HTML/XML 命名与数字实体 */
export function decodeHtmlEntities(text: string): string {
  if (!text || !text.includes('&')) return text;
  return text
    .replace(/&nbsp;/gi, ' ')
    .replace(/&apos;/gi, "'")
    .replace(/&quot;/gi, '"')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&#x([0-9a-f]+);/gi, (_, hex: string) => {
      const cp = parseInt(hex, 16);
      return Number.isFinite(cp) && cp > 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : _;
    })
    .replace(/&#(\d+);/g, (_, dec: string) => {
      const cp = parseInt(dec, 10);
      return Number.isFinite(cp) && cp > 0 && cp <= 0x10ffff ? String.fromCodePoint(cp) : _;
    })
    .replace(/&amp;/gi, '&');
}

/** 同步修剪逐字数组首尾空白，确保拼接文本与行文本 100% 一致 */
export function normalizeTrimmedWords(words: LyricWord[]): string {
  while (words.length > 0 && !words[0]!.text.trim()) {
    words.shift();
  }
  while (words.length > 0 && !words[words.length - 1]!.text.trim()) {
    words.pop();
  }
  if (words.length === 0) return '';
  words[0] = { ...words[0]!, text: words[0]!.text.trimStart() };
  const lastIdx = words.length - 1;
  words[lastIdx] = { ...words[lastIdx]!, text: words[lastIdx]!.text.trimEnd() };
  return words.map((w) => w.text).join('');
}

/** 两阶段邻域约束双轨对齐：先精确消费匹配，再在相邻译文时间边界内就近消费匹配 */
export function mergeAuxLines(
  mainLines: LyricLine[],
  auxLines: LyricLine[],
  field: 'translation' | 'romanization',
  toleranceMs = 500
): void {
  if (auxLines.length === 0 || mainLines.length === 0) return;

  const validAux = auxLines
    .filter((aux) => {
      const t = aux.text.trim();
      return Boolean(t) && t !== '//';
    })
    .sort((a, b) => a.startMs - b.startMs);
  if (validAux.length === 0) return;

  const usedMain = new Uint8Array(mainLines.length);
  for (let i = 0; i < mainLines.length; i++) {
    if (mainLines[i]![field]) usedMain[i] = 1;
  }
  const usedAux = new Uint8Array(validAux.length);

  // 第一阶段：毫秒精确匹配并消费双方，杜绝同一译文被邻行重复复用
  for (let j = 0; j < validAux.length; j++) {
    const aux = validAux[j]!;
    for (let i = 0; i < mainLines.length; i++) {
      if (usedMain[i]) continue;
      if (mainLines[i]!.startMs === aux.startMs) {
        if (field !== 'translation' || !isRedundantTranslation(mainLines[i]!.text, aux.text)) {
          mainLines[i]![field] = aux.text;
        }
        usedMain[i] = 1;
        usedAux[j] = 1;
        break;
      }
      if (mainLines[i]!.startMs > aux.startMs) break;
    }
  }

  // 第二阶段：在相邻不同时间戳的辅助行边界内，按时间容差匹配最近未消费主行
  for (let j = 0; j < validAux.length; j++) {
    if (usedAux[j]) continue;
    const aux = validAux[j]!;

    let prevMs = -Infinity;
    for (let p = j - 1; p >= 0; p--) {
      if (validAux[p]!.startMs < aux.startMs) {
        prevMs = validAux[p]!.startMs;
        break;
      }
    }
    let nextMs = Infinity;
    for (let n = j + 1; n < validAux.length; n++) {
      if (validAux[n]!.startMs > aux.startMs) {
        nextMs = validAux[n]!.startMs;
        break;
      }
    }

    const lo = Math.max(prevMs + 1, aux.startMs - toleranceMs);
    const hi = Math.min(nextMs - 1, aux.startMs + toleranceMs);
    if (lo > hi) continue;

    let bestIdx = -1;
    let bestDiff = toleranceMs + 1;
    for (let i = 0; i < mainLines.length; i++) {
      if (usedMain[i]) continue;
      const ms = mainLines[i]!.startMs;
      if (ms < lo) continue;
      if (ms > hi) break;
      const diff = Math.abs(ms - aux.startMs);
      if (diff < bestDiff) {
        bestDiff = diff;
        bestIdx = i;
      }
    }

    if (bestIdx >= 0) {
      if (field !== 'translation' || !isRedundantTranslation(mainLines[bestIdx]!.text, aux.text)) {
        mainLines[bestIdx]![field] = aux.text;
      }
      usedMain[bestIdx] = 1;
      usedAux[j] = 1;
    }
  }
}
