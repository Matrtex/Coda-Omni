// 原生小程序全局播放引擎：封装 BackgroundAudioManager、队列状态机、收藏与听歌统计。

const platform = require('./platform');
const api = require('./api');
const lyricsUtil = require('./lyrics');

const KEY_FAVORITES = 'coda_omni_favorites';
const KEY_HISTORY = 'coda_omni_history';
const KEY_STATS = 'coda_omni_play_stats';

const listeners = [];
let audio = null;
let sleepTimerId = null;

const state = {
  queue: [],
  currentIndex: -1,
  currentTrack: null,
  isPlaying: false,
  currentTime: 0,
  duration: 0,
  playMode: 'sequence',
  lyricOffsetSec: 0,
  lyrics: [],
  comments: [],
  activeLyricIndex: -1,
  sleepMinutesLeft: 0,
  favorites: [],
  history: [],
  stats: {
    totalPlays: 0,
    totalSeconds: 0,
    artistCounts: {}
  }
};

function notify() {
  const snapshot = getState();
  listeners.forEach((fn) => {
    try {
      fn(snapshot);
    } catch (_err) {
      // 忽略单页面监听异常
    }
  });
}

function persistLibrary() {
  platform.setStorageSync(KEY_FAVORITES, state.favorites);
  platform.setStorageSync(KEY_HISTORY, state.history);
  platform.setStorageSync(KEY_STATS, state.stats);
}

function bindAudioEvents(driver) {
  if (!driver) return;
  if (typeof driver.onPlay === 'function') {
    driver.onPlay(() => {
      state.isPlaying = true;
      notify();
    });
  }
  if (typeof driver.onPause === 'function') {
    driver.onPause(() => {
      state.isPlaying = false;
      notify();
    });
  }
  if (typeof driver.onStop === 'function') {
    driver.onStop(() => {
      state.isPlaying = false;
      notify();
    });
  }
  if (typeof driver.onEnded === 'function') {
    driver.onEnded(() => {
      playNext(true);
    });
  }
  if (typeof driver.onNext === 'function') {
    driver.onNext(() => playNext(false));
  }
  if (typeof driver.onPrev === 'function') {
    driver.onPrev(() => playPrev());
  }
  if (typeof driver.onTimeUpdate === 'function') {
    driver.onTimeUpdate(() => {
      const now = Number(driver.currentTime) || 0;
      const dur = Number(driver.duration) || state.duration || 0;
      const delta = now - state.currentTime;
      if (delta > 0 && delta < 5) {
        state.stats.totalSeconds += delta;
      }
      state.currentTime = now;
      if (dur > 0) state.duration = dur;
      state.activeLyricIndex = lyricsUtil.findActiveLyricIndex(
        state.lyrics,
        state.currentTime,
        state.lyricOffsetSec
      );
      notify();
    });
  }
  if (typeof driver.onError === 'function') {
    driver.onError(() => {
      state.isPlaying = false;
      platform.showToast('音频流播放失败，请检查音源或网关');
      notify();
    });
  }
}

function init() {
  state.favorites = platform.getStorageSync(KEY_FAVORITES, []) || [];
  state.history = platform.getStorageSync(KEY_HISTORY, []) || [];
  state.stats = platform.getStorageSync(KEY_STATS, {
    totalPlays: 0,
    totalSeconds: 0,
    artistCounts: {}
  }) || { totalPlays: 0, totalSeconds: 0, artistCounts: {} };

  if (!audio) {
    audio = platform.createAudioDriver();
    bindAudioEvents(audio);
  }
  notify();
}

function subscribe(listener) {
  listeners.push(listener);
  listener(getState());
  return function unsubscribe() {
    const idx = listeners.indexOf(listener);
    if (idx >= 0) listeners.splice(idx, 1);
  };
}

function getState() {
  return {
    queue: state.queue,
    currentIndex: state.currentIndex,
    currentTrack: state.currentTrack,
    isPlaying: state.isPlaying,
    currentTime: state.currentTime,
    duration: state.duration,
    currentTimeText: lyricsUtil.formatSeconds(state.currentTime),
    durationText: lyricsUtil.formatSeconds(state.duration),
    playMode: state.playMode,
    lyricOffsetSec: state.lyricOffsetSec,
    lyrics: state.lyrics,
    comments: state.comments,
    activeLyricIndex: state.activeLyricIndex,
    sleepMinutesLeft: state.sleepMinutesLeft,
    favorites: state.favorites,
    history: state.history,
    stats: state.stats,
    isCurrentFavorite: state.currentTrack ? isFavorite(state.currentTrack.id) : false
  };
}

function recordPlayStats(track) {
  state.stats.totalPlays += 1;
  const artist = track.artist || '未知歌手';
  state.stats.artistCounts[artist] = (state.stats.artistCounts[artist] || 0) + 1;
  state.history = [track].concat(state.history.filter((item) => item.id !== track.id)).slice(0, 50);
  persistLibrary();
}

function loadLyricsForTrack(track) {
  state.lyrics = [];
  state.comments = [];
  state.activeLyricIndex = -1;
  api.fetchLyrics(track).then((res) => {
    const raw = (res && (res.lrc || res.lyric || res.raw)) || '';
    const trans = (res && res.translation) || '';
    state.lyrics = lyricsUtil.parseLrc(raw, trans, false);
    state.activeLyricIndex = lyricsUtil.findActiveLyricIndex(
      state.lyrics,
      state.currentTime,
      state.lyricOffsetSec
    );
    notify();
  }).catch(() => {
    state.lyrics = [];
    notify();
  });

  api.fetchComments(track).then((list) => {
    state.comments = list || [];
    notify();
  }).catch(() => {
    state.comments = [];
  });
}

function pushSync() {
  return api.pushSyncSnapshot(state.favorites).then(() => {
    platform.showToast('已推送至跨端快照');
    return true;
  }).catch((err) => {
    platform.showToast(err.message || '推送同步失败');
    return false;
  });
}

function pullSync() {
  return api.pullSyncLikedSongs().then((pulled) => {
    const exists = {};
    state.favorites.forEach((f) => { exists[f.id] = true; });
    const added = pulled.filter((t) => t.id && !exists[t.id]);
    if (added.length) {
      state.favorites = added.concat(state.favorites);
      persistLibrary();
      notify();
    }
    platform.showToast('已合并 ' + added.length + ' 首喜欢曲目');
    return added.length;
  });
}

function playTrack(track, queueList) {
  if (!track) return;
  if (Array.isArray(queueList) && queueList.length) {
    state.queue = queueList.slice();
  } else if (!state.queue.some((item) => item.id === track.id)) {
    state.queue = state.queue.concat([track]);
  }
  state.currentIndex = state.queue.findIndex((item) => item.id === track.id);
  state.currentTrack = track;
  state.currentTime = 0;
  state.duration = Number(track.duration) || 0;
  recordPlayStats(track);
  loadLyricsForTrack(track);
  notify();

  const directUrl = track.url || track.audioUrl;
  const urlPromise = directUrl
    ? Promise.resolve({ url: directUrl })
    : api.resolveTrackUrl(track, 'high');

  urlPromise.then((res) => {
    const playableUrl = res && res.url;
    if (!playableUrl) {
      platform.showToast('未获取到可播放音频流');
      return;
    }
    if (!audio) {
      audio = platform.createAudioDriver();
      bindAudioEvents(audio);
    }
    if (!audio) return;
    audio.title = track.title || '未命名曲目';
    audio.singer = track.artist || '未知歌手';
    audio.epname = track.album || 'Coda-Omni';
    if (track.coverUrl) {
      audio.coverImgUrl = track.coverUrl;
    }
    audio.src = playableUrl;
    if (typeof audio.play === 'function') {
      audio.play();
    }
  }).catch((err) => {
    platform.showToast(err.message || '获取音频地址失败');
  });
}

function enqueueNext(track) {
  if (!track) return;
  const filtered = state.queue.filter((item) => item.id !== track.id);
  const insertAt = state.currentIndex >= 0 ? state.currentIndex + 1 : 0;
  filtered.splice(insertAt, 0, track);
  state.queue = filtered;
  platform.showToast('已加入下一首播放');
  notify();
}

function togglePlay() {
  if (!audio || !state.currentTrack) return;
  if (state.isPlaying) {
    audio.pause();
  } else {
    audio.play();
  }
}

function seekTo(seconds) {
  if (!audio || !state.currentTrack) return;
  const clamped = Math.max(0, Math.min(seconds, state.duration || seconds));
  if (typeof audio.seek === 'function') {
    audio.seek(clamped);
  }
  state.currentTime = clamped;
  notify();
}

function playNext(fromAutoEnd) {
  if (!state.queue.length) return;
  if (fromAutoEnd && state.playMode === 'single' && state.currentTrack) {
    playTrack(state.currentTrack);
    return;
  }
  let nextIdx = state.currentIndex + 1;
  if (state.playMode === 'shuffle' && state.queue.length > 1) {
    nextIdx = Math.floor(Math.random() * state.queue.length);
  } else if (nextIdx >= state.queue.length) {
    nextIdx = 0;
  }
  playTrack(state.queue[nextIdx]);
}

function playPrev() {
  if (!state.queue.length) return;
  let prevIdx = state.currentIndex - 1;
  if (prevIdx < 0) prevIdx = state.queue.length - 1;
  playTrack(state.queue[prevIdx]);
}

function cyclePlayMode() {
  const order = ['sequence', 'single', 'shuffle'];
  const idx = order.indexOf(state.playMode);
  state.playMode = order[(idx + 1) % order.length];
  const labels = { sequence: '列表循环', single: '单曲循环', shuffle: '随机播放' };
  platform.showToast(labels[state.playMode]);
  notify();
}

function adjustLyricOffset(deltaSec) {
  state.lyricOffsetSec = Math.round((state.lyricOffsetSec + deltaSec) * 10) / 10;
  state.activeLyricIndex = lyricsUtil.findActiveLyricIndex(
    state.lyrics,
    state.currentTime,
    state.lyricOffsetSec
  );
  notify();
}

function setSleepTimer(minutes) {
  if (sleepTimerId) {
    clearTimeout(sleepTimerId);
    sleepTimerId = null;
  }
  state.sleepMinutesLeft = minutes || 0;
  if (minutes > 0) {
    sleepTimerId = setTimeout(() => {
      if (audio && state.isPlaying) {
        audio.pause();
      }
      state.sleepMinutesLeft = 0;
      sleepTimerId = null;
      notify();
    }, minutes * 60 * 1000);
    platform.showToast('已设置 ' + minutes + ' 分钟后暂停');
  } else {
    platform.showToast('已关闭睡眠定时');
  }
  notify();
}

function isFavorite(trackId) {
  return state.favorites.some((item) => item.id === trackId);
}

function toggleFavorite(track) {
  const target = track || state.currentTrack;
  if (!target) return;
  if (isFavorite(target.id)) {
    state.favorites = state.favorites.filter((item) => item.id !== target.id);
    platform.showToast('已取消喜欢');
  } else {
    state.favorites = [target].concat(state.favorites);
    platform.showToast('已加入我喜欢');
  }
  persistLibrary();
  notify();
}

module.exports = {
  init,
  subscribe,
  getState,
  playTrack,
  enqueueNext,
  togglePlay,
  seekTo,
  playNext,
  playPrev,
  cyclePlayMode,
  adjustLyricOffset,
  setSleepTimer,
  isFavorite,
  toggleFavorite,
  pushSync,
  pullSync
};
