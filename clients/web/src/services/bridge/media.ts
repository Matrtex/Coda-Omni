// Bridge 聚合搜索、音源/歌词/评论解析、推荐与跨端同步接口封装。

import type {
  Album,
  Artist,
  AudioSource,
  CommentItem,
  LyricsPayload,
  Playlist,
  Quality,
  Song,
  SyncSnapshot,
} from '@coda-omni/core';
import { postJson, requestJson } from './http';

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

  resolvePlayback: (song: Song, quality: Quality) =>
    postJson<{ audio: AudioSource }>('/api/playback/resolve', { song, quality }),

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
