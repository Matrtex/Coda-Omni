// 鸿蒙元服务 Bridge 网络客户端：基于 @kit.NetworkKit 原生 http 协议直连自托管网关。

import { http } from '@kit.NetworkKit';
import { PluginBrief, TrackItem } from '../models/MusicModels';

interface RecommendResponse {
  tracks?: TrackItem[];
  songs?: TrackItem[];
  items?: TrackItem[];
}

interface PluginListResponse {
  plugins?: PluginBrief[];
}

interface TrackUrlResponse {
  url?: string;
}

interface LyricResponse {
  lrc?: string;
  lyric?: string;
  raw?: string;
}

export class BridgeService {
  private baseUrl: string = 'http://127.0.0.1:4318';

  public getBaseUrl(): string {
    return this.baseUrl;
  }

  public setBaseUrl(rawUrl: string): string {
    const trimmed = rawUrl.trim();
    this.baseUrl = trimmed ? trimmed.replace(/\/+$/, '') : 'http://127.0.0.1:4318';
    return this.baseUrl;
  }

  private async requestJson<T>(
    path: string,
    method: http.RequestMethod = http.RequestMethod.GET,
    body?: Object
  ): Promise<T> {
    const client = http.createHttp();
    try {
      const res = await client.request(`${this.baseUrl}${path}`, {
        method,
        header: { 'Content-Type': 'application/json' },
        extraData: body ? JSON.stringify(body) : undefined,
        expectDataType: http.HttpDataType.OBJECT,
        connectTimeout: 8000,
        readTimeout: 12000
      });
      if (res.responseCode >= 200 && res.responseCode < 300) {
        return res.result as T;
      }
      throw new Error(`Bridge HTTP ${res.responseCode}`);
    } finally {
      client.destroy();
    }
  }

  public async checkHealth(): Promise<boolean> {
    try {
      await this.requestJson<Object>('/api/health');
      return true;
    } catch (_err) {
      return false;
    }
  }

  public async listPlugins(): Promise<PluginBrief[]> {
    const res = await this.requestJson<PluginListResponse>('/api/plugins');
    const items = res.plugins ?? [];
    return items.filter((p: PluginBrief) => p.enabled !== false);
  }

  public async fetchRecommend(pluginId: string = ''): Promise<TrackItem[]> {
    const q = pluginId ? `?pluginId=${encodeURIComponent(pluginId)}` : '';
    const res = await this.requestJson<RecommendResponse>(`/api/recommend${q}`);
    return res.tracks ?? res.songs ?? res.items ?? [];
  }

  public async searchTracks(keyword: string, pluginId: string = ''): Promise<TrackItem[]> {
    const q = `?keyword=${encodeURIComponent(keyword)}&type=song&pluginId=${encodeURIComponent(pluginId)}&page=1&limit=30`;
    const res = await this.requestJson<RecommendResponse>(`/api/search${q}`);
    return res.tracks ?? res.songs ?? res.items ?? [];
  }

  public async resolveTrackUrl(track: TrackItem): Promise<string> {
    if (track.audioUrl) return track.audioUrl;
    const payload: Record<string, Object> = {
      'pluginId': track.pluginId,
      'trackId': track.id,
      'quality': 'high',
      'track': track
    };
    const res = await this.requestJson<TrackUrlResponse>('/api/track/url', http.RequestMethod.POST, payload);
    return res.url ?? '';
  }

  public async fetchLyrics(track: TrackItem): Promise<string> {
    const q = `?pluginId=${encodeURIComponent(track.pluginId)}&trackId=${encodeURIComponent(track.id)}&title=${encodeURIComponent(track.title)}&artist=${encodeURIComponent(track.artist)}`;
    const res = await this.requestJson<LyricResponse>(`/api/lyrics${q}`);
    return res.lrc ?? res.lyric ?? res.raw ?? '';
  }
}

export const bridgeService = new BridgeService();
