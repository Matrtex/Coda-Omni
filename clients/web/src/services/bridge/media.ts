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
import { pluginsApi } from './plugins';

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

  getComments: (sourceId: string, song: Song, sort = 'hot', offset = 0, limit = 30) =>
    pluginsApi.invokeSource<{ comments: CommentItem[]; hotComments?: CommentItem[]; total?: number }>(
      sourceId,
      'coda.comments@1',
      'getComments',
      [song, sort, offset, limit]
    ),

  getRecommend: (pluginId?: string) =>
    requestJson<{ tracks: Song[]; playlists: Playlist[] }>(
      pluginId ? `/api/recommend?pluginId=${encodeURIComponent(pluginId)}` : '/api/recommend'
    ),

  pullSync: () => requestJson<{ snapshot: SyncSnapshot | null }>('/api/sync'),
  pushSync: (snapshot: SyncSnapshot) => postJson<{ ok: boolean; updatedAt: number }>('/api/sync', { snapshot }, 'PUT'),
};
