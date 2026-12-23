// 歌词辅助工具：HTML 实体解码、纯音乐判定、逐字首尾空白规整与两阶段邻域双轨对齐。

import type { LyricLine, LyricWord } from './parser.js';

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
        mainLines[i]![field] = aux.text;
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
      mainLines[bestIdx]![field] = aux.text;
      usedMain[bestIdx] = 1;
      usedAux[j] = 1;
    }
  }
}
