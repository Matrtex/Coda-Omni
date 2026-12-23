// Bridge 平台账号登录（扫码、短信、Cookie）与云端资料库拉取接口封装。

import type { Album, Artist, Playlist, Song } from '@coda-omni/core';
import { type ActiveSourceSummary, postJson, requestJson } from './http';

export interface QrChannelInfo {
  id: string;
  name?: string;
  label?: string;
  prompt?: string;
}

export interface SourceAuthProfile {
  userId?: string;
  nickname?: string;
  avatarUrl?: string;
  vipType?: number;
  isVip?: boolean;
}

export interface SourceAuthMembership {
  isVip?: boolean;
  label?: string;
  expiresAt?: number;
}

export interface SourceAuthState {
  sourceId: string;
  pluginId?: string;
  builtIn?: boolean;
  enabled?: boolean;
  brandColor?: string;
  description?: string;
  iconUrl?: string | null;
  supported: boolean;
  loggedIn: boolean;
  qr: boolean;
  sms: boolean;
  password?: boolean;
  localQuick?: boolean;
  cookie: boolean;
  webLogin?: boolean;
  webLoginAuthorizeUrl?: string | null;
  webLoginUrl?: string | null;
  webLoginTitle?: string | null;
  webLoginHint?: string | null;
  webLoginExtractScript?: string | null;
  webLoginTokenLabel?: string | null;
  loginButtonLabel?: string | null;
  qrChannels: QrChannelInfo[];
  hasLibrary: boolean;
  hasLogout: boolean;
  profile: SourceAuthProfile | null;
  membership: SourceAuthMembership | null;
  updatedAt?: number | null;
}

export interface PlatformAuthSummaryItem {
  source: ActiveSourceSummary;
  auth: SourceAuthState;
}

export interface QrCreateResult {
  key: string;
  url?: string | null;
  imageBase64?: string | null;
  imageDataUrl?: string | null;
  qrSvg?: string | null;
  prompt?: string | null;
}

export interface QrPollResult {
  status: 'waiting' | 'scanned' | 'expired' | 'confirmed' | 'error' | string;
  nickname?: string | null;
  message?: string | null;
  profile?: SourceAuthProfile | null;
  membership?: SourceAuthMembership | null;
}

export interface SourceLibraryPayload {
  sourceId: string;
  playlists: Playlist[];
  likedSongs: Song[];
  albums: Album[];
  artists: Artist[];
  recentSongs: Song[];
}

export interface NetworkProxyConfig {
  mode: 'system' | 'custom' | 'direct';
  protocol: 'http' | 'https' | 'socks5';
  host: string;
  port: number;
  username?: string;
  password?: string;
  scope: 'overseas' | 'global';
}

export interface NetworkProxyStatus {
  ok: boolean;
  config: NetworkProxyConfig;
  detectedSystemProxy: string;
  effectiveProxy: string;
  active: boolean;
}

export interface ProxyProbeItem {
  name: string;
  ok: boolean;
  status?: number;
  latencyMs?: number;
  message?: string;
}

export interface LocalQqAccountInfo {
  uin: string;
  nickname: string;
  avatarUrl: string;
}

export interface LocalQqDetectResult {
  supported: boolean;
  protocolAvailable: boolean;
  sessionToken?: string;
  hint?: string;
  accounts: LocalQqAccountInfo[];
}

export const authApi = {
  getAuthSummary: () => requestJson<{ platforms: PlatformAuthSummaryItem[] }>('/api/auth/summary'),
  getAuthState: (sourceId: string, signal?: AbortSignal) =>
    requestJson<SourceAuthState>(`/api/sources/${encodeURIComponent(sourceId)}/auth/state`, { signal }),
  createQrLogin: (sourceId: string, channel?: string) =>
    postJson<QrCreateResult>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/qr/create`,
      channel ? { channel } : {}
    ),
  pollQrLogin: (sourceId: string, key: string) =>
    postJson<QrPollResult>(`/api/sources/${encodeURIComponent(sourceId)}/auth/qr/poll`, { key }),
  cancelQrLogin: (sourceId: string, key: string) =>
    postJson<{ ok: boolean }>(`/api/sources/${encodeURIComponent(sourceId)}/auth/qr/cancel`, { key }),
  sendSmsCode: (sourceId: string, phone: string, countryCode = '86') =>
    postJson<{ ok: boolean }>(`/api/sources/${encodeURIComponent(sourceId)}/auth/sms/send`, { phone, countryCode }),
  smsLogin: (sourceId: string, phone: string, code: string, countryCode = '86') =>
    postJson<{ ok: boolean; loggedIn: boolean; profile?: SourceAuthProfile | null }>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/sms/login`,
      { phone, code, countryCode }
    ),
  passwordLogin: (sourceId: string, phone: string, password: string, countryCode = '86') =>
    postJson<{ ok: boolean; loggedIn: boolean; profile?: SourceAuthProfile | null }>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/password`,
      { phone, password, countryCode }
    ),
  detectLocalAccounts: (sourceId: string) =>
    requestJson<LocalQqDetectResult>(`/api/sources/${encodeURIComponent(sourceId)}/auth/local-accounts`),
  localQuickLogin: (sourceId: string, uin: string, sessionToken: string) =>
    postJson<{ ok: boolean; loggedIn: boolean; profile?: SourceAuthProfile | null }>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/local-quick`,
      { uin, sessionToken }
    ),
  getNetworkProxy: () => requestJson<NetworkProxyStatus>('/api/network/proxy'),
  saveNetworkProxy: (cfg: Partial<NetworkProxyConfig>) =>
    postJson<NetworkProxyStatus>('/api/network/proxy', cfg, 'PUT'),
  testNetworkProxy: (cfg?: Partial<NetworkProxyConfig>) =>
    postJson<{ ok: boolean; effectiveProxy: string; probes: ProxyProbeItem[] }>('/api/network/proxy/test', cfg ?? {}),
  cookieLogin: (sourceId: string, cookie: string, methodId?: string, signal?: AbortSignal) =>
    postJson<{ ok: boolean; loggedIn: boolean; profile?: SourceAuthProfile | null }>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/cookie`,
      { cookie, methodId },
      'POST',
      signal
    ),
  logoutAuth: (sourceId: string) =>
    requestJson<{ ok: boolean; loggedIn: boolean }>(`/api/sources/${encodeURIComponent(sourceId)}/auth/logout`, {
      method: 'POST',
    }),
  togglePlatform: (sourceId: string, enabled: boolean) =>
    postJson<{ ok: boolean; enabled: boolean }>(`/api/platforms/${encodeURIComponent(sourceId)}/toggle`, { enabled }, 'PATCH'),
  fetchSourceLibrary: (sourceId: string) =>
    requestJson<SourceLibraryPayload>(`/api/sources/${encodeURIComponent(sourceId)}/library`),
};
