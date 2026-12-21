// Bridge 云端音乐平台目录引导接口封装。

import { postJson, requestJson } from './http';

export interface BootstrapPlatformItem {
  id: string;
  name: string;
  version: string;
  description?: string;
  url: string;
  sha256?: string;
  installed: boolean;
}

export interface BootstrapPayload {
  configured: boolean;
  repoUrl?: string | null;
  catalogName?: string | null;
  connectedCount: number;
  availablePlatforms: BootstrapPlatformItem[];
  error?: string;
}

export const bootstrapApi = {
  getBootstrap: () => requestJson<BootstrapPayload>('/api/bootstrap'),
  setBootstrapConfig: (repoUrl: string) => postJson<BootstrapPayload>('/api/bootstrap/config', { repoUrl }),
  connectBootstrapPlatforms: (ids: string[], repoUrl?: string) =>
    postJson<{ ok: boolean; installed: string[]; connectedCount: number }>('/api/bootstrap/connect', {
      ids,
      repoUrl,
    }),
};
