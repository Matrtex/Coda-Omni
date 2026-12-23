// Bridge HTTP 基础请求与防盗链流媒体代理地址构建工具。

import type { PluginEnableMode } from '@coda-omni/core';

export interface ActiveSourceSummary {
  id: string;
  pluginId: string;
  name: string;
  shortName: string;
  mode: PluginEnableMode;
  capabilities: string[];
  palette?: [string, string, string, string];
  glyph?: string;
  iconUrl?: string;
  brandColor?: string;
  order?: number;
}

export interface BridgeHealth {
  ok: boolean;
  name: string;
  version: string;
  pluginCount: number;
  sourceCount: number;
  lxSourceCount: number;
}

export async function requestJson<T>(url: string, init?: RequestInit): Promise<T> {
  const res = await fetch(url, init);
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    throw new Error((data as { error?: string }).error || `请求失败 (${res.status})`);
  }
  return data as T;
}

export function postJson<T>(
  url: string,
  body?: unknown,
  method: 'POST' | 'PUT' | 'PATCH' | 'DELETE' = 'POST',
  signal?: AbortSignal
): Promise<T> {
  return requestJson<T>(url, {
    method,
    signal,
    headers: { 'content-type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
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
