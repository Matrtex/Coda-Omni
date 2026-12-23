// Bridge 聚合搜索、音源/歌词/评论解析、推荐与跨端同步接口封装。

import type {
  Album,
  Artist,
  CommentItem,
  LyricsPayload,
  PlaybackResolveResult,
  Playlist,
  Quality,
  Song,
  SyncSnapshot,
  TrackQualitiesResult,
} from '@coda-omni/core';
import { postJson, postJsonWithStatus, requestJson } from './http';

export interface AggregateSearchBucket<T> {
  sourceId: string;
  sourceName: string;
  items: T[];
  total?: number;
  hasMore?: boolean;
  error?: string;
}

export const mediaApi = {
  aggregateSearch: <T = Song | Album | Artist | Playlist>(params: {
    keyword: string;
    type: 'songs' | 'albums' | 'artists' | 'playlists';
    sourceIds?: string[];
    limit?: number;
    offset?: number;
  }) => postJson<{ results: AggregateSearchBucket<T>[] }>('/api/aggregate/search', params),

  resolvePlayback: async (
    song: Song,
    quality: Quality | string,
    options?: { allowQualityDowngrade?: boolean; allowCrossSourceFallback?: boolean; signal?: AbortSignal }
  ): Promise<PlaybackResolveResult> => {
    const { ok, data } = await postJsonWithStatus<Partial<PlaybackResolveResult> & { error?: string }>(
      '/api/playback/resolve',
      {
        song,
        quality,
        allowCrossSourceFallback: options?.allowCrossSourceFallback ?? false,
        allowQualityDowngrade: options?.allowQualityDowngrade ?? true,
      },
      options?.signal
    );
    if (ok && data?.audio) {
      return {
        status: data.status === 'trial_only' ? 'trial_only' : 'playable',
        audio: data.audio,
        reason: data.reason,
        message: data.message,
        sourceId: data.sourceId || song.sourceId,
        sourceName: data.sourceName,
        availableQualities: data.availableQualities,
      };
    }
    return {
      status: 'unavailable',
      reason: data?.reason || 'unavailable',
      message: data?.message || data?.error || '当前原平台暂不可播放该曲目',
      sourceId: data?.sourceId || song.sourceId,
      sourceName: data?.sourceName,
      availableQualities: data?.availableQualities,
    };
  },

  getTrackQualities: (song: Song, signal?: AbortSignal) =>
    postJson<TrackQualitiesResult>('/api/playback/qualities', { song }, 'POST', signal),

  resolveLyrics: (song: Song, allowCommunityFallback = true) =>
    postJson<{ lyrics: LyricsPayload | null }>('/api/lyrics/resolve', { song, allowCommunityFallback }),

  getComments: (song: Song, sort: 'hot' | 'latest' = 'hot', offset = 0, limit = 25) =>
    postJson<{ items: CommentItem[]; total?: number; hasMore?: boolean }>('/api/comments', {
      song,
      sort,
      offset,
      limit,
    }),

  getRecommend: (pluginId?: string) =>
    requestJson<{ tracks: Song[]; playlists: Playlist[]; albums?: Album[] }>(
      pluginId ? `/api/recommend?pluginId=${encodeURIComponent(pluginId)}` : '/api/recommend'
    ),

  getHotSearch: (sourceId = 'aggregate') =>
    requestJson<{ sourceId: string; keywords: string[] }>(
      `/api/search/hot?sourceId=${encodeURIComponent(sourceId || 'aggregate')}`
    ),

  getDetail: <T = Record<string, unknown>>(params: {
    sourceId: string;
    kind: 'artist' | 'album' | 'playlist';
    id: string;
    name?: string;
    artist?: string;
  }) => postJson<{ detail: T | null }>('/api/detail', params),

  pullSync: () => requestJson<{ snapshot: SyncSnapshot | null }>('/api/sync'),
  pushSync: (snapshot: SyncSnapshot) => postJson<{ ok: boolean; updatedAt: number }>('/api/sync', { snapshot }, 'PUT'),
};
