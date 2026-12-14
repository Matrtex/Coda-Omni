// Bridge 服务客户端封装：统一调用插件能力、管理插件与音源、流媒体代理与跨端同步

import type {
  Album,
  Artist,
  AudioSource,
  CommentItem,
  CustomLxSourceRecord,
  InstalledPluginRecord,
  LyricsPayload,
  Playlist,
  PluginEnableMode,
  PluginLogEntry,
  PluginRepoFeed,
  Quality,
  Song,
  SyncSnapshot,
} from '@coda-omni/core';

export interface ActiveSourceSummary {
  id: string;
  pluginId: string;
  name: string;
  shortName: string;
  mode: PluginEnableMode;
  capabilities: string[];
  palette?: [string, string, string, string];
  glyph?: string;
}

export interface BridgeHealth {
  ok: boolean;
  name: string;
  version: string;
  pluginCount: number;
  sourceCount: number;
  lxSourceCount: number;
}

export interface AggregateSearchBucket<T> {
  sourceId: string;
  sourceName: string;
  items: T[];
  total?: number;
  hasMore?: boolean;
  error?: string;
}

async function requestJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, init);
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error((data as { error?: string }).error || `请求失败 (${res.status})`);
  }
  return data as T;
}

/** 将外部图片或音频 URL 自动路由到 Bridge 防跨域/防盗链代理 */
export function buildProxiedImageUrl(url?: string): string | undefined {
  if (!url) return undefined;
  if (url.startsWith('data:') || url.startsWith('blob:') || url.startsWith('/')) return url;
  return `/api/proxy/image?url=${encodeURIComponent(url)}`;
}

export function buildProxiedAudioUrl(url: string): string {
  if (url.startsWith('blob:') || url.startsWith('data:') || url.startsWith('/')) return url;
  return `/api/proxy/audio?url=${encodeURIComponent(url)}`;
}

export const bridgeApi = {
  getHealth: () => requestJson<BridgeHealth>('/api/health'),

  // 插件与音源管理
  listPlugins: () => requestJson<{ plugins: InstalledPluginRecord[] }>('/api/plugins'),
  installPluginZip: async (file: File) => {
    const buf = await file.arrayBuffer();
    return requestJson<{ plugin: InstalledPluginRecord }>('/api/plugins/install-zip', {
      method: 'POST',
      headers: { 'content-type': 'application/octet-stream' },
      body: buf,
    });
  },
  installPluginUrl: (url: string, sha256?: string) =>
    requestJson<{ plugin: InstalledPluginRecord }>('/api/plugins/install-url', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ url, sha256 }),
    }),
  installPluginDir: (directory: string) =>
    requestJson<{ plugin: InstalledPluginRecord }>('/api/plugins/install-dir', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ directory }),
    }),
  setPluginMode: (id: string, mode: PluginEnableMode) =>
    requestJson<{ plugin: InstalledPluginRecord }>(`/api/plugins/${encodeURIComponent(id)}/mode`, {
      method: 'PATCH',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ mode }),
    }),
  uninstallPlugin: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/plugins/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // 插件源管理
  listPluginRepos: () => requestJson<{ repos: string[] }>('/api/plugin-repos'),
  addPluginRepo: (url: string) =>
    requestJson<{ repos: string[] }>('/api/plugin-repos', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ url }),
    }),
  removePluginRepo: (url: string) =>
    requestJson<{ repos: string[] }>('/api/plugin-repos', {
      method: 'DELETE',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ url }),
    }),
  fetchPluginRepo: (url: string) =>
    requestJson<{ feed: PluginRepoFeed }>(`/api/plugin-repos/fetch?url=${encodeURIComponent(url)}`),

  // 洛雪脚本管理
  listLxSources: () => requestJson<{ sources: CustomLxSourceRecord[] }>('/api/lx-sources'),
  installLxSource: (code: string, filename?: string) =>
    requestJson<{ source: CustomLxSourceRecord }>('/api/lx-sources', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code, filename }),
    }),
  toggleLxSource: (id: string, enabled: boolean) =>
    requestJson<{ source: CustomLxSourceRecord }>(`/api/lx-sources/${encodeURIComponent(id)}`, {
      method: 'PATCH',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ enabled }),
    }),
  removeLxSource: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/lx-sources/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  // 日志与已注册平台
  getLogs: (pluginId?: string) =>
    requestJson<{ logs: PluginLogEntry[] }>(
      pluginId ? `/api/logs?pluginId=${encodeURIComponent(pluginId)}` : '/api/logs'
    ),
  listSources: () => requestJson<{ sources: ActiveSourceSummary[] }>('/api/sources'),

  // 能力调用
  invokeSource: <T = unknown>(sourceId: string, capability: string, method: string, args: unknown[] = []) =>
    requestJson<{ result: T }>(`/api/sources/${encodeURIComponent(sourceId)}/invoke`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ capability, method, args }),
    }).then((r) => r.result),

  // 聚合搜索
  aggregateSearch: <T = Song | Album | Artist | Playlist>(params: {
    keyword: string;
    type: 'songs' | 'albums' | 'artists' | 'playlists';
    sourceIds?: string[];
    limit?: number;
    offset?: number;
  }) =>
    requestJson<{ results: AggregateSearchBucket<T>[] }>('/api/aggregate/search', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(params),
    }),

  // 音源与歌词解析
  resolvePlayback: (song: Song, quality: Quality) =>
    requestJson<{ audio: AudioSource }>('/api/playback/resolve', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ song, quality }),
    }),

  resolveLyrics: (song: Song, allowCommunityFallback = true) =>
    requestJson<{ lyrics: LyricsPayload | null }>('/api/lyrics/resolve', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ song, allowCommunityFallback }),
    }),

  getComments: (sourceId: string, song: Song, sort = 'hot', offset = 0, limit = 30) =>
    bridgeApi.invokeSource<{ comments: CommentItem[]; hotComments?: CommentItem[]; total?: number }>(
      sourceId,
      'coda.comments@1',
      'getComments',
      [song, sort, offset, limit]
    ),

  // 跨端同步
  pullSync: () => requestJson<{ snapshot: SyncSnapshot | null }>('/api/sync'),
  pushSync: (snapshot: SyncSnapshot) =>
    requestJson<{ ok: boolean; updatedAt: number }>('/api/sync', {
      method: 'PUT',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ snapshot }),
    }),
};
