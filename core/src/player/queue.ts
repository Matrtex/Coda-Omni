// 播放队列纯函数状态机与随机洗牌算法

import type { PlayMode, Song } from '../models/music.js';
import { getSongKey } from '../models/music.js';

export interface PlaybackQueueState {
  /** 原始顺序队列 */
  tracks: Song[];
  /** 当前播放顺序索引序列（随机模式下为洗牌后的下标序列） */
  order: number[];
  /** 当前在 order 中的游标 */
  cursor: number;
  mode: PlayMode;
}

export function createEmptyQueue(mode: PlayMode = 'repeat-all'): PlaybackQueueState {
  return { tracks: [], order: [], cursor: -1, mode };
}

/** Fisher-Yates 洗牌，并将指定首曲下标固定在索引 0 */
export function buildShuffledOrder(length: number, pinnedIndex: number, rng = Math.random): number[] {
  const indices = Array.from({ length }, (_, i) => i);
  if (length <= 1) return indices;

  const rest = indices.filter((i) => i !== pinnedIndex);
  for (let i = rest.length - 1; i > 0; i--) {
    const j = Math.floor(rng() * (i + 1));
    const tmp = rest[i]!;
    rest[i] = rest[j]!;
    rest[j] = tmp;
  }
  return pinnedIndex >= 0 && pinnedIndex < length ? [pinnedIndex, ...rest] : rest;
}

/** 用新列表替换播放队列并从指定曲目开始 */
export function setQueueTracks(
  tracks: Song[],
  startIndex = 0,
  mode: PlayMode = 'repeat-all',
  rng = Math.random
): PlaybackQueueState {
  if (tracks.length === 0) return createEmptyQueue(mode);
  const safeIdx = Math.max(0, Math.min(startIndex, tracks.length - 1));
  const order =
    mode === 'shuffle'
      ? buildShuffledOrder(tracks.length, safeIdx, rng)
      : Array.from({ length: tracks.length }, (_, i) => i);
  const cursor = mode === 'shuffle' ? 0 : safeIdx;
  return { tracks: [...tracks], order, cursor, mode };
}

/** 获取当前播放曲目 */
export function getCurrentTrack(state: PlaybackQueueState): Song | null {
  if (state.cursor < 0 || state.cursor >= state.order.length) return null;
  const trackIdx = state.order[state.cursor];
  return trackIdx !== undefined ? (state.tracks[trackIdx] ?? null) : null;
}

/** 获取按当前播放顺序排列的展示列表 */
export function getOrderedTracks(state: PlaybackQueueState): Song[] {
  return state.order
    .map((idx) => state.tracks[idx])
    .filter((s): s is Song => Boolean(s));
}

/** 切换循环/随机模式 */
export function setQueueMode(
  state: PlaybackQueueState,
  mode: PlayMode,
  rng = Math.random
): PlaybackQueueState {
  if (state.tracks.length === 0) return { ...state, mode };
  const currentTrackIdx = state.order[state.cursor] ?? 0;

  if (mode === 'shuffle') {
    const order = buildShuffledOrder(state.tracks.length, currentTrackIdx, rng);
    return { ...state, mode, order, cursor: 0 };
  }

  const order = Array.from({ length: state.tracks.length }, (_, i) => i);
  return { ...state, mode, order, cursor: currentTrackIdx };
}

/** 计算下一首状态（manual=true 表示用户手动点击下一首，跳过单曲循环锁定） */
export function advanceQueue(
  state: PlaybackQueueState,
  options?: { manual?: boolean; rng?: () => number }
): { state: PlaybackQueueState; track: Song | null } {
  if (state.order.length === 0) return { state, track: null };

  if (state.mode === 'repeat-one' && !options?.manual) {
    return { state, track: getCurrentTrack(state) };
  }

  const nextCursor = state.cursor + 1;
  if (nextCursor < state.order.length) {
    const nextState = { ...state, cursor: nextCursor };
    return { state: nextState, track: getCurrentTrack(nextState) };
  }

  if (state.mode === 'repeat-all' || state.mode === 'repeat-one' || state.mode === 'shuffle') {
    if (state.mode === 'shuffle') {
      const lastTrackIdx = state.order[state.cursor] ?? -1;
      const newOrder = buildShuffledOrder(state.tracks.length, -1, options?.rng);
      if (newOrder.length > 1 && newOrder[0] === lastTrackIdx) {
        const swap = newOrder[1]!;
        newOrder[1] = newOrder[0]!;
        newOrder[0] = swap;
      }
      const nextState = { ...state, order: newOrder, cursor: 0 };
      return { state: nextState, track: getCurrentTrack(nextState) };
    }
    const nextState = { ...state, cursor: 0 };
    return { state: nextState, track: getCurrentTrack(nextState) };
  }

  // sequence 模式播完停止
  return { state, track: null };
}

/** 计算上一首状态 */
export function retreatQueue(state: PlaybackQueueState): { state: PlaybackQueueState; track: Song | null } {
  if (state.order.length === 0) return { state, track: null };
  const prevCursor = state.cursor > 0 ? state.cursor - 1 : state.order.length - 1;
  const nextState = { ...state, cursor: prevCursor };
  return { state: nextState, track: getCurrentTrack(nextState) };
}

/** 插入到“下一首播放” */
export function enqueueNext(state: PlaybackQueueState, song: Song): PlaybackQueueState {
  if (state.tracks.length === 0) {
    return setQueueTracks([song], 0, state.mode);
  }
  const key = getSongKey(song);
  const existingIdx = state.tracks.findIndex((t) => getSongKey(t) === key);

  if (existingIdx !== -1) {
    const existingPos = state.order.indexOf(existingIdx);
    if (existingPos === state.cursor) return state;
    const newOrder = state.order.filter((idx) => idx !== existingIdx);
    const adjustedCursor = existingPos < state.cursor ? state.cursor - 1 : state.cursor;
    newOrder.splice(adjustedCursor + 1, 0, existingIdx);
    return { ...state, order: newOrder, cursor: adjustedCursor };
  }

  const newTracks = [...state.tracks, song];
  const newIdx = newTracks.length - 1;
  const newOrder = [...state.order];
  newOrder.splice(state.cursor + 1, 0, newIdx);
  return { ...state, tracks: newTracks, order: newOrder };
}

/** 从队列移除指定 order 位置的歌曲 */
export function removeAtOrderIndex(state: PlaybackQueueState, orderIndex: number): PlaybackQueueState {
  if (orderIndex < 0 || orderIndex >= state.order.length) return state;
  const newOrder = state.order.filter((_, i) => i !== orderIndex);
  if (newOrder.length === 0) return createEmptyQueue(state.mode);
  let nextCursor = state.cursor;
  if (orderIndex < state.cursor) {
    nextCursor = state.cursor - 1;
  } else if (orderIndex === state.cursor) {
    nextCursor = Math.min(state.cursor, newOrder.length - 1);
  }
  return { ...state, order: newOrder, cursor: nextCursor };
}
