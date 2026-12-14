// 快应用原生 LRC 歌词解析器与时间轴二分查找。

const LRC_TIME_RE = /\[(\d{1,3}):(\d{2})(?:\.(\d{1,3}))?\]/g

export function parseLrc(raw) {
  if (!raw || typeof raw !== 'string') return []
  const out = []
  const lines = raw.split(/\r?\n/)
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i].trim()
    if (!line) continue
    const stamps = []
    LRC_TIME_RE.lastIndex = 0
    let m = LRC_TIME_RE.exec(line)
    while (m) {
      const min = parseInt(m[1], 10) || 0
      const sec = parseInt(m[2], 10) || 0
      const ms = parseInt((m[3] || '0').padEnd(3, '0').slice(0, 3), 10) || 0
      stamps.push(min * 60 + sec + ms / 1000)
      m = LRC_TIME_RE.exec(line)
    }
    const text = line.replace(LRC_TIME_RE, '').trim()
    if (!stamps.length || !text) continue
    for (let j = 0; j < stamps.length; j += 1) {
      out.push({ time: stamps[j], text })
    }
  }
  out.sort((a, b) => a.time - b.time)
  return out
}

export function findLyricIndex(lyrics, currentTime, offsetSec) {
  if (!lyrics || !lyrics.length) return -1
  const t = (currentTime || 0) + (offsetSec || 0)
  if (t < lyrics[0].time) return -1
  let lo = 0
  let hi = lyrics.length - 1
  let res = 0
  while (lo <= hi) {
    const mid = (lo + hi) >> 1
    if (lyrics[mid].time <= t) {
      res = mid
      lo = mid + 1
    } else {
      hi = mid - 1
    }
  }
  return res
}

export function formatTime(sec) {
  const s = Math.max(0, Math.floor(sec || 0))
  const mm = String(Math.floor(s / 60)).padStart(2, '0')
  const ss = String(s % 60).padStart(2, '0')
  return mm + ':' + ss
}
