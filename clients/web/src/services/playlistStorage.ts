// Web 端歌单本地持久化提交辅助：先同步写入 localStorage 确认成功，配额超限或写入失败时保持原数据不变。

import type { LocalPlaylist, Song } from '@coda-omni/core';

export interface PlaylistStorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
}

export interface PlaylistCommitOutcome {
  ok: boolean;
  playlists: LocalPlaylist[];
  error?: string;
}

export interface PlatformPlaylistSyncSummary {
  saved: number;
  detailFailed: number;
  writeFailed: number;
  untried: number;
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

/**
 * 按歌单原子同步平台歌单：
 * - 拉取详情失败或未返回有效 songs 数组时跳过创建，仅在正常返回（含空列表 []）时创建；
 * - 首个写盘失败立即中止，严格区分 saved / detailFailed / writeFailed / untried 计数。
 */
export async function syncPlatformPlaylistsAtomic<T extends { title: string; description?: string }>(
  playlists: T[],
  source: { id: string; name: string; shortName: string },
  fetchDetail: (pl: T) => Promise<{ songs?: Song[] } | null | undefined>,
  createPlaylist: (
    title: string,
    description: string,
    tracks: Song[]
  ) => LocalPlaylist | null
): Promise<PlatformPlaylistSyncSummary> {
  const targets = playlists.slice(0, 8);
  let saved = 0;
  let detailFailed = 0;
  let writeFailed = 0;
  let untried = 0;

  for (let i = 0; i < targets.length; i += 1) {
    const pl = targets[i]!;
    let detail: { songs?: Song[] } | null | undefined;
    try {
      detail = await fetchDetail(pl);
    } catch {
      detailFailed += 1;
      continue;
    }
    if (!detail || !Array.isArray(detail.songs)) {
      detailFailed += 1;
      continue;
    }
    const tracks = detail.songs.slice(0, 80).map((track) => ({
      ...track,
      sourceId: track.sourceId || source.id,
    }));
    const created = createPlaylist(
      `${pl.title} · ${source.shortName}`,
      pl.description || `同步自 ${source.name}`,
      tracks
    );
    if (!created) {
      writeFailed = 1;
      untried = targets.length - i - 1;
      break;
    }
    saved += 1;
  }

  return { saved, detailFailed, writeFailed, untried };
}

/** 格式化平台资料库同步结果提示，明确区分已保存、详情失败、写入失败与未尝试歌单数。 */
export function formatPlatformSyncNotice(
  sourceName: string,
  likedImported: number,
  summary: PlatformPlaylistSyncSummary
): string {
  const notes: string[] = [];
  if (summary.detailFailed > 0) notes.push(`${summary.detailFailed} 个歌单详情拉取失败已跳过`);
  if (summary.writeFailed > 0) notes.push(`${summary.writeFailed} 个歌单写入本地存储失败`);
  if (summary.untried > 0) notes.push(`${summary.untried} 个歌单未尝试`);
  const suffix = notes.length > 0 ? `（部分失败：${notes.join('，')}）` : '';
  return `已同步「${sourceName}」：新增喜欢 ${likedImported} 首，已保存歌单 ${summary.saved} 个${suffix}`;
}
