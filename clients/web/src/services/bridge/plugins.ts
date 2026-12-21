// Bridge 插件管理、插件源、洛雪脚本与音源能力调用接口封装。

import type {
  CustomLxSourceRecord,
  InstalledPluginRecord,
  PluginEnableMode,
  PluginLogEntry,
  PluginRepoFeed,
} from '@coda-omni/core';
import { type ActiveSourceSummary, postJson, requestJson } from './http';

export const pluginsApi = {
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
    postJson<{ plugin: InstalledPluginRecord }>('/api/plugins/install-url', { url, sha256 }),
  installPluginDir: (directory: string) =>
    postJson<{ plugin: InstalledPluginRecord }>('/api/plugins/install-dir', { directory }),
  setPluginMode: (id: string, mode: PluginEnableMode) =>
    postJson<{ plugin: InstalledPluginRecord }>(`/api/plugins/${encodeURIComponent(id)}/mode`, { mode }, 'PATCH'),
  uninstallPlugin: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/plugins/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  listPluginRepos: () => requestJson<{ repos: string[] }>('/api/plugin-repos'),
  addPluginRepo: (url: string) => postJson<{ repos: string[] }>('/api/plugin-repos', { url }),
  removePluginRepo: (url: string) => postJson<{ repos: string[] }>('/api/plugin-repos', { url }, 'DELETE'),
  fetchPluginRepo: (url: string) =>
    requestJson<{ feed: PluginRepoFeed }>(`/api/plugin-repos/fetch?url=${encodeURIComponent(url)}`),

  listLxSources: () => requestJson<{ sources: CustomLxSourceRecord[] }>('/api/lx-sources'),
  installLxSource: (code: string, filename?: string) =>
    postJson<{ source: CustomLxSourceRecord }>('/api/lx-sources', { code, filename }),
  toggleLxSource: (id: string, enabled: boolean) =>
    postJson<{ source: CustomLxSourceRecord }>(`/api/lx-sources/${encodeURIComponent(id)}`, { enabled }, 'PATCH'),
  removeLxSource: (id: string) =>
    requestJson<{ ok: boolean }>(`/api/lx-sources/${encodeURIComponent(id)}`, { method: 'DELETE' }),

  getLogs: (pluginId?: string) =>
    requestJson<{ logs: PluginLogEntry[] }>(
      pluginId ? `/api/logs?pluginId=${encodeURIComponent(pluginId)}` : '/api/logs'
    ),
  listSources: () => requestJson<{ sources: ActiveSourceSummary[] }>('/api/sources'),

  invokeSource: <T = unknown>(sourceId: string, capability: string, method: string, args: unknown[] = []) =>
    postJson<{ result: T }>(`/api/sources/${encodeURIComponent(sourceId)}/invoke`, {
      capability,
      method,
      args,
    }).then((r) => r.result),
};
