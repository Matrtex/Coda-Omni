// 多格式歌词解析与逐字同步引擎（LRC / YRC / AMLL TTML / 翻译与罗马音对齐）

import type { LyricsPayload } from '../models/music.js';

export interface LyricWord {
  text: string;
  startMs: number;
  endMs: number;
}

export interface LyricLine {
  id: string;
  startMs: number;
  endMs: number;
  text: string;
  words?: LyricWord[];
  translation?: string;
  romanization?: string;
  /** 对唱声部：'primary' 左对齐，'secondary' 右对齐 */
  agent?: 'primary' | 'secondary';
  isBackground?: boolean;
}

export interface ParsedLyrics {
  instrumental: boolean;
  isWordTimed: boolean;
  lines: LyricLine[];
  provider?: string;
}

export interface LyricCursor {
  lineIndex: number;
  /** 当前激活逐字索引（非逐字模式为 -1） */
  wordIndex: number;
  /** 当前字高亮进度 0..1 */
  wordProgress: number;
  /** 当前整行高亮进度 0..1 */
  lineProgress: number;
}

/** 识别非正文制作人员/版权声明行的正则 */
const METADATA_LINE_PATTERNS: RegExp[] = [
  /^\s*(作词|作曲|编曲|词|曲|制作人|混音|母带|录音|吉他|贝斯|鼓|弦乐|和声|监制|出品|发行|统筹|企划|文案|封面|版权|鸣谢|OP|SP)\s*[:：]/i,
  /^\s*(Lyrics|Composed|Arranged|Produced|Mixed|Mastered|Vocal|Guitar|Bass|Drums)\s*(by)?\s*[:：]/i,
  /^\s*未经(著作权人|授权).*(翻唱|使用|许可)/,
  /^\s*此歌曲为没有填词的纯音乐/,
];

export function isMetadataCreditLine(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed) return true;
  return METADATA_LINE_PATTERNS.some((re) => re.test(trimmed));
}

/** 解析时间字符串为毫秒，支持 01:23.45 / 00:01:23.456 / 12.34s */
export function parseTimestampToMs(raw: string): number {
  const s = raw.trim();
  if (!s) return 0;
  if (s.endsWith('ms')) {
    return Math.round(parseFloat(s.slice(0, -2)) || 0);
  }
  if (s.endsWith('s')) {
    return Math.round((parseFloat(s.slice(0, -1)) || 0) * 1000);
  }
  const parts = s.split(':');
  if (parts.length === 3) {
    const h = parseFloat(parts[0]!) || 0;
    const m = parseFloat(parts[1]!) || 0;
    const sec = parseFloat(parts[2]!) || 0;
    return Math.round((h * 3600 + m * 60 + sec) * 1000);
  }
  if (parts.length === 2) {
    const m = parseFloat(parts[0]!) || 0;
    const sec = parseFloat(parts[1]!) || 0;
    return Math.round((m * 60 + sec) * 1000);
  }
  return Math.round((parseFloat(s) || 0) * 1000);
}

/** 解析标准 LRC 文本 */
export function parseLrc(lrcText: string): LyricLine[] {
  const rawLines = lrcText.split(/\r?\n/);
  const result: LyricLine[] = [];
  const timeTagRe = /\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]/g;

  for (const raw of rawLines) {
    const timestamps: number[] = [];
    let match: RegExpExecArray | null;
    timeTagRe.lastIndex = 0;
    while ((match = timeTagRe.exec(raw)) !== null) {
      const min = parseInt(match[1]!, 10);
      const sec = parseInt(match[2]!, 10);
      const fracRaw = match[3] ?? '0';
      const fracMs =
        fracRaw.length === 1
          ? parseInt(fracRaw, 10) * 100
          : fracRaw.length === 2
            ? parseInt(fracRaw, 10) * 10
            : parseInt(fracRaw.slice(0, 3), 10);
      timestamps.push(min * 60_000 + sec * 1000 + fracMs);
    }
    if (timestamps.length === 0) continue;
    const text = raw.replace(timeTagRe, '').trim();
    if (!text) continue;
    for (const startMs of timestamps) {
      result.push({
        id: `lrc-${startMs}-${result.length}`,
        startMs,
        endMs: startMs + 4000,
        text,
      });
    }
  }

  result.sort((a, b) => a.startMs - b.startMs);
  fillLineEndTimes(result);
  return result;
}

/** 解析 YRC 逐字歌词：[startMs,durationMs](wordStart,wordDur,0)字 */
export function parseYrc(yrcText: string): LyricLine[] {
  const rawLines = yrcText.split(/\r?\n/);
  const lines: LyricLine[] = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const wordRe = /\((\d+),(\d+),\d+\)([^(]*)/g;

  for (const raw of rawLines) {
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith('{')) continue;
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;

    const startMs = parseInt(lm[1]!, 10);
    const durationMs = parseInt(lm[2]!, 10);
    const body = lm[3] ?? '';
    const words: LyricWord[] = [];
    let wm: RegExpExecArray | null;
    wordRe.lastIndex = 0;

    while ((wm = wordRe.exec(body)) !== null) {
      const wStart = parseInt(wm[1]!, 10);
      const wDur = parseInt(wm[2]!, 10);
      const wText = wm[3] ?? '';
      if (!wText) continue;
      words.push({
        text: wText,
        startMs: wStart,
        endMs: wStart + Math.max(wDur, 1),
      });
    }

    const fullText = words.map((w) => w.text).join('').trim();
    if (!fullText) continue;

    lines.push({
      id: `yrc-${startMs}-${lines.length}`,
      startMs,
      endMs: startMs + Math.max(durationMs, 1),
      text: fullText,
      words: words.length > 0 ? words : undefined,
    });
  }

  lines.sort((a, b) => a.startMs - b.startMs);
  return lines;
}

/** 解析 KRC 逐字歌词：[lineStart,lineDur]<wordOffset,wordDur,0>字（兼容酷狗开源逐字格式） */
export function parseKrc(krcText: string): LyricLine[] {
  const rawLines = krcText.split(/\r?\n/);
  const lines: LyricLine[] = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const wordRe = /<(\d+),(\d+),\d+>([^<]*)/g;

  for (const raw of rawLines) {
    const trimmed = raw.trim();
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;
    const startMs = parseInt(lm[1]!, 10);
    const durationMs = parseInt(lm[2]!, 10);
    const body = lm[3] ?? '';
    const words: LyricWord[] = [];
    let wm: RegExpExecArray | null;
    wordRe.lastIndex = 0;
    while ((wm = wordRe.exec(body)) !== null) {
      const offset = parseInt(wm[1]!, 10);
      const dur = parseInt(wm[2]!, 10);
      const wText = wm[3] ?? '';
      if (!wText) continue;
      words.push({
        text: wText,
        startMs: startMs + offset,
        endMs: startMs + offset + Math.max(dur, 1),
      });
    }
    const fullText = words.map((w) => w.text).join('').trim();
    if (!fullText) continue;
    lines.push({
      id: `krc-${startMs}-${lines.length}`,
      startMs,
      endMs: startMs + Math.max(durationMs, 1),
      text: fullText,
      words: words.length > 0 ? words : undefined,
    });
  }
  lines.sort((a, b) => a.startMs - b.startMs);
  return lines;
}

/** 解析 LRCX 逐字歌词：[mm:ss.xx]字<offsetMs,durMs>（兼容开源 LRCX 逐字格式） */
export function parseLrcx(lrcxText: string): LyricLine[] {
  const rawLines = lrcxText.split(/\r?\n/);
  const lines: LyricLine[] = [];
  const lineRe = /^\[(\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?)\](.*)$/;
  const wordRe = /([^<]+)<(\d+),(\d+)>/g;

  for (const raw of rawLines) {
    const lm = lineRe.exec(raw.trim());
    if (!lm) continue;
    const startMs = parseTimestampToMs(lm[1]!);
    const body = lm[2] ?? '';
    const words: LyricWord[] = [];
    let wm: RegExpExecArray | null;
    wordRe.lastIndex = 0;
    while ((wm = wordRe.exec(body)) !== null) {
      const wText = wm[1] ?? '';
      const off = parseInt(wm[2]!, 10);
      const dur = parseInt(wm[3]!, 10);
      if (!wText) continue;
      words.push({ text: wText, startMs: startMs + off, endMs: startMs + off + Math.max(dur, 1) });
    }
    if (words.length === 0) continue;
    const fullText = words.map((w) => w.text).join('').trim();
    if (!fullText) continue;
    lines.push({
      id: `lrcx-${startMs}-${lines.length}`,
      startMs,
      endMs: words[words.length - 1]!.endMs,
      text: fullText,
      words,
    });
  }
  lines.sort((a, b) => a.startMs - b.startMs);
  fillLineEndTimes(lines);
  return lines;
}

/** 解码基础 XML 实体 */
function decodeXmlEntities(text: string): string {
  return text
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'");
}

/** 提取标签属性 */
function getAttr(attrs: string, name: string): string | undefined {
  const re = new RegExp(`(?:^|\\s)${name}\\s*=\\s*"([^"]*)"`, 'i');
  const m = re.exec(attrs);
  return m ? decodeXmlEntities(m[1]!) : undefined;
}

/** 解析 AMLL TTML 逐字歌词 */
export function parseTtml(xmlText: string): LyricLine[] {
  const lines: LyricLine[] = [];
  const pRe = /<p\b([^>]*)>([\s\S]*?)<\/p>/gi;
  const spanRe = /<span\b([^>]*)>([\s\S]*?)<\/span>/gi;

  let pm: RegExpExecArray | null;
  while ((pm = pRe.exec(xmlText)) !== null) {
    const pAttrs = pm[1] ?? '';
    const pInner = pm[2] ?? '';
    const beginRaw = getAttr(pAttrs, 'begin');
    const endRaw = getAttr(pAttrs, 'end');
    if (!beginRaw) continue;

    const startMs = parseTimestampToMs(beginRaw);
    const endMs = endRaw ? parseTimestampToMs(endRaw) : startMs + 4000;
    const agentAttr = getAttr(pAttrs, 'ttm:agent') ?? '';
    const agent: 'primary' | 'secondary' = agentAttr.includes('v2') ? 'secondary' : 'primary';

    const words: LyricWord[] = [];
    let translation: string | undefined;
    let romanization: string | undefined;

    spanRe.lastIndex = 0;
    let sm: RegExpExecArray | null;
    while ((sm = spanRe.exec(pInner)) !== null) {
      const sAttrs = sm[1] ?? '';
      const rawContent = decodeXmlEntities((sm[2] ?? '').replace(/<[^>]+>/g, ''));
      const role = getAttr(sAttrs, 'ttm:role');

      if (role === 'x-translation') {
        translation = (translation ? `${translation} ` : '') + rawContent.trim();
        continue;
      }
      if (role === 'x-roman') {
        romanization = (romanization ? `${romanization} ` : '') + rawContent.trim();
        continue;
      }
      if (role === 'x-bg') {
        continue;
      }

      const wBegin = getAttr(sAttrs, 'begin');
      const wEnd = getAttr(sAttrs, 'end');
      if (wBegin && rawContent) {
        const ws = parseTimestampToMs(wBegin);
        const we = wEnd ? parseTimestampToMs(wEnd) : ws + 200;
        words.push({ text: rawContent, startMs: ws, endMs: Math.max(we, ws + 1) });
      }
    }

    const plainText =
      words.length > 0
        ? words.map((w) => w.text).join('').trim()
        : decodeXmlEntities(pInner.replace(/<span[^>]*ttm:role="x-(?:translation|roman|bg)"[^>]*>[\s\S]*?<\/span>/gi, '').replace(/<[^>]+>/g, '')).trim();

    if (!plainText) continue;

    lines.push({
      id: `ttml-${startMs}-${lines.length}`,
      startMs,
      endMs: Math.max(endMs, startMs + 100),
      text: plainText,
      words: words.length > 0 ? words : undefined,
      translation,
      romanization,
      agent,
    });
  }

  lines.sort((a, b) => a.startMs - b.startMs);
  return lines;
}

/** 补全相邻行的结束时间 */
function fillLineEndTimes(lines: LyricLine[]): void {
  for (let i = 0; i < lines.length; i++) {
    const cur = lines[i]!;
    const next = lines[i + 1];
    if (next) {
      cur.endMs = Math.max(cur.startMs + 200, next.startMs);
    } else {
      cur.endMs = cur.startMs + 5000;
    }
  }
}

/** 按时间容差将辅助歌词（翻译或罗马音）合并进主歌词行 */
function mergeAuxLines(
  mainLines: LyricLine[],
  auxLines: LyricLine[],
  field: 'translation' | 'romanization',
  toleranceMs = 350
): void {
  if (auxLines.length === 0 || mainLines.length === 0) return;

  for (const line of mainLines) {
    if (line[field]) continue;
    let best: LyricLine | undefined;
    let bestDiff = toleranceMs + 1;
    for (const aux of auxLines) {
      const diff = Math.abs(aux.startMs - line.startMs);
      if (diff < bestDiff) {
        bestDiff = diff;
        best = aux;
      }
    }
    if (best && best.text && best.text !== '//') {
      line[field] = best.text;
    }
  }
}

/** 统一解析入口：自动优选逐字格式并合并翻译与罗马音 */
export function parseLyricsPayload(
  payload: LyricsPayload | null | undefined,
  options?: { filterMetadata?: boolean }
): ParsedLyrics {
  if (!payload) {
    return { instrumental: false, isWordTimed: false, lines: [] };
  }
  if (payload.instrumental) {
    return { instrumental: true, isWordTimed: false, lines: [], provider: payload.provider };
  }

  let lines: LyricLine[] = [];
  let isWordTimed = false;

  if (payload.main?.text) {
    if (payload.main.format === 'ttml' || payload.main.text.includes('<tt')) {
      lines = parseTtml(payload.main.text);
      isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));
    } else if (payload.main.format === 'yrc') {
      lines = parseYrc(payload.main.text);
      isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));
    } else if (payload.main.text.includes('<') && /\[\d+,\d+\]<\d+,\d+,\d+>/.test(payload.main.text)) {
      lines = parseKrc(payload.main.text);
      isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));
    } else if (/\[\d{1,3}:\d{1,2}[^\]]*\][^<]+<\d+,\d+>/.test(payload.main.text)) {
      lines = parseLrcx(payload.main.text);
      isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));
    }
  }

  if (lines.length === 0 && payload.lrc) {
    if (payload.lrc.includes('<tt') && payload.lrc.includes('<p')) {
      lines = parseTtml(payload.lrc);
      isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));
    } else if (/\[\d+,\d+\]<\d+,\d+,\d+>/.test(payload.lrc)) {
      lines = parseKrc(payload.lrc);
      isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));
    } else if (/\[\d{1,3}:\d{1,2}[^\]]*\][^<]+<\d+,\d+>/.test(payload.lrc)) {
      lines = parseLrcx(payload.lrc);
      isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));
    } else {
      lines = parseLrc(payload.lrc);
    }
  }

  if (payload.translation) {
    mergeAuxLines(lines, parseLrc(payload.translation), 'translation');
  }
  if (payload.romanization) {
    mergeAuxLines(lines, parseLrc(payload.romanization), 'romanization');
  }

  if (options?.filterMetadata && lines.length > 3) {
    // 仅清理片头与片尾的制作人员信息，保留歌词正文
    let startIdx = 0;
    while (startIdx < Math.min(lines.length - 1, 8) && isMetadataCreditLine(lines[startIdx]!.text)) {
      startIdx++;
    }
    let endIdx = lines.length;
    while (endIdx > startIdx + 1 && isMetadataCreditLine(lines[endIdx - 1]!.text)) {
      endIdx--;
    }
    lines = lines.slice(startIdx, endIdx);
  }

  return {
    instrumental: false,
    isWordTimed,
    lines,
    provider: payload.provider,
  };
}

/** 根据播放毫秒与用户偏移量计算当前激活行与逐字进度 */
export function findLyricCursor(
  lines: LyricLine[],
  positionMs: number,
  offsetMs = 0
): LyricCursor {
  if (lines.length === 0) {
    return { lineIndex: -1, wordIndex: -1, wordProgress: 0, lineProgress: 0 };
  }

  const t = positionMs + offsetMs;
  if (t < lines[0]!.startMs) {
    return { lineIndex: -1, wordIndex: -1, wordProgress: 0, lineProgress: 0 };
  }

  // 二分查找最后一个 startMs <= t 的行
  let lo = 0;
  let hi = lines.length - 1;
  let lineIndex = 0;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (lines[mid]!.startMs <= t) {
      lineIndex = mid;
      lo = mid + 1;
    } else {
      hi = mid - 1;
    }
  }

  const line = lines[lineIndex]!;
  const lineDur = Math.max(1, line.endMs - line.startMs);
  const lineProgress = Math.max(0, Math.min(1, (t - line.startMs) / lineDur));

  if (!line.words || line.words.length === 0) {
    return { lineIndex, wordIndex: -1, wordProgress: lineProgress, lineProgress };
  }

  let wordIndex = -1;
  let wordProgress = 0;
  for (let i = 0; i < line.words.length; i++) {
    const w = line.words[i]!;
    if (t >= w.startMs) {
      wordIndex = i;
      const wDur = Math.max(1, w.endMs - w.startMs);
      wordProgress = Math.max(0, Math.min(1, (t - w.startMs) / wDur));
    } else {
      break;
    }
  }

  return { lineIndex, wordIndex, wordProgress, lineProgress };
}
