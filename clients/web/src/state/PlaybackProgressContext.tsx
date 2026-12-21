// 高频播放进度上下文：将 60fps positionMs/durationMs 与主应用状态隔离，避免全局重渲染。

import { createContext, useContext } from 'react';

export interface PlaybackProgressValue {
  positionMs: number;
  durationMs: number;
}

export const PlaybackProgressContext = createContext<PlaybackProgressValue>({
  positionMs: 0,
  durationMs: 0,
});

export function usePlaybackProgress(): PlaybackProgressValue {
  return useContext(PlaybackProgressContext);
}
