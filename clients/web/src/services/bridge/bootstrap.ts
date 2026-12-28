// Bridge 去中心化社区插件自动发现、免责确认与按需下载接口封装。

import { postJson, requestJson } from './http';

export interface BootstrapPlatformItem {
  id: string;
  name: string;
  shortName?: string;
  version: string;
  installedVersion?: string;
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
  discoveryMode?: 'community' | 'custom';
  discoveryTopic?: string;
  repoUrl?: string | null;
  catalogName?: string | null;
  disclaimerAccepted?: boolean;
  connectedCount: number;
  availablePlatforms: BootstrapPlatformItem[];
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
};
