// Coda-Omni Bridge 协议客户端：100% 对齐 server/bridge 真实路由（插件、推荐、聚合搜索、音频与歌词解析）。

const platform = require('./platform');

const STORAGE_BRIDGE_KEY = 'coda_omni_bridge_url';
const DEFAULT_BRIDGE_URL = 'http://127.0.0.1:4318';

function normalizeBaseUrl(raw) {
  const trimmed = String(raw || '').trim();
  if (!trimmed) return DEFAULT_BRIDGE_URL;
  return trimmed.replace(/\/+$/, '');
}

function getBridgeUrl() {
  return normalizeBaseUrl(platform.getStorageSync(STORAGE_BRIDGE_KEY, DEFAULT_BRIDGE_URL));
}

function setBridgeUrl(url) {
  const normalized = normalizeBaseUrl(url);
  platform.setStorageSync(STORAGE_BRIDGE_KEY, normalized);
  return normalized;
}

function buildUrl(path, query) {
  const base = getBridgeUrl();
  if (!query) return base + path;
  const pairs = [];
  Object.keys(query).forEach((key) => {
    const val = query[key];
    if (val !== undefined && val !== null && val !== '') {
      pairs.push(encodeURIComponent(key) + '=' + encodeURIComponent(String(val)));
    }
  });
  return pairs.length ? base + path + '?' + pairs.join('&') : base + path;
}

function extractLocalizedName(raw, fallback) {
  if (typeof raw === 'string' && raw) return raw;
  if (raw && typeof raw === 'object') {
    return raw['zh-Hans'] || raw.en || fallback;
  }
  return fallback;
}

function extractArtists(raw) {
  if (typeof raw === 'string' && raw) return raw;
  if (Array.isArray(raw)) {
    const names = raw
      .map((a) => (typeof a === 'string' ? a : (a && a.name) || ''))
      .filter(Boolean);
    if (names.length) return names.join(' / ');
  }
  return '未知歌手';
}

function normalizeTrack(item, sourceId, sourceName) {
  const albumRaw = item.album;
  const albumName = typeof albumRaw === 'string'
    ? albumRaw
    : (albumRaw && albumRaw.name) || item.albumName || '';
  return {
    id: String(item.id || ''),
    sourceId: item.sourceId || item.pluginId || sourceId || 'plugin',
    pluginId: item.sourceId || item.pluginId || sourceId || 'plugin',
    sourceName: item.sourceName || sourceName || sourceId || '插件音源',
    title: item.title || item.name || '未命名曲目',
    artist: extractArtists(item.artists || item.artist || item.artistText),
    album: albumName,
    coverUrl: item.coverUrl || item.cover || '',
    duration: item.durationMs ? Math.round(item.durationMs / 1000) : (Number(item.duration) || 0),
    durationMs: Number(item.durationMs) || ((Number(item.duration) || 0) * 1000),
    quality: item.quality || 'high',
    audioUrl: item.url || item.audioUrl || ''
  };
}

function checkHealth() {
  return platform.requestJson({ url: buildUrl('/api/health') });
}

function listPlugins() {
  return platform.requestJson({ url: buildUrl('/api/plugins') }).then((res) => {
    const rawList = (res && res.plugins) || [];
    const normalized = rawList.map((p) => {
      const manifest = p.manifest || {};
      return {
        id: p.id,
        name: extractLocalizedName(manifest.name, p.name || p.id),
        version: manifest.version || p.version || '1.0.0',
        mode: p.mode || 'enabled',
        enabled: p.active !== false && p.mode !== 'disabled'
      };
    });
    return { plugins: normalized };
  });
}

function fetchHomeRecommend(pluginId) {
  return platform.requestJson({
    url: buildUrl('/api/recommend', { pluginId: pluginId || '' })
  }).then((res) => {
    const rawTracks = (res && res.tracks) || [];
    return {
      tracks: rawTracks.map((t) => normalizeTrack(t, t.sourceId, t.sourceName))
    };
  });
}

function searchTracks(keyword, pluginId, page) {
  const limit = 25;
  const offset = Math.max(0, ((page || 1) - 1) * limit);
  const body = {
    keyword,
    type: 'songs',
    limit,
    offset
  };
  if (pluginId) {
    body.sourceIds = [pluginId];
  }
  return platform.requestJson({
    url: buildUrl('/api/aggregate/search'),
    method: 'POST',
    data: body
  }).then((res) => {
    const buckets = (res && res.results) || [];
    const merged = [];
    buckets.forEach((b) => {
      const items = b.items || [];
      items.forEach((item) => {
        merged.push(normalizeTrack(item, b.sourceId, b.sourceName));
      });
    });
    return { tracks: merged };
  });
}

function resolveTrackUrl(track, quality) {
  return platform.requestJson({
    url: buildUrl('/api/playback/resolve'),
    method: 'POST',
    data: {
      song: {
        id: track.id,
        sourceId: track.sourceId || track.pluginId || 'plugin',
        title: track.title,
        artists: track.artist,
        album: track.album || '',
        durationMs: track.durationMs || 0
      },
      quality: quality || 'lossless'
    }
  }).then((res) => {
    const audio = (res && res.audio) || {};
    return {
      url: audio.url || '',
      quality: audio.quality || quality || 'high'
    };
  });
}

function fetchLyrics(track) {
  return platform.requestJson({
    url: buildUrl('/api/lyrics/resolve'),
    method: 'POST',
    data: {
      song: {
        id: track.id,
        sourceId: track.sourceId || track.pluginId || 'plugin',
        title: track.title || '',
        artists: track.artist || '',
        durationMs: track.durationMs || 0
      },
      allowCommunityFallback: true
    }
  }).then((res) => {
    const lyr = (res && res.lyrics) || {};
    const mainObj = lyr.main;
    const mainText = mainObj && typeof mainObj === 'object' ? mainObj.text : '';
    return {
      lrc: mainText || lyr.lrc || '',
      translation: lyr.translation || ''
    };
  });
}

function fetchComments(track) {
  return platform.requestJson({
    url: buildUrl('/api/comments'),
    method: 'POST',
    data: {
      song: {
        id: track.id,
        sourceId: track.sourceId || track.pluginId || 'plugin',
        title: track.title || '',
        artists: track.artist || '',
        durationMs: track.durationMs || 0
      },
      limit: 20,
      offset: 0
    }
  }).then((res) => {
    const items = (res && res.items) || [];
    return items.map((c) => ({
      id: String(c.id || ''),
      nickname: (c.user && c.user.nickname) || '听友',
      content: c.content || '',
      likedCount: Number(c.likedCount) || 0
    }));
  }).catch(() => []);
}

function setPluginMode(pluginId, mode) {
  return platform.requestJson({
    url: buildUrl('/api/plugins/' + encodeURIComponent(pluginId) + '/mode'),
    method: 'PATCH',
    data: { mode }
  });
}

function installLxScript(code, filename) {
  return platform.requestJson({
    url: buildUrl('/api/lx-sources'),
    method: 'POST',
    data: { code, filename: filename || 'custom-lx.js' }
  });
}

function pushSyncSnapshot(likedSongs) {
  const snapshot = {
    version: 1,
    updatedAt: Date.now(),
    deviceId: 'miniapp-native',
    likedSongs: (likedSongs || []).map((t) => ({
      id: t.id,
      sourceId: t.sourceId || t.pluginId || 'local',
      title: t.title,
      artists: t.artist || '未知歌手',
      durationMs: t.durationMs || 0
    })),
    playlists: [],
    history: [],
    preferences: {
      preferredQuality: 'lossless',
      alwaysHighestQuality: false,
      preferSpatialAudio: false,
      autoMixEnabled: true,
      crossfadeSeconds: 4,
      lyricsShowTranslation: true,
      lyricsShowRomanization: true,
      lyricsFilterMetadata: true,
      lyricsFontScale: 1,
      themeMode: 'dark',
      volume: 0.85
    },
    pluginSources: []
  };
  return platform.requestJson({
    url: buildUrl('/api/sync'),
    method: 'PUT',
    data: { snapshot }
  });
}

function pullSyncLikedSongs() {
  return platform.requestJson({ url: buildUrl('/api/sync') }).then((res) => {
    const snap = res && res.snapshot;
    const arr = (snap && snap.likedSongs) || [];
    return arr.map((t) => normalizeTrack(t, t.sourceId, '跨端同步'));
  }).catch(() => []);
}

function formatQualityBadge(quality) {
  const map = {
    hires: 'Hi-Res',
    lossless: 'FLAC',
    flac: 'FLAC',
    exhigh: '320k',
    high: '320k',
    standard: '128k'
  };
  return map[String(quality || '').toLowerCase()] || 'HQ';
}

module.exports = {
  DEFAULT_BRIDGE_URL,
  getBridgeUrl,
  setBridgeUrl,
  checkHealth,
  listPlugins,
  setPluginMode,
  installLxScript,
  fetchHomeRecommend,
  searchTracks,
  resolveTrackUrl,
  fetchLyrics,
  fetchComments,
  pushSyncSnapshot,
  pullSyncLikedSongs,
  formatQualityBadge
};
