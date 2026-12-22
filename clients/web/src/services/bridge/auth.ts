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
  supported: boolean;
  loggedIn: boolean;
  qr: boolean;
  sms: boolean;
  cookie: boolean;
  webLogin?: boolean;
  webLoginUrl?: string | null;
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

export const authApi = {
  getAuthSummary: () => requestJson<{ platforms: PlatformAuthSummaryItem[] }>('/api/auth/summary'),
  getAuthState: (sourceId: string) =>
    requestJson<SourceAuthState>(`/api/sources/${encodeURIComponent(sourceId)}/auth/state`),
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
  cookieLogin: (sourceId: string, cookie: string, methodId?: string) =>
    postJson<{ ok: boolean; loggedIn: boolean; profile?: SourceAuthProfile | null }>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/cookie`,
      { cookie, methodId }
    ),
  logoutAuth: (sourceId: string) =>
    requestJson<{ ok: boolean; loggedIn: boolean }>(`/api/sources/${encodeURIComponent(sourceId)}/auth/logout`, {
      method: 'POST',
    }),
  fetchSourceLibrary: (sourceId: string) =>
    requestJson<SourceLibraryPayload>(`/api/sources/${encodeURIComponent(sourceId)}/library`),
};
