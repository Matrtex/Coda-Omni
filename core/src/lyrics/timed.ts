// 逐字格式解析器（YRC / QRC / KRC / LRCX）：支持偏移标签、负标志位、尾部标点、XML 解包与内嵌语言轨。

import type { LyricLine, LyricWord } from './parser.js';
import {
  applyOffsetMs,
  decodeHtmlEntities,
  extractKrcLanguageTracks,
  isRedundantTranslation,
  normalizeTrimmedWords,
  normalizeWordTimeline,
  parseOffsetTag,
  unwrapQrcXml,
} from './align.js';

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

/** 解析 YRC 逐字歌词：[startMs,durationMs](wordStart,wordDur,flag)字（兼容负标志位与行级回退） */
export function parseYrc(yrcText: string): LyricLine[] {
  const offsetMs = parseOffsetTag(yrcText);
  const rawLines = yrcText.split(/\r?\n/);
  const candidates: Array<{ startMs: number; durationMs: number; words: LyricWord[]; fallbackText: string }> = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const wordRe = /\((\d+),(\d+),-?\d+\)(.*?)(?=\(\d+,\d+,-?\d+\)|$)/g;
  let hasWordToken = false;

  for (const raw of rawLines) {
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith('{')) continue;
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;

    const startMs = applyOffsetMs(parseInt(lm[1]!, 10), offsetMs);
    const durationMs = parseInt(lm[2]!, 10);
    const body = lm[3] ?? '';
    const words: LyricWord[] = [];
    let wm: RegExpExecArray | null;
    wordRe.lastIndex = 0;

    while ((wm = wordRe.exec(body)) !== null) {
      hasWordToken = true;
      const wStart = applyOffsetMs(parseInt(wm[1]!, 10), offsetMs);
      const wDur = parseInt(wm[2]!, 10);
      const wText = decodeHtmlEntities(wm[3] ?? '');
      if (!wText) continue;
      words.push({
        text: wText,
        startMs: wStart,
        endMs: wStart + Math.max(wDur, 1),
      });
    }

    const fallbackText = words.length === 0 ? decodeHtmlEntities(body).trim() : '';
    candidates.push({ startMs, durationMs, words, fallbackText });
  }

  if (!hasWordToken) return [];

  const lines: LyricLine[] = [];
  for (const item of candidates) {
    if (item.words.length > 0) {
      const fullText = normalizeTrimmedWords(item.words);
      if (!fullText) continue;
      normalizeWordTimeline(item.words);
      const endMs = Math.max(
        item.startMs + Math.max(item.durationMs, 1),
        item.words[item.words.length - 1]!.endMs
      );
      lines.push({
        id: `yrc-${item.startMs}-${lines.length}`,
        startMs: item.startMs,
        endMs,
        text: fullText,
        words: item.words,
      });
    } else if (item.fallbackText) {
      lines.push({
        id: `yrc-${item.startMs}-${lines.length}`,
        startMs: item.startMs,
        endMs: item.startMs + Math.max(item.durationMs, 1),
        text: item.fallbackText,
      });
    }
  }

  lines.sort((a, b) => a.startMs - b.startMs);
  return lines;
}

/** 解析 QRC 逐字歌词：[startMs,durationMs]字(wordStartMs,wordDurMs)（兼容 XML 包装、偏移与尾部标点） */
export function parseQrc(qrcText: string): LyricLine[] {
  const source = unwrapQrcXml(qrcText);
  const offsetMs = parseOffsetTag(source);
  const rawLines = source.split(/\r?\n/);
  const candidates: Array<{ startMs: number; durationMs: number; words: LyricWord[]; fallbackText: string }> = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const wordRe = /([\s\S]*?)\((\d+),(\d+)\)/g;
  let hasQrcWordToken = false;

  for (const raw of rawLines) {
    const trimmed = raw.trim();
    if (!trimmed || trimmed.startsWith('{') || /^\[[a-z]+:/i.test(trimmed)) continue;
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;

    const startMs = applyOffsetMs(parseInt(lm[1]!, 10), offsetMs);
    const durationMs = parseInt(lm[2]!, 10);
    const body = lm[3] ?? '';
    const words: LyricWord[] = [];
    let wm: RegExpExecArray | null;
    let lastEnd = 0;
    wordRe.lastIndex = 0;

    while ((wm = wordRe.exec(body)) !== null) {
      hasQrcWordToken = true;
      lastEnd = wm.index + wm[0].length;
      const wText = decodeHtmlEntities(wm[1] ?? '');
      const wStart = applyOffsetMs(parseInt(wm[2]!, 10), offsetMs);
      const wDur = parseInt(wm[3]!, 10);
      if (!wText) continue;
      words.push({
        text: wText,
        startMs: wStart,
        endMs: wStart + Math.max(wDur, 1),
      });
    }

    if (lastEnd < body.length && words.length > 0) {
      const tail = decodeHtmlEntities(body.slice(lastEnd));
      if (tail) {
        words[words.length - 1] = {
          ...words[words.length - 1]!,
          text: words[words.length - 1]!.text + tail,
        };
      }
    }

    const fallbackText =
      words.length === 0 && !body.startsWith('(') && !body.startsWith('<')
        ? decodeHtmlEntities(body).trim()
        : '';
    candidates.push({ startMs, durationMs, words, fallbackText });
  }

  if (!hasQrcWordToken) return [];

  const lines: LyricLine[] = [];
  for (const item of candidates) {
    if (item.words.length > 0) {
      const fullText = normalizeTrimmedWords(item.words);
      if (!fullText) continue;
      normalizeWordTimeline(item.words);
      const endMs = Math.max(
        item.startMs + Math.max(item.durationMs, 1),
        item.words[item.words.length - 1]!.endMs
      );
      lines.push({
        id: `qrc-${item.startMs}-${lines.length}`,
        startMs: item.startMs,
        endMs,
        text: fullText,
        words: item.words,
      });
    } else if (item.fallbackText) {
      lines.push({
        id: `qrc-${item.startMs}-${lines.length}`,
        startMs: item.startMs,
        endMs: item.startMs + Math.max(item.durationMs, 1),
        text: item.fallbackText,
      });
    }
  }

  lines.sort((a, b) => a.startMs - b.startMs);
  return lines;
}

/** 解析 KRC 逐字歌词：[lineStart,lineDur]<wordOffset,wordDur,flag>字（兼容前导文本、偏移与 [language:] 内嵌双语） */
export function parseKrc(krcText: string): LyricLine[] {
  const offsetMs = parseOffsetTag(krcText);
  const embeddedLang = extractKrcLanguageTracks(krcText);
  const rawLines = krcText.split(/\r?\n/);
  const lines: LyricLine[] = [];
  const lineRe = /^\[(\d+),(\d+)\](.*)$/;
  const tagRe = /<(\d+),(\d+),-?\d+>/g;

  for (const raw of rawLines) {
    const trimmed = raw.trim();
    const lm = lineRe.exec(trimmed);
    if (!lm) continue;
    const rawLineStart = parseInt(lm[1]!, 10);
    const startMs = applyOffsetMs(rawLineStart, offsetMs);
    const durationMs = parseInt(lm[2]!, 10);
    const body = lm[3] ?? '';
    const words: LyricWord[] = [];

    const tags: Array<{ index: number; end: number; offset: number; dur: number }> = [];
    let tm: RegExpExecArray | null;
    tagRe.lastIndex = 0;
    while ((tm = tagRe.exec(body)) !== null) {
      tags.push({
        index: tm.index,
        end: tm.index + tm[0].length,
        offset: parseInt(tm[1]!, 10),
        dur: parseInt(tm[2]!, 10),
      });
    }
    if (tags.length === 0) continue;

    if (tags[0]!.index > 0) {
      const leadText = decodeHtmlEntities(body.slice(0, tags[0]!.index));
      if (leadText.trim()) {
        const firstWordStart = applyOffsetMs(rawLineStart + tags[0]!.offset, offsetMs);
        words.push({
          text: leadText,
          startMs,
          endMs: Math.max(startMs + 1, firstWordStart),
        });
      }
    }

    for (let i = 0; i < tags.length; i++) {
      const cur = tags[i]!;
      const nextIdx = i + 1 < tags.length ? tags[i + 1]!.index : body.length;
      const wText = decodeHtmlEntities(body.slice(cur.end, nextIdx));
      if (!wText) continue;
      const ws = applyOffsetMs(rawLineStart + cur.offset, offsetMs);
      words.push({
        text: wText,
        startMs: ws,
        endMs: ws + Math.max(cur.dur, 1),
      });
    }

    const fullText = normalizeTrimmedWords(words);
    if (!fullText) continue;
    normalizeWordTimeline(words);
    const endMs = Math.max(startMs + Math.max(durationMs, 1), words[words.length - 1]!.endMs);

    const lineIdx = lines.length;
    const rawTrans = embeddedLang?.translations[lineIdx]?.trim();
    const translation =
      rawTrans && !isRedundantTranslation(fullText, rawTrans) ? rawTrans : undefined;
    const rawRoman = embeddedLang?.romanizations[lineIdx]?.trim();
    const romanization = rawRoman || undefined;

    lines.push({
      id: `krc-${startMs}-${lineIdx}`,
      startMs,
      endMs,
      text: fullText,
      words,
      translation,
      romanization,
    });
  }
  lines.sort((a, b) => a.startMs - b.startMs);
  return lines;
}

/** 解析 LRCX 逐字歌词：[mm:ss.xx]字<offsetMs,durMs>（兼容偏移与尾部标点） */
export function parseLrcx(lrcxText: string, parseTime: (raw: string) => number): LyricLine[] {
  const offsetMs = parseOffsetTag(lrcxText);
  const rawLines = lrcxText.split(/\r?\n/);
  const lines: LyricLine[] = [];
  const lineRe = /^\[(\d{1,3}:\d{1,2}(?:[.:]\d{1,3})?)\](.*)$/;
  const wordRe = /([^<]+)<(\d+),(\d+)>/g;

  for (const raw of rawLines) {
    const lm = lineRe.exec(raw.trim());
    if (!lm) continue;
    const startMs = applyOffsetMs(parseTime(lm[1]!), offsetMs);
    const body = lm[2] ?? '';
    const words: LyricWord[] = [];
    let wm: RegExpExecArray | null;
    let lastEnd = 0;
    wordRe.lastIndex = 0;
    while ((wm = wordRe.exec(body)) !== null) {
      lastEnd = wm.index + wm[0].length;
      const wText = decodeHtmlEntities(wm[1] ?? '');
      const off = parseInt(wm[2]!, 10);
      const dur = parseInt(wm[3]!, 10);
      if (!wText) continue;
      words.push({ text: wText, startMs: startMs + off, endMs: startMs + off + Math.max(dur, 1) });
    }
    if (lastEnd < body.length && words.length > 0) {
      const tail = decodeHtmlEntities(body.slice(lastEnd));
      if (tail) {
        words[words.length - 1] = {
          ...words[words.length - 1]!,
          text: words[words.length - 1]!.text + tail,
        };
      }
    }
    const fullText = normalizeTrimmedWords(words);
    if (!fullText) continue;
    normalizeWordTimeline(words);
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
