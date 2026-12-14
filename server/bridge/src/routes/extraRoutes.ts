// Bridge 扩展能力路由模块：聚合推荐、歌曲评论转发与歌单/专辑/歌手详情转发。

import type { Song } from '@coda-omni/core';
import type { PluginHostManager } from '../runtime/pluginHost.js';

export async function handleRecommendAggregation(
  pluginManager: PluginHostManager,
  filterPluginId: string
): Promise<{ tracks: Record<string, unknown>[]; playlists: Record<string, unknown>[] }> {
  const targetSources = pluginManager
    .listSources()
    .filter((s) => s.mode === 'enabled' && s.capabilities.includes('recommend@1'))
    .filter((s) => !filterPluginId || s.id === filterPluginId);

  const tracks: Record<string, unknown>[] = [];
  const playlists: Record<string, unknown>[] = [];

  for (const src of targetSources) {
    try {
      const payload = (await pluginManager.invokeCapability(
        src.id,
        'recommend@1',
        'getHome',
        []
      )) as {
        songs?: Record<string, unknown>[];
        tracks?: Record<string, unknown>[];
        playlists?: Record<string, unknown>[];
      };
      for (const s of payload?.songs ?? payload?.tracks ?? []) {
        tracks.push({ ...s, sourceId: src.id, sourceName: src.name });
      }
      for (const p of payload?.playlists ?? []) {
        playlists.push({ ...p, sourceId: src.id, sourceName: src.name });
      }
    } catch {
      // 单个插件推荐失败不影响其余音源返回
    }
  }
  return { tracks, playlists };
}

export async function handleCommentsResolve(
  pluginManager: PluginHostManager,
  song: Song,
  limit = 20,
  offset = 0
): Promise<{ items: Record<string, unknown>[]; total?: number; hasMore?: boolean }> {
  const rt = pluginManager.getSourceRuntime(song.sourceId);
  if (!rt || !rt.capabilities['comments@1']) {
    return { items: [], total: 0, hasMore: false };
  }
  const page = (await pluginManager.invokeCapability(
    song.sourceId,
    'comments@1',
    'getSongComments',
    [song, limit, offset]
  )) as { items?: Record<string, unknown>[]; total?: number; hasMore?: boolean };

  return {
    items: page?.items ?? [],
    total: page?.total,
    hasMore: page?.hasMore,
  };
}

export async function handleDetailResolve(
  pluginManager: PluginHostManager,
  sourceId: string,
  kind: 'playlist' | 'album' | 'artist',
  id: string
): Promise<unknown> {
  const capMap = {
    playlist: { cap: 'playlist@1', method: 'getPlaylistDetail' },
    album: { cap: 'album@1', method: 'getAlbumDetail' },
    artist: { cap: 'artist@1', method: 'getArtistDetail' },
  } as const;
  const spec = capMap[kind];
  const rt = pluginManager.getSourceRuntime(sourceId);
  if (!rt || !rt.capabilities[spec.cap]) {
    return null;
  }
  return pluginManager.invokeCapability(sourceId, spec.cap, spec.method, [id]);
}
