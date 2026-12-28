// 多格式歌词解析与逐字同步引擎（LRC / YRC / QRC / KRC / LRCX / AMLL TTML / 双轨对齐）

import type { LyricsPayload } from '../models/music.js';
import {
  applyOffsetMs,
  decodeHtmlEntities,
  isPureMusicNotice,
  mergeAuxLines,
  normalizeTrimmedWords,
  normalizeWordTimeline,
  parseOffsetTag,
  unwrapQrcXml,
} from './align.js';
import { parseKrc, parseLrcx as parseLrcxWithClock, parseQrc, parseYrc } from './timed.js';
import { parseTtmlDocument } from './ttml.js';

export {
  decodeHtmlEntities,
  isPureMusicNotice,
  mergeAuxLines,
  normalizeTrimmedWords,
  normalizeWordTimeline,
  parseOffsetTag,
} from './align.js';
export { parseKrc, parseQrc, parseYrc } from './timed.js';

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

/** 解析时间字符串为毫秒（无效输入返回 null），支持 01:23.45 / 00:01:23.456 / 12.34s / 6000ms */
function parseTimestampToMsOrNull(raw: string): number | null {
  const s = raw.trim();
  if (!s || s.length > 32) return null;
  let ms: number;
  if (s.toLowerCase().endsWith('ms')) {
    ms = Number(s.slice(0, -2));
  } else if (s.toLowerCase().endsWith('s')) {
    ms = Number(s.slice(0, -1)) * 1000;
  } else {
    const parts = s.split(':');
    if (parts.length < 1 || parts.length > 3) return null;
    let totalSec = 0;
    for (const part of parts) {
      if (!part.trim()) return null;
      const val = Number(part);
      if (!Number.isFinite(val) || val < 0) return null;
      totalSec = totalSec * 60 + val;
    }
    ms = totalSec * 1000;
  }
  if (!Number.isFinite(ms) || ms < 0 || ms > 604_800_000) return null;
  return Math.round(ms);
}

/** 解析时间字符串为毫秒，支持 01:23.45 / 00:01:23.456 / 12.34s */
export function parseTimestampToMs(raw: string): number {
  return parseTimestampToMsOrNull(raw) ?? 0;
}

/** 解析单行 Enhanced LRC 行内绝对时间标签 <mm:ss.xx> */
function parseEnhancedLrcLine(
  startMs: number,
  endMs: number,
  text: string,
  offsetMs: number
): { text: string; endMs: number; words?: LyricWord[] } {
  if (!text.includes('<')) return { text, endMs };
  const tagRe = /<(\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?)>/g;
  const words: LyricWord[] = [];
  let previous = 0;
  let curStart = startMs;
  let matched = false;
  let m: RegExpExecArray | null;

  while ((m = tagRe.exec(text)) !== null) {
    const parsed = parseTimestampToMsOrNull(m[1]!);
    if (parsed === null) continue;
    const nextMs = applyOffsetMs(parsed, offsetMs);
    if (nextMs < curStart) continue;
    matched = true;
    if (m.index > previous) {
      words.push({
        text: text.slice(previous, m.index),
        startMs: curStart,
        endMs: Math.max(curStart + 1, nextMs),
      });
    }
    previous = m.index + m[0].length;
    curStart = nextMs;
  }

  if (!matched) return { text, endMs };
  if (previous < text.length) {
    words.push({
      text: text.slice(previous),
      startMs: curStart,
      endMs: Math.max(curStart + 200, endMs),
    });
  }
  const plain = normalizeTrimmedWords(words);
  if (!plain) return { text: '', endMs };
  normalizeWordTimeline(words);
  return {
    text: plain,
    endMs: Math.max(endMs, words[words.length - 1]!.endMs),
    words,
  };
}

/** 解析标准 LRC 与 Enhanced LRC 文本（支持 [offset:±ms] 与空时间戳截断屏障） */
export function parseLrc(lrcText: string): LyricLine[] {
  const offsetMs = parseOffsetTag(lrcText);
  const rawLines = lrcText.split(/\r?\n/);
  const timeline: Array<{ startMs: number; text: string }> = [];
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
      timestamps.push(applyOffsetMs(min * 60_000 + sec * 1000 + fracMs, offsetMs));
    }
    if (timestamps.length === 0) continue;
    const text = decodeHtmlEntities(raw.replace(timeTagRe, '')).trim();
    for (const startMs of timestamps) {
      timeline.push({ startMs, text });
    }
  }

  timeline.sort((a, b) => a.startMs - b.startMs);
  const result: LyricLine[] = [];
  for (let i = 0; i < timeline.length; i++) {
    const cur = timeline[i]!;
    if (!cur.text) continue;
    let endMs = cur.startMs + 5000;
    for (let j = i + 1; j < timeline.length; j++) {
      if (timeline[j]!.startMs > cur.startMs) {
        endMs = Math.max(cur.startMs + 200, timeline[j]!.startMs);
        break;
      }
    }
    const enhanced = parseEnhancedLrcLine(cur.startMs, endMs, cur.text, offsetMs);
    if (!enhanced.text) continue;
    result.push({
      id: `lrc-${cur.startMs}-${result.length}`,
      startMs: cur.startMs,
      endMs: enhanced.endMs,
      text: enhanced.text,
      words: enhanced.words,
    });
  }
  return result;
}

/** 解析 LRCX 逐字歌词：[mm:ss.xx]字<offsetMs,durMs>（兼容偏移与尾部标点） */
export function parseLrcx(lrcxText: string): LyricLine[] {
  return parseLrcxWithClock(lrcxText, parseTimestampToMs);
}

/** 解析 AMLL / Apple Music TTML 逐字歌词 */
export function parseTtml(xmlText: string): LyricLine[] {
  return parseTtmlDocument(xmlText, parseTimestampToMsOrNull);
}

/** 自动识别并解析单个歌词文本块（支持 QRC XML / TTML / KRC / YRC / QRC / LRCX / LRC） */
function parseAutoDetectedText(raw: string, formatHint?: string): LyricLine[] {
  if (!raw || !raw.trim()) return [];
  const source = raw.includes('LyricContent=') ? unwrapQrcXml(raw) : raw;
  if (formatHint === 'ttml' || (source.includes('<tt') && source.includes('<p'))) {
    const ttml = parseTtml(source);
    if (ttml.length > 0) return ttml;
  }
  if (formatHint === 'yrc') {
    const yrc = parseYrc(source);
    if (yrc.length > 0) return yrc;
  }
  if (formatHint === 'qrc') {
    const qrc = parseQrc(source);
    if (qrc.length > 0) return qrc;
  }
  if (formatHint === 'krc' || /\[\d+,\d+\][^[\r\n]*<\d+,\d+,-?\d+>/.test(source)) {
    const krc = parseKrc(source);
    if (krc.length > 0) return krc;
  }
  if (/\[\d+,\d+\]\(\d+,\d+,-?\d+\)/.test(source)) {
    const yrc = parseYrc(source);
    if (yrc.length > 0) return yrc;
  }
  if (/\[\d+,\d+\][^\r\n]+\(\d+,\d+\)/.test(source)) {
    const qrc = parseQrc(source);
    if (qrc.length > 0) return qrc;
  }
  if (formatHint === 'lrcx' || /\[\d{1,3}:\d{1,2}[^\]]*\][^<]+<\d+,\d+>/.test(source)) {
    const lrcx = parseLrcx(source);
    if (lrcx.length > 0) return lrcx;
  }
  return parseLrc(source);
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
  if (payload.main?.text) {
    lines = parseAutoDetectedText(payload.main.text, payload.main.format);
  }
  if (lines.length === 0 && payload.lrc) {
    lines = parseAutoDetectedText(payload.lrc);
  }

  const isWordTimed = lines.some((l) => Boolean(l.words && l.words.length > 0));

  if (payload.translation) {
    mergeAuxLines(lines, parseAutoDetectedText(payload.translation), 'translation');
  }
  if (payload.romanization) {
    mergeAuxLines(lines, parseAutoDetectedText(payload.romanization), 'romanization');
  }

  if (
    !payload.translation &&
    lines.length > 0 &&
    lines.some((l) => isPureMusicNotice(l.text)) &&
    lines.every((l) => isPureMusicNotice(l.text) || isMetadataCreditLine(l.text))
  ) {
    return { instrumental: true, isWordTimed: false, lines: [], provider: payload.provider };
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
export function findLyricCursor(lines: LyricLine[], positionMs: number, offsetMs = 0): LyricCursor {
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
