// 鸿蒙元服务 Bridge 网络客户端：100% 对齐 server/bridge 真实路由与响应结构。

import { http } from '@kit.NetworkKit';
import { CommentBrief, PluginBrief, TrackItem } from '../models/MusicModels';

interface RawSongItem {
  id?: string;
  sourceId?: string;
  sourceName?: string;
  title?: string;
  artists?: string | Array<Record<string, string>>;
  artist?: string;
  album?: string | Record<string, string>;
  coverUrl?: string;
  durationMs?: number;
  quality?: string;
  url?: string;
}

interface RecommendResponse {
  tracks?: RawSongItem[];
}

interface SearchBucket {
  sourceId?: string;
  sourceName?: string;
  items?: RawSongItem[];
}

interface AggregateSearchResponse {
  results?: SearchBucket[];
}

interface RawPluginRecord {
  id?: string;
  mode?: string;
  active?: boolean;
  manifest?: Record<string, Object>;
}

interface PluginListResponse {
  plugins?: RawPluginRecord[];
}

interface PlaybackResolveResponse {
  audio?: Record<string, Object>;
}

interface LyricResolveResponse {
  lyrics?: Record<string, Object>;
}

interface CommentsResolveResponse {
  items?: Array<Record<string, Object>>;
}

interface SyncResponse {
  snapshot?: Record<string, Object>;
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

  private normalizeTrack(raw: RawSongItem, fallbackSource: string, fallbackName: string): TrackItem {
    let artistText = raw.artist ?? '未知歌手';
    if (typeof raw.artists === 'string' && raw.artists.length > 0) {
      artistText = raw.artists;
    } else if (Array.isArray(raw.artists)) {
      const names: string[] = [];
      for (let i = 0; i < raw.artists.length; i++) {
        const n = raw.artists[i]['name'];
        if (n) names.push(n);
      }
      if (names.length > 0) artistText = names.join(' / ');
    }
    let albumName = '';
    if (typeof raw.album === 'string') {
      albumName = raw.album;
    } else if (raw.album && raw.album['name']) {
      albumName = raw.album['name'];
    }
    return {
      id: raw.id ?? '',
      title: raw.title ?? '未命名曲目',
      artist: artistText,
      album: albumName,
      coverUrl: raw.coverUrl ?? '',
      duration: raw.durationMs ? Math.round(raw.durationMs / 1000) : 0,
      quality: raw.quality ?? 'high',
      pluginId: raw.sourceId ?? fallbackSource,
      sourceName: raw.sourceName ?? fallbackName,
      audioUrl: raw.url
    };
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
    const out: PluginBrief[] = [];
    for (let i = 0; i < items.length; i++) {
      const p = items[i];
      const id = p.id ?? '';
      if (!id) continue;
      const manifest = p.manifest ?? {};
      const nameVal = manifest['name'];
      const name = typeof nameVal === 'string' ? nameVal : id;
      const versionVal = manifest['version'];
      const version = typeof versionVal === 'string' ? versionVal : '1.0.0';
      const enabled = p.active !== false && p.mode !== 'disabled';
      if (enabled) {
        out.push({ id, name, version, enabled });
      }
    }
    return out;
  }

  public async fetchRecommend(pluginId: string = ''): Promise<TrackItem[]> {
    const q = pluginId ? `?pluginId=${encodeURIComponent(pluginId)}` : '';
    const res = await this.requestJson<RecommendResponse>(`/api/recommend${q}`);
    const rows = res.tracks ?? [];
    return rows.map((r: RawSongItem) => this.normalizeTrack(r, 'plugin', '插件推荐'));
  }

  public async searchTracks(keyword: string, pluginId: string = ''): Promise<TrackItem[]> {
    const payload: Record<string, Object> = {
      'keyword': keyword,
      'type': 'songs',
      'limit': 25,
      'offset': 0
    };
    if (pluginId) {
      payload['sourceIds'] = [pluginId];
    }
    const res = await this.requestJson<AggregateSearchResponse>('/api/aggregate/search', http.RequestMethod.POST, payload);
    const buckets = res.results ?? [];
    const merged: TrackItem[] = [];
    for (let i = 0; i < buckets.length; i++) {
      const b = buckets[i];
      const srcId = b.sourceId ?? 'plugin';
      const srcName = b.sourceName ?? srcId;
      const items = b.items ?? [];
      for (let j = 0; j < items.length; j++) {
        merged.push(this.normalizeTrack(items[j], srcId, srcName));
      }
    }
    return merged;
  }

  public async resolveTrackUrl(track: TrackItem): Promise<string> {
    if (track.audioUrl) return track.audioUrl;
    const songObj: Record<string, Object> = {
      'id': track.id,
      'sourceId': track.pluginId,
      'title': track.title,
      'artists': track.artist,
      'durationMs': track.duration * 1000
    };
    const payload: Record<string, Object> = {
      'song': songObj,
      'quality': 'lossless'
    };
    const res = await this.requestJson<PlaybackResolveResponse>('/api/playback/resolve', http.RequestMethod.POST, payload);
    const audio = res.audio ?? {};
    const proxiedVal = audio['proxiedUrl'];
    if (typeof proxiedVal === 'string' && proxiedVal.length > 0) {
      return proxiedVal.startsWith('http') ? proxiedVal : `${this.baseUrl}${proxiedVal}`;
    }
    const urlVal = audio['url'];
    return typeof urlVal === 'string' ? urlVal : '';
  }

  public async fetchLyrics(track: TrackItem): Promise<string[]> {
    const songObj: Record<string, Object> = {
      'id': track.id,
      'sourceId': track.pluginId,
      'title': track.title,
      'artists': track.artist,
      'durationMs': track.duration * 1000
    };
    const payload: Record<string, Object> = {
      'song': songObj,
      'allowCommunityFallback': true
    };
    const res = await this.requestJson<LyricResolveResponse>('/api/lyrics/resolve', http.RequestMethod.POST, payload);
    const lyr = res.lyrics ?? {};
    const mainObj = lyr['main'] as Record<string, Object> | undefined;
    const mainTxt = mainObj && typeof mainObj['text'] === 'string' ? mainObj['text'] as string : '';
    const lrcVal = mainTxt || (typeof lyr['lrc'] === 'string' ? lyr['lrc'] as string : '');
    const transVal = typeof lyr['translation'] === 'string' ? lyr['translation'] as string : '';
    return [lrcVal, transVal];
  }

  public async fetchComments(track: TrackItem): Promise<CommentBrief[]> {
    try {
      const songObj: Record<string, Object> = {
        'id': track.id,
        'sourceId': track.pluginId,
        'title': track.title,
        'artists': track.artist
      };
      const payload: Record<string, Object> = { 'song': songObj, 'limit': 20, 'offset': 0 };
      const res = await this.requestJson<CommentsResolveResponse>('/api/comments', http.RequestMethod.POST, payload);
      const items = res.items ?? [];
      const out: CommentBrief[] = [];
      for (let i = 0; i < items.length; i++) {
        const row = items[i];
        const user = row['user'] as Record<string, Object> | undefined;
        out.push({
          id: typeof row['id'] === 'string' ? row['id'] as string : `${i}`,
          nickname: user && typeof user['nickname'] === 'string' ? user['nickname'] as string : '听友',
          content: typeof row['content'] === 'string' ? row['content'] as string : '',
          likedCount: typeof row['likedCount'] === 'number' ? row['likedCount'] as number : 0
        });
      }
      return out;
    } catch (_err) {
      return [];
    }
  }

  public async pushSyncSnapshot(favorites: TrackItem[]): Promise<boolean> {
    try {
      const likedArr: Array<Record<string, Object>> = favorites.map((t: TrackItem) => {
        const obj: Record<string, Object> = {
          'id': t.id,
          'sourceId': t.pluginId,
          'title': t.title,
          'artists': t.artist,
          'durationMs': t.duration * 1000
        };
        return obj;
      });
      const prefs: Record<string, Object> = {
        'preferredQuality': 'lossless',
        'alwaysHighestQuality': false,
        'preferSpatialAudio': false,
        'autoMixEnabled': true,
        'crossfadeSeconds': 4,
        'lyricsShowTranslation': true,
        'lyricsShowRomanization': true,
        'lyricsFilterMetadata': false,
        'lyricsFontScale': 1,
        'themeMode': 'dark',
        'volume': 0.85
      };
      const snapshot: Record<string, Object> = {
        'version': 1,
        'updatedAt': Date.now(),
        'deviceId': 'harmonyos-atomic',
        'likedSongs': likedArr,
        'playlists': [],
        'history': [],
        'preferences': prefs,
        'pluginSources': []
      };
      const body: Record<string, Object> = { 'snapshot': snapshot };
      await this.requestJson<Object>('/api/sync', http.RequestMethod.PUT, body);
      return true;
    } catch (_err) {
      return false;
    }
  }

  public async pullSyncLikedSongs(): Promise<TrackItem[]> {
    try {
      const res = await this.requestJson<SyncResponse>('/api/sync');
      const snap = res.snapshot;
      if (!snap) return [];
      const arr = snap['likedSongs'] as RawSongItem[] | undefined;
      if (!arr) return [];
      return arr.map((r: RawSongItem) => this.normalizeTrack(r, 'sync', '跨端同步'));
    } catch (_err) {
      return [];
    }
  }

  public async getBootstrap(): Promise<Record<string, Object>> {
    try {
      return await this.requestJson<Record<string, Object>>('/api/bootstrap');
    } catch (_err) {
      return { 'configured': false, 'availablePlatforms': [] };
    }
  }

  public async getPluginUpdateStatus(): Promise<Record<string, Object>> {
    try {
      return await this.requestJson<Record<string, Object>>('/api/plugins/update-status');
    } catch (_err) {
      return { 'state': 'idle', 'blocking': false, 'message': '' };
    }
  }

  public async triggerForcePluginUpdate(): Promise<Record<string, Object>> {
    const payload: Record<string, Object> = { 'refresh': true };
    return this.requestJson<Record<string, Object>>('/api/plugins/force-update', http.RequestMethod.POST, payload);
  }

  public async connectBootstrapPlatforms(ids: string[]): Promise<Record<string, Object>> {
    const payload: Record<string, Object> = { 'ids': ids };
    return this.requestJson<Record<string, Object>>('/api/bootstrap/connect', http.RequestMethod.POST, payload);
  }

  public async getAuthSummary(): Promise<Array<Record<string, Object>>> {
    try {
      const res = await this.requestJson<Record<string, Object>>('/api/auth/summary');
      const list = res['platforms'] as Array<Record<string, Object>> | undefined;
      return list ?? [];
    } catch (_err) {
      return [];
    }
  }

  public async createQrLogin(sourceId: string, channel: string = ''): Promise<Record<string, Object>> {
    const payload: Record<string, Object> = channel ? { 'channel': channel } : {};
    return this.requestJson<Record<string, Object>>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/qr/create`,
      http.RequestMethod.POST,
      payload
    );
  }

  public async pollQrLogin(sourceId: string, key: string): Promise<Record<string, Object>> {
    const payload: Record<string, Object> = { 'key': key };
    return this.requestJson<Record<string, Object>>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/qr/poll`,
      http.RequestMethod.POST,
      payload
    );
  }

  public async cookieLogin(sourceId: string, cookie: string): Promise<Record<string, Object>> {
    const payload: Record<string, Object> = { 'cookie': cookie };
    return this.requestJson<Record<string, Object>>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/cookie`,
      http.RequestMethod.POST,
      payload
    );
  }

  public async logoutAuth(sourceId: string): Promise<void> {
    const payload: Record<string, Object> = {};
    await this.requestJson<Record<string, Object>>(
      `/api/sources/${encodeURIComponent(sourceId)}/auth/logout`,
      http.RequestMethod.POST,
      payload
    );
  }

  public async fetchSourceLibraryLiked(sourceId: string): Promise<TrackItem[]> {
    try {
      const res = await this.requestJson<Record<string, Object>>(
        `/api/sources/${encodeURIComponent(sourceId)}/library`
      );
      const arr = res['likedSongs'] as RawSongItem[] | undefined;
      return (arr ?? []).map((r: RawSongItem) => this.normalizeTrack(r, sourceId, '账号同步'));
    } catch (_err) {
      return [];
    }
  }
}

export const bridgeService = new BridgeService();
