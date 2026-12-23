// 原生 LRC / YRC / QRC / KRC / TTML 歌词解析器、片头过滤、两阶段双语对齐与二分游标定位工具。

const LINE_TIME_RE = /\[(\d{1,3}):(\d{2})(?:[.:](\d{1,3}))?\]/g;
const YRC_LINE_RE = /^\[(\d+),(\d+)\](.*)$/;
const HEADER_TAG_RE = /^\[[a-zA-Z]+:/;
const YRC_WORD_RE = /\((\d+),(\d+),\d+\)(.*?)(?=\(\d+,\d+,\d+\)|$)/g;
const QRC_WORD_RE = /([\s\S]*?)\((\d+),(\d+)\)/g;
const KRC_WORD_RE = /<(\d+),(\d+),\d+>([^<]*)/g;
const TTML_P_RE = /<p\b([^>]*)>([\s\S]*?)<\/p>/gi;
const TTML_SPAN_RE = /<span\b([^>]*)>([\s\S]*?)<\/span>/gi;
const META_RE = /^\s*(作词|作曲|编曲|词|曲|制作人|混音|母带|出品|版权|Lyrics|Composed|Arranged)\s*[:：]/i;

function decodeHtmlEntities(raw) {
  const s = String(raw || '');
  if (s.indexOf('&') < 0) return s;
  return s
    .replace(/&nbsp;/gi, ' ')
    .replace(/&apos;/gi, "'")
    .replace(/&#39;/g, "'")
    .replace(/&quot;/gi, '"')
    .replace(/&lt;/gi, '<')
    .replace(/&gt;/gi, '>')
    .replace(/&amp;/gi, '&');
}

function parseTimestampMs(raw) {
  const s = String(raw || '').trim();
  if (!s) return 0;
  if (s.endsWith('ms')) return Math.round(parseFloat(s.slice(0, -2)) || 0);
  if (s.endsWith('s')) return Math.round((parseFloat(s.slice(0, -1)) || 0) * 1000);
  const parts = s.split(':');
  if (parts.length === 3) {
    return Math.round(((parseFloat(parts[0]) || 0) * 3600 + (parseFloat(parts[1]) || 0) * 60 + (parseFloat(parts[2]) || 0)) * 1000);
  }
  if (parts.length === 2) {
    return Math.round(((parseFloat(parts[0]) || 0) * 60 + (parseFloat(parts[1]) || 0)) * 1000);
  }
  return Math.round((parseFloat(s) || 0) * 1000);
}

function getXmlAttr(attrs, name) {
  const re = new RegExp('(?:^|\\s)' + name + '\\s*=\\s*"([^"]*)"', 'i');
  const m = re.exec(attrs);
  return m ? decodeHtmlEntities(m[1]) : null;
}

function parseYrc(rawText) {
  const rows = [];
  const lines = String(rawText || '').split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('{')) continue;
    const lm = YRC_LINE_RE.exec(trimmed);
    if (!lm) continue;
    const startSec = (parseInt(lm[1], 10) || 0) / 1000;
    const body = lm[3] || '';
    YRC_WORD_RE.lastIndex = 0;
    let text = '';
    let wm = YRC_WORD_RE.exec(body);
    while (wm) {
      text += decodeHtmlEntities(wm[3] || '');
      wm = YRC_WORD_RE.exec(body);
    }
    text = text.trim();
    if (text) rows.push({ time: startSec, text, translation: '' });
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseQrc(rawText) {
  const candidates = [];
  let hasQrcToken = false;
  const lines = String(rawText || '').split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    if (!trimmed || trimmed.startsWith('{') || HEADER_TAG_RE.test(trimmed)) continue;
    const lm = YRC_LINE_RE.exec(trimmed);
    if (!lm) continue;
    const startSec = (parseInt(lm[1], 10) || 0) / 1000;
    const body = lm[3] || '';
    QRC_WORD_RE.lastIndex = 0;
    let text = '';
    let matched = false;
    let wm = QRC_WORD_RE.exec(body);
    while (wm) {
      hasQrcToken = true;
      matched = true;
      text += decodeHtmlEntities(wm[1] || '');
      wm = QRC_WORD_RE.exec(body);
    }
    const clean = matched
      ? text.trim()
      : !body.startsWith('(') && !body.startsWith('<')
        ? decodeHtmlEntities(body).trim()
        : '';
    if (clean) candidates.push({ time: startSec, text: clean, translation: '' });
  }
  if (!hasQrcToken) return [];
  candidates.sort((a, b) => a.time - b.time);
  return candidates;
}

function parseKrc(rawText) {
  const rows = [];
  const lines = String(rawText || '').split(/\r?\n/);
  for (let i = 0; i < lines.length; i += 1) {
    const trimmed = lines[i].trim();
    const lm = YRC_LINE_RE.exec(trimmed);
    if (!lm) continue;
    const startSec = (parseInt(lm[1], 10) || 0) / 1000;
    const body = lm[3] || '';
    const firstTag = body.indexOf('<');
    let text = firstTag > 0 ? decodeHtmlEntities(body.slice(0, firstTag)) : '';
    KRC_WORD_RE.lastIndex = 0;
    let matched = false;
    let wm = KRC_WORD_RE.exec(body);
    while (wm) {
      matched = true;
      text += decodeHtmlEntities(wm[3] || '');
      wm = KRC_WORD_RE.exec(body);
    }
    text = text.trim();
    if (matched && text) rows.push({ time: startSec, text, translation: '' });
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseTtml(xmlText) {
  const rows = [];
  TTML_P_RE.lastIndex = 0;
  let pm = TTML_P_RE.exec(xmlText);
  while (pm) {
    const pAttrs = pm[1] || '';
    const pInner = pm[2] || '';
    const begin = getXmlAttr(pAttrs, 'begin');
    if (begin) {
      const startSec = parseTimestampMs(begin) / 1000;
      let translation = '';
      let mainText = '';
      TTML_SPAN_RE.lastIndex = 0;
      let sm = TTML_SPAN_RE.exec(pInner);
      while (sm) {
        const role = getXmlAttr(sm[1] || '', 'ttm:role');
        const content = decodeHtmlEntities((sm[2] || '').replace(/<[^>]+>/g, ''));
        if (role === 'x-translation') {
          translation = (translation ? translation + ' ' : '') + content.trim();
        } else if (role !== 'x-roman' && role !== 'x-bg') {
          mainText += content;
        }
        sm = TTML_SPAN_RE.exec(pInner);
      }
      const cleanMain = (mainText || decodeHtmlEntities(pInner.replace(/<[^>]+>/g, ''))).trim();
      if (cleanMain) rows.push({ time: startSec, text: cleanMain, translation });
    }
    pm = TTML_P_RE.exec(xmlText);
  }
  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseRawLrc(rawText) {
  if (!rawText || typeof rawText !== 'string') return [];
  const rows = [];
  const lines = rawText.split(/\r?\n/);

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i].trim();
    if (!line) continue;

    const timestamps = [];
    LINE_TIME_RE.lastIndex = 0;
    let match = LINE_TIME_RE.exec(line);
    while (match) {
      const minutes = parseInt(match[1], 10) || 0;
      const seconds = parseInt(match[2], 10) || 0;
      const fracStr = (match[3] || '0').padEnd(3, '0').slice(0, 3);
      const ms = parseInt(fracStr, 10) || 0;
      timestamps.push(minutes * 60 + seconds + ms / 1000);
      match = LINE_TIME_RE.exec(line);
    }

    const content = decodeHtmlEntities(line.replace(LINE_TIME_RE, '')).trim();
    if (!timestamps.length || !content) continue;

    for (let j = 0; j < timestamps.length; j += 1) {
      rows.push({ time: timestamps[j], text: content, translation: '' });
    }
  }

  rows.sort((a, b) => a.time - b.time);
  return rows;
}

function parseAutoDetect(rawText) {
  const trimmed = String(rawText || '').trim();
  if (!trimmed) return [];
  let rows = [];
  if (trimmed.indexOf('<tt') >= 0 || trimmed.indexOf('<p ') >= 0) {
    rows = parseTtml(trimmed);
  }
  if (!rows.length && trimmed.indexOf('<') >= 0 && trimmed.indexOf('>') >= 0 && trimmed.indexOf(',') >= 0) {
    rows = parseKrc(trimmed);
  }
  if (!rows.length && trimmed.indexOf('](') >= 0 && trimmed.indexOf(',') >= 0) {
    rows = parseYrc(trimmed);
  }
  if (!rows.length && trimmed.indexOf('(') >= 0 && trimmed.indexOf(')') >= 0 && trimmed.indexOf(',') >= 0) {
    rows = parseQrc(trimmed);
  }
  if (!rows.length) {
    rows = parseRawLrc(trimmed);
  }
  return rows;
}

function mergeTranslations(rows, transRows, toleranceSec) {
  const tol = toleranceSec || 0.5;
  const valid = transRows
    .filter((item) => item && item.text && item.text.trim() && item.text.trim() !== '//')
    .sort((a, b) => a.time - b.time);
  if (!rows.length || !valid.length) return;

  const usedMain = rows.map((r) => Boolean(r.translation));
  const usedAux = valid.map(() => false);

  for (let j = 0; j < valid.length; j += 1) {
    const aux = valid[j];
    for (let i = 0; i < rows.length; i += 1) {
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

  for (let j = 0; j < valid.length; j += 1) {
    if (usedAux[j]) continue;
    const aux = valid[j];
    let prevBound = -Infinity;
    for (let p = j - 1; p >= 0; p -= 1) {
      if (valid[p].time < aux.time) {
        prevBound = valid[p].time + 0.001;
        break;
      }
    }
    let nextBound = Infinity;
    for (let n = j + 1; n < valid.length; n += 1) {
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
    for (let i = 0; i < rows.length; i += 1) {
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

function parseLrc(rawText, translationText, filterMetadata) {
  let rows = parseAutoDetect(rawText);
  if (translationText) {
    mergeTranslations(rows, parseAutoDetect(translationText), 0.5);
  }
  if (filterMetadata !== false && rows.length > 3) {
    let start = 0;
    while (start < Math.min(rows.length - 1, 8) && META_RE.test(rows[start].text)) {
      start += 1;
    }
    rows = rows.slice(start);
  }
  return rows;
}

function findActiveLyricIndex(lyrics, currentTime, offsetSec) {
  if (!lyrics || !lyrics.length) return -1;
  const target = (currentTime || 0) + (offsetSec || 0);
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

function formatSeconds(sec) {
  const safe = Math.max(0, Math.floor(sec || 0));
  const m = Math.floor(safe / 60);
  const s = safe % 60;
  return String(m).padStart(2, '0') + ':' + String(s).padStart(2, '0');
}

module.exports = {
  parseLrc,
  parseYrc,
  parseQrc,
  parseKrc,
  parseTtml,
  findActiveLyricIndex,
  formatSeconds,
};
