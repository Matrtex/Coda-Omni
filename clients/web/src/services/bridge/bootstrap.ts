// Bridge 去中心化社区插件自动发现、强制更新状态订阅、免责确认与按需下载接口封装。

import type { PluginForceUpdateStatus } from '@coda-omni/core';
import { postJson, requestJson } from './http';

export type { PluginForceUpdateStatus };

export interface BootstrapPlatformItem {
  id: string;
  name: string;
  shortName?: string;
  version: string;
  installedVersion?: string;
  minVersion?: string;
  required?: boolean;
  forceUpdate?: boolean;
  belowMinVersion?: boolean;
  updateMessage?: string;
  description?: string;
  brandColor?: string;
  glyph?: string;
  iconUrl?: string;
  authBadges?: string[];
  url: string;
  fallbackUrl?: string;
  sha256?: string;
  installed: boolean;
  updateAvailable?: boolean;
  enabled?: boolean;
}

export interface BootstrapPayload {
  configured: boolean;
  stale?: boolean;
  discoveryMode?: 'community' | 'custom';
  discoveryTopic?: string;
  repoUrl?: string | null;
  catalogName?: string | null;
  disclaimerAccepted?: boolean;
  connectedCount: number;
  availablePlatforms: BootstrapPlatformItem[];
  pluginUpdateStatus?: PluginForceUpdateStatus;
  error?: string;
  errorCode?: string;
}

export const bootstrapApi = {
  getBootstrap: (refresh = false) =>
    requestJson<BootstrapPayload>(refresh ? '/api/bootstrap?refresh=1' : '/api/bootstrap'),
  setBootstrapConfig: (repoUrl: string, reset = false) =>
    postJson<BootstrapPayload>('/api/bootstrap/config', { repoUrl, reset }),
  acceptDisclaimer: () =>
    postJson<{ ok: boolean; disclaimerAccepted: boolean }>('/api/bootstrap/disclaimer', { accepted: true }),
  connectBootstrapPlatforms: (ids: string[], repoUrl?: string, force = false, acceptDisclaimer = false) =>
    postJson<{ ok: boolean; installed: string[]; connectedCount: number; failed?: Array<{ id: string; error: string }> }>(
      '/api/bootstrap/connect',
      {
        ids,
        repoUrl,
        force,
        acceptDisclaimer,
      }
    ),
  getPluginUpdateStatus: () => requestJson<PluginForceUpdateStatus>('/api/plugins/update-status'),
  triggerForcePluginUpdate: (ids?: string[], refresh = true) =>
    postJson<PluginForceUpdateStatus>('/api/plugins/force-update', { ids: ids ?? [], refresh }),
  subscribePluginUpdateEvents: (onStatus: (status: PluginForceUpdateStatus) => void): (() => void) => {
    if (typeof EventSource === 'undefined') {
      return () => {};
    }
    const es = new EventSource('/api/plugins/update-events');
    const handler = (event: MessageEvent) => {
      try {
        const parsed = JSON.parse(String(event.data || '{}')) as PluginForceUpdateStatus;
        if (parsed && typeof parsed.state === 'string') {
          onStatus(parsed);
        }
      } catch {
        // 忽略非法推送帧
      }
    };
    es.addEventListener('plugin-update', handler as EventListener);
    return () => {
      es.removeEventListener('plugin-update', handler as EventListener);
      es.close();
    };
  },
};
