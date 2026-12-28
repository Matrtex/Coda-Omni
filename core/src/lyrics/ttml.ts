// 栈式安全解析 AMLL / Apple Music TTML 逐字歌词，支持 dur、省略段首时间、和声子树隔离与空白保留。

import type { LyricLine, LyricWord } from './parser.js';
import {
  decodeHtmlEntities,
  isRedundantTranslation,
  normalizeTrimmedWords,
  normalizeWordTimeline,
} from './align.js';

type TimestampParser = (raw: string) => number | null;

type SpanRole = 'plain' | 'word' | 'translation' | 'roman' | 'bg';

const MAX_TTML_LINES = 8192;
const MAX_TTML_DEPTH = 64;

/** 提取标签属性（兼容单引号与双引号，按本地属性名匹配） */
function getTagAttr(attrs: string, localName: string): string | undefined {
  const re = new RegExp(`(?:^|\\s)(?:[a-zA-Z0-9_-]+:)?${localName}\\s*=\\s*(?:"([^"]*)"|'([^']*)')`, 'i');
  const m = re.exec(attrs);
  if (!m) return undefined;
  return decodeHtmlEntities(m[1] ?? m[2] ?? '');
}

/** 栈式扫描 TTML：拦截 DTD/ENTITY，隔离整棵 x-bg 子树，保留 span 间词空格，支持 dur 与缺省 p@begin 回退 */
export function parseTtmlDocument(xmlText: string, parseTime: TimestampParser): LyricLine[] {
  if (!xmlText || /<!(?:DOCTYPE|ENTITY)\b/i.test(xmlText)) return [];

  const tokenRe = /<!--[\s\S]*?-->|<!\[CDATA\[([\s\S]*?)\]\]>|<\?[\s\S]*?\?>|<(\/?)([a-zA-Z0-9_:-]+)([^>]*?)(\/?)>|([^<]+)/g;
  const lines: LyricLine[] = [];

  let inP = false;
  let pStartMs: number | null = null;
  let pEndMs: number | null = null;
  let pDurMs: number | null = null;
  let pAgent: 'primary' | 'secondary' = 'primary';
  let words: LyricWord[] = [];
  let plainParts: string[] = [];
  let translationParts: string[] = [];
  let romanParts: string[] = [];

  const roleStack: SpanRole[] = [];
  let activeWordIdx = -1;

  const currentRole = (): SpanRole => roleStack[roleStack.length - 1] ?? 'plain';

  const appendText = (rawText: string) => {
    if (!inP || !rawText) return;
    const role = currentRole();
    if (role === 'bg') return;

    const decoded = decodeHtmlEntities(rawText);
    if (role === 'translation') {
      translationParts.push(decoded);
      return;
    }
    if (role === 'roman') {
      romanParts.push(decoded);
      return;
    }
    if (role === 'word' && activeWordIdx >= 0 && activeWordIdx < words.length) {
      words[activeWordIdx]!.text += decoded;
      return;
    }

    // 主行容器文本：保留相邻 span 之间的单空格，同时过滤格式化换行缩进
    if (!decoded.trim()) {
      if (!decoded.includes('\n') && !decoded.includes('\r')) {
        if (words.length > 0 && !words[words.length - 1]!.text.endsWith(' ')) {
          words[words.length - 1]!.text += ' ';
        }
        if (plainParts.length > 0 && !plainParts[plainParts.length - 1]!.endsWith(' ')) {
          plainParts.push(' ');
        }
      }
      return;
    }
    plainParts.push(decoded.replace(/[\r\n\t]+/g, ' '));
  };

  const finishParagraph = () => {
    if (!inP) return;
    inP = false;
    activeWordIdx = -1;

    const effectiveStart = pStartMs ?? (words.length > 0 ? words[0]!.startMs : null);
    if (effectiveStart === null) return;

    const plainText =
      words.length > 0
        ? normalizeTrimmedWords(words)
        : plainParts.join('').replace(/\s+/g, ' ').trim();
    if (!plainText) return;

    normalizeWordTimeline(words);

    const lastWordEnd = words.length > 0 ? words[words.length - 1]!.endMs : 0;
    const explicitEnd = pEndMs ?? (pDurMs !== null ? effectiveStart + pDurMs : null);
    const endMs = Math.max(explicitEnd ?? effectiveStart + 4000, lastWordEnd, effectiveStart + 100);

    const rawTrans = translationParts.join('').replace(/\s+/g, ' ').trim();
    const translation =
      rawTrans && rawTrans !== '//' && !isRedundantTranslation(plainText, rawTrans) ? rawTrans : undefined;
    const rawRoman = romanParts.join('').replace(/\s+/g, ' ').trim();
    const romanization = rawRoman && rawRoman !== '//' ? rawRoman : undefined;

    if (lines.length < MAX_TTML_LINES) {
      lines.push({
        id: `ttml-${effectiveStart}-${lines.length}`,
        startMs: effectiveStart,
        endMs,
        text: plainText,
        words: words.length > 0 ? words : undefined,
        translation,
        romanization,
        agent: pAgent,
      });
    }
  };

  let m: RegExpExecArray | null;
  while ((m = tokenRe.exec(xmlText)) !== null) {
    if (m[1] !== undefined) {
      appendText(m[1]);
      continue;
    }
    if (m[6] !== undefined) {
      appendText(m[6]);
      continue;
    }
    const isClose = m[2] === '/';
    const rawName = m[3];
    if (!rawName) continue;
    const localName = rawName.includes(':') ? rawName.slice(rawName.indexOf(':') + 1).toLowerCase() : rawName.toLowerCase();
    const attrs = m[4] ?? '';
    const isSelfClosing = m[5] === '/';

    if (isClose) {
      if (roleStack.length > 0) {
        const popped = roleStack.pop();
        if (popped === 'word') activeWordIdx = -1;
      }
      if (localName === 'p') {
        finishParagraph();
      }
      continue;
    }

    if (roleStack.length >= MAX_TTML_DEPTH) return [];

    const parentRole = currentRole();
    let nextRole: SpanRole = parentRole;

    if (localName === 'p') {
      if (inP) finishParagraph();
      inP = true;
      const beginRaw = getTagAttr(attrs, 'begin');
      const endRaw = getTagAttr(attrs, 'end');
      const durRaw = getTagAttr(attrs, 'dur');
      pStartMs = beginRaw ? parseTime(beginRaw) : null;
      pEndMs = endRaw ? parseTime(endRaw) : null;
      pDurMs = durRaw ? parseTime(durRaw) : null;
      const agentRaw = (getTagAttr(attrs, 'agent') ?? '').trim().toLowerCase();
      pAgent = agentRaw === 'v2' ? 'secondary' : 'primary';
      const pRole = (getTagAttr(attrs, 'role') ?? '').trim().toLowerCase();
      nextRole = pRole === 'x-bg' ? 'bg' : 'plain';
      words = [];
      plainParts = [];
      translationParts = [];
      romanParts = [];
      activeWordIdx = -1;
    } else if (inP && localName === 'span') {
      if (parentRole !== 'plain') {
        nextRole = parentRole;
      } else {
        const roleAttr = (getTagAttr(attrs, 'role') ?? '').trim().toLowerCase();
        if (roleAttr === 'x-bg') {
          nextRole = 'bg';
        } else if (roleAttr === 'x-translation') {
          nextRole = 'translation';
        } else if (roleAttr === 'x-roman' || roleAttr === 'x-romanization') {
          nextRole = 'roman';
        } else {
          const wBeginRaw = getTagAttr(attrs, 'begin');
          const ws = wBeginRaw ? parseTime(wBeginRaw) : null;
          if (ws !== null) {
            const wEndRaw = getTagAttr(attrs, 'end');
            const wDurRaw = getTagAttr(attrs, 'dur');
            const wEnd = wEndRaw ? parseTime(wEndRaw) : null;
            const wDur = wDurRaw ? parseTime(wDurRaw) : null;
            const we = wEnd ?? (wDur !== null ? ws + wDur : ws + 200);
            activeWordIdx = words.length;
            words.push({ text: '', startMs: ws, endMs: Math.max(we, ws + 1) });
            nextRole = 'word';
          }
        }
      }
    }

    if (!isSelfClosing) {
      roleStack.push(nextRole);
    } else if (localName === 'p') {
      finishParagraph();
    }
  }

  lines.sort((a, b) => a.startMs - b.startMs);
  return lines;
}
