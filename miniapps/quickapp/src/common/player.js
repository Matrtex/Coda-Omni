// 快应用全局原生音频播放控制器：驱动 @system.audio、维护队列、收藏与听歌报告。

import audio from '@system.audio'
import storage from '@system.storage'
import prompt from '@system.prompt'
import { resolveTrackUrl, fetchLyrics, pushSyncSnapshot, pullSyncLikedSongs } from './api'
import { parseLrc, findLyricIndex, formatTime } from './lyrics'

const KEY_LIBRARY = 'coda_omni_quickapp_library'
const listeners = []
let sleepTimerId = null

const state = {
  queue: [],
  currentIndex: -1,
  currentTrack: null,
  isPlaying: false,
  currentTime: 0,
  duration: 0,
  playMode: 'sequence',
  lyricOffsetSec: 0,
  sleepMinutesLeft: 0,
  lyrics: [],
  activeLyricIndex: -1,
  favorites: [],
  history: [],
  stats: {
    totalPlays: 0,
    totalSeconds: 0,
    artistCounts: {}
  }
}

let initialized = false

function snapshot() {
  return {
    queue: state.queue,
    currentIndex: state.currentIndex,
    currentTrack: state.currentTrack,
    isPlaying: state.isPlaying,
    currentTime: state.currentTime,
    duration: state.duration,
    currentTimeText: formatTime(state.currentTime),
    durationText: formatTime(state.duration),
    playMode: state.playMode,
    lyricOffsetSec: state.lyricOffsetSec,
    sleepMinutesLeft: state.sleepMinutesLeft,
    lyrics: state.lyrics,
    activeLyricIndex: state.activeLyricIndex,
    favorites: state.favorites,
    history: state.history,
    stats: state.stats,
    isFavorite: state.currentTrack ? isTrackFavorite(state.currentTrack.id) : false
  }
}

function notify() {
  const snap = snapshot()
  listeners.forEach((fn) => {
    try {
      fn(snap)
    } catch (_err) {
      // 忽略页面卸载时回调异常
    }
  })
}

function saveLibrary() {
  storage.set({
    key: KEY_LIBRARY,
    value: JSON.stringify({
      favorites: state.favorites,
      history: state.history,
      stats: state.stats
    })
  })
}

function init() {
  if (initialized) return
  initialized = true

  storage.get({
    key: KEY_LIBRARY,
    success(raw) {
      if (!raw) return
      try {
        const parsed = JSON.parse(raw)
        state.favorites = parsed.favorites || []
        state.history = parsed.history || []
        state.stats = parsed.stats || state.stats
        notify()
      } catch (_err) {
        // 忽略损坏缓存
      }
    }
  })

  audio.onplay = () => {
    state.isPlaying = true
    notify()
  }
  audio.onpause = () => {
    state.isPlaying = false
    notify()
  }
  audio.onstop = () => {
    state.isPlaying = false
    notify()
  }
  audio.onended = () => {
    playNext(true)
  }
  audio.ontimeupdate = () => {
    const now = Number(audio.currentTime) || 0
    const dur = Number(audio.duration) || state.duration || 0
    const delta = now - state.currentTime
    if (delta > 0 && delta < 5) {
      state.stats.totalSeconds += delta
    }
    state.currentTime = now
    if (dur > 0) state.duration = dur
    state.activeLyricIndex = findLyricIndex(state.lyrics, state.currentTime, state.lyricOffsetSec)
    notify()
  }
  audio.onerror = () => {
    state.isPlaying = false
    prompt.showToast({ message: '原生音频流播放失败' })
    notify()
  }
}

function subscribe(fn) {
  listeners.push(fn)
  fn(snapshot())
  return () => {
    const i = listeners.indexOf(fn)
    if (i >= 0) listeners.splice(i, 1)
  }
}

function isTrackFavorite(trackId) {
  return state.favorites.some((t) => t.id === trackId)
}

function playTrack(track, queueList) {
  if (!track) return
  if (Array.isArray(queueList) && queueList.length) {
    state.queue = queueList.slice()
  } else if (!state.queue.some((t) => t.id === track.id)) {
    state.queue = state.queue.concat([track])
  }
  state.currentIndex = state.queue.findIndex((t) => t.id === track.id)
  state.currentTrack = track
  state.currentTime = 0
  state.duration = Number(track.duration) || 0
  state.lyrics = []
  state.activeLyricIndex = -1

  state.stats.totalPlays += 1
  const artist = track.artist || '未知歌手'
  state.stats.artistCounts[artist] = (state.stats.artistCounts[artist] || 0) + 1
  state.history = [track].concat(state.history.filter((t) => t.id !== track.id)).slice(0, 50)
  saveLibrary()
  notify()

  fetchLyrics(track).then((res) => {
    const raw = (res && (res.lrc || res.lyric || res.raw)) || ''
    const trans = (res && res.translation) || ''
    state.lyrics = parseLrc(raw, trans, false)
    state.activeLyricIndex = findLyricIndex(state.lyrics, state.currentTime, state.lyricOffsetSec)
    notify()
  }).catch(() => {})

  const direct = track.url || track.audioUrl
  const p = direct ? Promise.resolve({ url: direct }) : resolveTrackUrl(track)
  p.then((res) => {
    if (!res || !res.url) {
      prompt.showToast({ message: '未获取到可播放地址' })
      return
    }
    audio.title = track.title || '未命名曲目'
    audio.artist = track.artist || '未知歌手'
    audio.cover = track.coverUrl || ''
    audio.src = res.url
    audio.play()
  }).catch((err) => {
    prompt.showToast({ message: err.message || '音频解析失败' })
  })
}

function togglePlay() {
  if (!state.currentTrack) return
  if (state.isPlaying) {
    audio.pause()
  } else {
    audio.play()
  }
}

function seekTo(sec) {
  if (!state.currentTrack) return
  const clamped = Math.max(0, Math.min(sec, state.duration || sec))
  audio.currentTime = clamped
  state.currentTime = clamped
  notify()
}

function playNext(autoEnd) {
  if (!state.queue.length) return
  if (autoEnd && state.playMode === 'single' && state.currentTrack) {
    playTrack(state.currentTrack)
    return
  }
  let idx = state.currentIndex + 1
  if (state.playMode === 'shuffle' && state.queue.length > 1) {
    idx = Math.floor(Math.random() * state.queue.length)
  } else if (idx >= state.queue.length) {
    idx = 0
  }
  playTrack(state.queue[idx])
}

function playPrev() {
  if (!state.queue.length) return
  let idx = state.currentIndex - 1
  if (idx < 0) idx = state.queue.length - 1
  playTrack(state.queue[idx])
}

function cyclePlayMode() {
  const modes = ['sequence', 'single', 'shuffle']
  state.playMode = modes[(modes.indexOf(state.playMode) + 1) % modes.length]
  const labels = { sequence: '列表循环', single: '单曲循环', shuffle: '随机播放' }
  prompt.showToast({ message: labels[state.playMode] })
  notify()
}

function adjustOffset(delta) {
  state.lyricOffsetSec = Math.round((state.lyricOffsetSec + delta) * 10) / 10
  state.activeLyricIndex = findLyricIndex(state.lyrics, state.currentTime, state.lyricOffsetSec)
  notify()
}

function toggleFavorite(track) {
  const target = track || state.currentTrack
  if (!target) return
  if (isTrackFavorite(target.id)) {
    state.favorites = state.favorites.filter((t) => t.id !== target.id)
    prompt.showToast({ message: '已取消喜欢' })
  } else {
    state.favorites = [target].concat(state.favorites)
    prompt.showToast({ message: '已加入我喜欢' })
  }
  saveLibrary()
  notify()
}

function setSleepTimer(minutes) {
  if (sleepTimerId) {
    clearTimeout(sleepTimerId)
    sleepTimerId = null
  }
  state.sleepMinutesLeft = minutes || 0
  if (minutes > 0) {
    sleepTimerId = setTimeout(() => {
      if (state.isPlaying) audio.pause()
      state.sleepMinutesLeft = 0
      sleepTimerId = null
      notify()
    }, minutes * 60 * 1000)
    prompt.showToast({ message: '已设置 ' + minutes + ' 分钟后暂停' })
  } else {
    prompt.showToast({ message: '已关闭睡眠定时' })
  }
  notify()
}

function pushSync() {
  return pushSyncSnapshot(state.favorites).then(() => {
    prompt.showToast({ message: '已推送我喜欢至跨端快照' })
    return true
  }).catch(() => {
    prompt.showToast({ message: '跨端推送失败' })
    return false
  })
}

function pullSync() {
  return pullSyncLikedSongs().then((pulled) => {
    const exists = {}
    state.favorites.forEach((f) => { exists[f.id] = true })
    const added = pulled.filter((t) => t.id && !exists[t.id])
    if (added.length) {
      state.favorites = added.concat(state.favorites)
      saveLibrary()
      notify()
    }
    prompt.showToast({ message: '已合并 ' + added.length + ' 首喜欢曲目' })
    return added.length
  })
}

export default {
  init,
  subscribe,
  getState: snapshot,
  playTrack,
  togglePlay,
  seekTo,
  playNext,
  playPrev,
  cyclePlayMode,
  adjustOffset,
  setSleepTimer,
  toggleFavorite,
  pushSync,
  pullSync
}
