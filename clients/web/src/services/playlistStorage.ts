// Web 端歌单本地持久化提交辅助：先同步写入 localStorage 确认成功，配额超限或写入失败时保持原数据不变。

import type { LocalPlaylist } from '@coda-omni/core';

export interface PlaylistStorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export interface PlaylistCommitOutcome {
  ok: boolean;
  playlists: LocalPlaylist[];
  error?: string;
}

/** 同步尝试写入本地存储；成功才返回新列表，失败完整保留 prev 并返回错误信息。 */
export function commitLocalPlaylistsPersistence(
  storage: PlaylistStorageLike,
  storageKey: string,
  prev: LocalPlaylist[],
  next: LocalPlaylist[]
): PlaylistCommitOutcome {
  try {
    const serialized = JSON.stringify(next);
    storage.setItem(storageKey, serialized);
    return { ok: true, playlists: next };
  } catch (err) {
    const reason =
      err instanceof Error && (err.name === 'QuotaExceededError' || err.message.toLowerCase().includes('quota'))
        ? '浏览器本地存储空间已满，已保留原歌单数据'
        : '保存歌单到本地存储失败，已保留原歌单数据';
    return { ok: false, playlists: prev, error: reason };
  }
}
