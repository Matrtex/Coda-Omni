// Bridge 媒体聚合与解析路由：推荐、搜索、音源换源解析、歌词（含 LRCLIB 回退）、评论与详情。

import type http from 'node:http';
import type { URL } from 'node:url';
import type {
  AudioSource,
  LyricsPayload,
  PlaybackUnavailableReason,
  Quality,
  Song,
  SourceProfile,
  TrackQualityOption,
} from '@coda-omni/core';
import { formatArtists, QUALITY_ORDER } from '@coda-omni/core';
import type { LxCustomSourceManager } from '../lx/lxRuntime.js';
import type { PluginHostManager } from '../runtime/pluginHost.js';
import { readJson, sendJson } from '../http/requestUtils.js';

function getProfileQualities(profile?: SourceProfile): TrackQualityOption[] {
  if (!profile?.qualities?.length) return [];
  return profile.qualities.map((q) => ({
    ...q,
    available: true,
    selectable: q.selectable ?? true,
  }));
}

function classifyUnavailableError(
  raw: unknown,
  sourceName: string
): { reason: PlaybackUnavailableReason; message: string } {
  const text = raw instanceof Error ? raw.message : String(raw || '');
  const low = text.toLowerCase();
  const prefix = sourceName || '当前平台';
  if (low.includes('drm_protected') || low.includes('drm') || low.includes('加密')) {
    return { reason: 'drm_protected', message: `${prefix} 该曲目受平台 DRM 加密保护，暂无法播放` };
  }
  if (low.includes('vip_required') || low.includes('vip') || low.includes('会员') || low.includes('付费')) {
    return { reason: 'vip_required', message: `${prefix} 该曲目需要平台会员或购买数字专辑，暂无法播放` };
  }
  if (low.includes('copyright') || low.includes('版权') || low.includes('下架')) {
    return { reason: 'copyright_restricted', message: `${prefix} 该曲目受版权限制或已下架，暂无法播放` };
  }
  if (low.includes('login_required') || low.includes('未登录')) {
    return { reason: 'login_required', message: `${prefix} 需要登录账号后才可播放该曲目` };
  }
  if (low.includes('quality_unsupported')) {
    return { reason: 'quality_unsupported', message: `${prefix} 当前曲目不支持所选音质` };
  }
  return { reason: 'unavailable', message: text.trim() || `${prefix} 暂无法提供该曲目的可播放音频流` };
}

/** 从公开免鉴权的 LRCLIB 社区歌词库回退检索歌词 */
async function fetchCommunityLyrics(song: Song): Promise<LyricsPayload | null> {
  try {
    const params = new URLSearchParams({
      track_name: song.title,
      artist_name: formatArtists(song.artists).split('/')[0]?.trim() || '',
    });
    if (song.durationMs) params.set('duration', String(Math.round(song.durationMs / 1000)));
    const res = await fetch(`https://lrclib.net/api/get?${params.toString()}`, {
      headers: { 'user-agent': 'Coda-Omni/0.1 (Noncommercial)' },
      signal: AbortSignal.timeout(8000),
    });
    if (!res.ok) return null;
    const data = (await res.json()) as {
      instrumental?: boolean;
      syncedLyrics?: string;
      plainLyrics?: string;
    };
    if (data.instrumental) return { instrumental: true, provider: 'LRCLIB' };
    if (data.syncedLyrics) return { lrc: data.syncedLyrics, provider: 'LRCLIB' };
    if (data.plainLyrics) return { lrc: data.plainLyrics, provider: 'LRCLIB' };
    return null;
  } catch {
    return null;
  }
}

async function handleRecommendAggregation(
  pluginManager: PluginHostManager,
  filterPluginId: string
): Promise<{
  tracks: Record<string, unknown>[];
  playlists: Record<string, unknown>[];
  albums: Record<string, unknown>[];
}> {
  const targetSources = pluginManager
    .listSources()
    .filter(
      (s) =>
        s.mode === 'enabled' &&
        (s.capabilities.includes('recommendations@1') || s.capabilities.includes('recommend@1'))
    )
    .filter((s) => !filterPluginId || filterPluginId === 'aggregate' || s.id === filterPluginId || s.pluginId === filterPluginId);

  const trackBuckets: Record<string, unknown>[][] = [];
  const playlistBuckets: Record<string, unknown>[][] = [];
  const albumBuckets: Record<string, unknown>[][] = [];
  const personalPlaylists: Record<string, unknown>[] = [];

  for (const src of targetSources) {
    try {
      const cap = src.capabilities.includes('recommendations@1') ? 'recommendations@1' : 'recommend@1';
      let payload: {
        songs?: Record<string, unknown>[];
        tracks?: Record<string, unknown>[];
        playlists?: Record<string, unknown>[];
        albums?: Record<string, unknown>[];
      } = {};
      if (cap === 'recommendations@1') {
        try {
          payload = (await pluginManager.invokeCapability(
            src.id,
            'recommendations@1',
            'getRecommendations',
            []
          )) as typeof payload;
        } catch {
          const songs = (await pluginManager
            .invokeCapability(src.id, 'recommendations@1', 'getRecommendedSongs', [])
            .catch(() => [])) as Record<string, unknown>[];
          const pls = (await pluginManager
            .invokeCapability(src.id, 'recommendations@1', 'getRecommendedPlaylists', [])
            .catch(() => [])) as Record<string, unknown>[];
          payload = { songs, playlists: pls };
        }
      } else {
        payload = (await pluginManager.invokeCapability(src.id, 'recommend@1', 'getHome', [])) as typeof payload;
      }
      const sTracks = (payload?.songs ?? payload?.tracks ?? []).map((s) => ({ ...s, sourceId: src.id, sourceName: src.name }));
      if (sTracks.length > 0) trackBuckets.push(sTracks);
      const sPublicPls: Record<string, unknown>[] = [];
      for (const p of payload?.playlists ?? []) {
        const tagged = { ...p, sourceId: src.id, sourceName: src.name };
        if (p.isPersonalized) personalPlaylists.push(tagged);
        else sPublicPls.push(tagged);
      }
      if (sPublicPls.length > 0) playlistBuckets.push(sPublicPls);
      const sAlbums = (payload?.albums ?? []).map((a) => ({ ...a, sourceId: src.id, sourceName: src.name }));
      if (sAlbums.length > 0) albumBuckets.push(sAlbums);
    } catch {
      // 单个插件推荐失败不影响其余音源返回
    }
  }
  const interleave = (buckets: Record<string, unknown>[][]): Record<string, unknown>[] => {
    const maxLen = buckets.reduce((m, b) => Math.max(m, b.length), 0);
    const merged: Record<string, unknown>[] = [];
    for (let i = 0; i < maxLen; i += 1) {
      for (const b of buckets) {
        if (i < b.length) merged.push(b[i]!);
      }
    }
    return merged;
  };
  return {
    tracks: interleave(trackBuckets),
    playlists: [...personalPlaylists, ...interleave(playlistBuckets)],
    albums: interleave(albumBuckets),
  };
}

async function handleCommentsResolve(
  pluginManager: PluginHostManager,
  song: Song,
  sort = 'hot',
  limit = 20,
  offset = 0
): Promise<{ items: Record<string, unknown>[]; total?: number; hasMore?: boolean }> {
  const rt = pluginManager.getSourceRuntime(song.sourceId);
  if (!rt) return { items: [], total: 0, hasMore: false };

  let page:
    | {
        items?: Record<string, unknown>[];
        comments?: Record<string, unknown>[];
        hotComments?: Record<string, unknown>[];
        total?: number;
        hasMore?: boolean;
      }
    | undefined;
  if (rt.capabilities['coda.comments@1']) {
    page = (await pluginManager.invokeCapability(song.sourceId, 'coda.comments@1', 'getComments', [
      song,
      sort,
      offset,
      limit,
    ])) as typeof page;
  } else if (rt.capabilities['comments@1']) {
    page = (await pluginManager.invokeCapability(song.sourceId, 'comments@1', 'getSongComments', [
      song,
      limit,
      offset,
    ])) as typeof page;
  } else {
    return { items: [], total: 0, hasMore: false };
  }

  return {
    items: page?.items ?? page?.comments ?? page?.hotComments ?? [],
    total: page?.total,
    hasMore: page?.hasMore,
  };
}

async function handleDetailResolve(
  pluginManager: PluginHostManager,
  sourceId: string,
  kind: 'playlist' | 'album' | 'artist',
  id: string
): Promise<unknown> {
  const capMap = {
    playlist: { cap: 'playlist@1', method: 'getPlaylistDetail' },
    album: { cap: 'album@1', method: 'getAlbumDetail' },
    artist: { cap: 'artist@1', method: 'getArtistDetail' },
  } as const;
  const spec = capMap[kind];
  const rt = pluginManager.getSourceRuntime(sourceId);
  if (!rt) return null;
  if (rt.capabilities['catalog@1']) {
    return pluginManager.invokeCapability(sourceId, 'catalog@1', spec.method, [{ id, sourceId }]);
  }
  if (rt.capabilities[spec.cap]) {
    return pluginManager.invokeCapability(sourceId, spec.cap, spec.method, [id]);
  }
  return null;
}

export async function tryHandleMediaRoutes(
  method: string,
  pathname: string,
  url: URL,
  req: http.IncomingMessage,
  res: http.ServerResponse,
  pluginManager: PluginHostManager,
  lxManager: LxCustomSourceManager
): Promise<boolean> {
  if (method === 'GET' && pathname === '/api/recommend') {
    const filterPlugin = url.searchParams.get('pluginId') || '';
    const payload = await handleRecommendAggregation(pluginManager, filterPlugin);
    sendJson(res, 200, payload);
    return true;
  }

  if (method === 'POST' && pathname === '/api/comments') {
    const body = await readJson<{ song: Song; sort?: string; limit?: number; offset?: number }>(req);
    const page = await handleCommentsResolve(
      pluginManager,
      body.song,
      body.sort ?? 'hot',
      body.limit ?? 20,
      body.offset ?? 0
    );
    sendJson(res, 200, page);
    return true;
  }

  if (method === 'POST' && pathname === '/api/detail') {
    const body = await readJson<{ sourceId: string; kind: 'playlist' | 'album' | 'artist'; id: string }>(req);
    const detail = await handleDetailResolve(pluginManager, body.sourceId, body.kind, body.id);
    sendJson(res, 200, { detail });
    return true;
  }

  if (method === 'POST' && pathname === '/api/aggregate/search') {
    const body = await readJson<{
      keyword: string;
      type?: 'songs' | 'albums' | 'artists' | 'playlists';
      sourceIds?: string[];
      limit?: number;
      offset?: number;
    }>(req);

    const searchType = body.type ?? 'songs';
    const methodMap = {
      songs: 'searchSongs',
      albums: 'searchAlbums',
      artists: 'searchArtists',
      playlists: 'searchPlaylists',
    } as const;
    const limit = body.limit ?? 20;
    const offset = body.offset ?? 0;

    const targetSources = pluginManager
      .listSources()
      .filter((s) => s.mode === 'enabled' && s.capabilities.includes('search@1'))
      .filter((s) => !body.sourceIds || body.sourceIds.length === 0 || body.sourceIds.includes(s.id));

    const results = await Promise.all(
      targetSources.map(async (src) => {
        try {
          const page = (await pluginManager.invokeCapability(
            src.id,
            'search@1',
            methodMap[searchType],
            [body.keyword, limit, offset]
          )) as { items?: Record<string, unknown>[]; total?: number; hasMore?: boolean };

          const items = (page?.items ?? []).map((item) => ({ ...item, sourceId: src.id }));
          return { sourceId: src.id, sourceName: src.name, items, total: page?.total, hasMore: page?.hasMore };
        } catch (err) {
          return {
            sourceId: src.id,
            sourceName: src.name,
            items: [],
            error: err instanceof Error ? err.message : String(err),
          };
        }
      })
    );

    sendJson(res, 200, { results });
    return true;
  }

  if (method === 'POST' && pathname === '/api/playback/qualities') {
    const body = await readJson<{ song: Song }>(req);
    const song = body.song;
    const rt = pluginManager.getSourceRuntime(song.sourceId);
    if (!rt) {
      sendJson(res, 200, {
        sourceId: song.sourceId,
        sourceName: song.sourceId,
        supportsQualitySwitch: false,
        qualities: [],
      });
      return true;
    }
    let qualities: TrackQualityOption[] = [];
    if (rt.capabilities['playback.audio@1']?.getTrackQualities) {
      try {
        const raw = (await pluginManager.invokeCapability(
          song.sourceId,
          'playback.audio@1',
          'getTrackQualities',
          [song],
          3000
        )) as TrackQualityOption[];
        if (Array.isArray(raw)) {
          qualities = raw.map((q) => ({
            ...q,
            available: q.available ?? true,
            selectable: q.selectable ?? true,
          }));
        }
      } catch {
        // 回退至平台静态 profile
      }
    }
    if (qualities.length === 0) qualities = getProfileQualities(rt.profile);
    if (qualities.length === 0) {
      qualities = [
        { id: 'lossless', label: '无损音质', detail: 'FLAC', badge: 'FLAC', available: true, selectable: true },
        { id: 'exhigh', label: '极高音质', detail: '320 kbps', badge: '320k', available: true, selectable: true },
        { id: 'higher', label: '较高音质', detail: '192 kbps', badge: '192k', available: true, selectable: true },
        { id: 'standard', label: '标准音质', detail: '128 kbps', badge: '128k', available: true, selectable: true },
      ];
    }
    const selectableCount = qualities.filter((q) => q.available && q.selectable !== false).length;
    sendJson(res, 200, {
      sourceId: rt.sourceId,
      sourceName: rt.name,
      supportsQualitySwitch: rt.profile?.supportsQualitySwitch ?? selectableCount > 1,
      defaultQuality: rt.profile?.defaultQuality ?? qualities[0]?.id,
      qualities,
      profile: rt.profile,
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/playback/resolve') {
    const body = await readJson<{
      song: Song;
      quality?: Quality;
      allowCrossSourceFallback?: boolean;
      allowQualityDowngrade?: boolean;
    }>(req);
    const requestedQuality: Quality = body.quality ?? 'lossless';
    const allowCross = body.allowCrossSourceFallback === true;
    const allowDowngrade = body.allowQualityDowngrade !== false;
    const song = body.song;

    const primaryRt = pluginManager.getSourceRuntime(song.sourceId);
    const sourceName = primaryRt?.name ?? song.sourceId;
    const availableQualities = getProfileQualities(primaryRt?.profile);
    let lastError: unknown;
    let structuredUnavailable: { reason: PlaybackUnavailableReason; message: string } | null = null;
    if (primaryRt && primaryRt.capabilities['playback.audio@1']) {
      const declaredIds = availableQualities.filter((q) => q.available).map((q) => q.id);
      let tiersToTry: string[];
      if (declaredIds.length > 0) {
        if (declaredIds.includes(requestedQuality)) {
          tiersToTry = allowDowngrade
            ? [requestedQuality, ...declaredIds.filter((id) => id !== requestedQuality)].slice(0, 3)
            : [requestedQuality];
        } else if (allowDowngrade) {
          tiersToTry = declaredIds.slice(0, 3);
        } else {
          tiersToTry = [];
        }
      } else {
        tiersToTry = allowDowngrade
          ? [requestedQuality, ...QUALITY_ORDER.slice(0, QUALITY_ORDER.indexOf(requestedQuality)).reverse()]
          : [requestedQuality];
      }
      if (tiersToTry.length === 0) {
        sendJson(res, 404, {
          status: 'unavailable',
          reason: 'quality_unsupported',
          error: `${sourceName} 当前曲目不支持所选音质`,
          message: `${sourceName} 当前曲目不支持所选音质`,
          sourceId: song.sourceId,
          sourceName,
          availableQualities,
        });
        return true;
      }
      for (const tier of tiersToTry) {
        try {
          const audio = (await pluginManager.invokeCapability(
            song.sourceId,
            'playback.audio@1',
            'getAudioSource',
            [song, tier]
          )) as AudioSource & { isTrial?: boolean; unavailable?: boolean; reason?: string; message?: string };
          if (audio?.unavailable) {
            const fallback = classifyUnavailableError(audio.message || audio.reason, sourceName);
            structuredUnavailable = {
              reason: (audio.reason as PlaybackUnavailableReason) || fallback.reason,
              message: audio.message || fallback.message,
            };
            lastError = new Error(structuredUnavailable.message);
            break;
          }
          if (audio?.url) {
            const status = audio.isTrial ? 'trial_only' : 'playable';
            sendJson(res, 200, {
              status,
              reason: audio.isTrial ? 'trial_only' : undefined,
              message: audio.isTrial ? `${sourceName} 当前仅返回试听片段（受平台版权或会员限制）` : undefined,
              audio: { ...audio, quality: (audio.quality ?? tier) as Quality, resolvedBy: primaryRt.name },
              sourceId: song.sourceId,
              sourceName,
              availableQualities,
            });
            return true;
          }
        } catch (err) {
          lastError = err;
        }
      }
    }

    if (!allowCross) {
      if (!primaryRt) {
        const lxAudio = await lxManager.resolveUrl(song, requestedQuality);
        if (lxAudio) {
          sendJson(res, 200, { status: 'playable', audio: lxAudio, sourceId: song.sourceId, sourceName });
          return true;
        }
      }
      const classified = primaryRt
        ? structuredUnavailable ?? classifyUnavailableError(lastError, sourceName)
        : { reason: 'source_not_installed' as const, message: `音源未启用或未安装：${song.sourceId}` };
      sendJson(res, 404, {
        status: 'unavailable',
        reason: classified.reason,
        error: classified.message,
        message: classified.message,
        sourceId: song.sourceId,
        sourceName,
        availableQualities,
      });
      return true;
    }

    for (const src of pluginManager.listSources()) {
      if (src.id === song.sourceId || !src.capabilities.includes('playback.audio@1')) continue;
      const rt = pluginManager.getSourceRuntime(src.id);
      const cap = rt?.capabilities['playback.audio@1'];
      if (!cap?.foreignSongs) continue;
      try {
        const audio = (await pluginManager.invokeCapability(src.id, 'playback.audio@1', 'getAudioSource', [
          {
            source: song.sourceId,
            id: song.id,
            data: song.data,
            title: song.title,
            artists: formatArtists(song.artists).split(' / '),
            album: typeof song.album === 'string' ? song.album : (song.album?.name ?? ''),
            durationMs: song.durationMs ?? 0,
          },
          requestedQuality,
        ])) as AudioSource;
        if (audio?.url) {
          sendJson(res, 200, { status: 'playable', audio: { ...audio, resolvedBy: src.name }, sourceId: song.sourceId, sourceName });
          return true;
        }
      } catch {
        // 继续尝试
      }
    }

    const lxAudio = await lxManager.resolveUrl(song, requestedQuality);
    if (lxAudio) {
      sendJson(res, 200, { status: 'playable', audio: lxAudio, sourceId: song.sourceId, sourceName });
      return true;
    }

    sendJson(res, 404, {
      status: 'unavailable',
      reason: 'unavailable',
      error: `${sourceName} 暂无法解析该曲目的可用音频流`,
      message: `${sourceName} 暂无法解析该曲目的可用音频流`,
      sourceId: song.sourceId,
      sourceName,
      availableQualities,
    });
    return true;
  }

  if (method === 'POST' && pathname === '/api/lyrics/resolve') {
    const body = await readJson<{ song: Song; allowCommunityFallback?: boolean }>(req);
    const song = body.song;

    const rt = pluginManager.getSourceRuntime(song.sourceId);
    if (rt && rt.capabilities['lyrics@1']) {
      try {
        const payload = (await pluginManager.invokeCapability(song.sourceId, 'lyrics@1', 'getLyrics', [
          song,
        ])) as LyricsPayload;
        if (payload && (payload.instrumental || payload.lrc || payload.main?.text)) {
          sendJson(res, 200, { lyrics: { ...payload, provider: rt.name } });
          return true;
        }
      } catch {
        // 降级回退
      }
    }

    if (body.allowCommunityFallback !== false) {
      const fallback = await fetchCommunityLyrics(song);
      if (fallback) {
        sendJson(res, 200, { lyrics: fallback });
        return true;
      }
    }

    sendJson(res, 200, { lyrics: null });
    return true;
  }

  if (method === 'GET' && pathname === '/api/search/hot') {
    const sourceId = (url.searchParams.get('sourceId') || 'aggregate').trim();
    const norm = sourceId.toLowerCase();
    const targets = pluginManager
      .listSources()
      .filter((s) => s.mode === 'enabled' && s.capabilities.includes('explore@1'))
      .filter((s) => !norm || norm === 'aggregate' || s.id.toLowerCase() === norm);
    const lists = await Promise.all(
      targets.map((s) =>
        pluginManager.invokeCapability(s.id, 'explore@1', 'getHotKeywords', []).catch(() => [])
      )
    );
    const seen = new Set<string>();
    const keywords: string[] = [];
    for (const arr of lists) {
      if (!Array.isArray(arr)) continue;
      for (const raw of arr) {
        const w = String(raw || '').trim();
        if (!w || w.length > 16) continue;
        if (!seen.has(w.toLowerCase())) {
          seen.add(w.toLowerCase());
          keywords.push(w);
        }
      }
    }
    sendJson(res, 200, { sourceId, keywords: keywords.slice(0, 24) });
    return true;
  }

  return false;
}
