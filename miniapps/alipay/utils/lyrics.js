// 原生 LRC 时间轴歌词解析器与二分游标定位工具。

const LINE_TIME_RE = /\[(\d{1,3}):(\d{2})(?:\.(\d{1,3}))?\]/g;

function parseLrc(rawText) {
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

    const content = line.replace(LINE_TIME_RE, '').trim();
    if (!timestamps.length || !content) continue;

    for (let j = 0; j < timestamps.length; j += 1) {
      rows.push({
        time: timestamps[j],
        text: content
      });
    }
  }

  rows.sort((a, b) => a.time - b.time);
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
  findActiveLyricIndex,
  formatSeconds
};
