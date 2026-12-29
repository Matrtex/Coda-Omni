// Coda-Omni Bridge 协议客户端主入口：封装插件、推荐、搜索、音源/歌词/评论与跨端同步，并转发 http 与 auth 子模块。

const http = require('./http');
const auth = require('./auth');

function checkHealth() {
  return http.requestJson({ url: http.buildUrl('/api/health') });
}

function getPluginUpdateStatus() {
  return http.requestJson({ url: http.buildUrl('/api/plugins/update-status') }).catch(() => ({
    state: 'idle',
    blocking: false,
    message: ''
  }));
}

function triggerForcePluginUpdate() {
  return http.requestJson({
    url: http.buildUrl('/api/plugins/force-update'),
    method: 'POST',
    data: { refresh: true }
  });
}

function listPlugins() {
  return http.requestJson({ url: http.buildUrl('/api/plugins') }).then((res) => {
    const rawList = (res && res.plugins) || [];
    const normalized = rawList.map((p) => {
      const manifest = p.manifest || {};
      return {
        id: p.id,
        name: http.extractLocalizedName(manifest.name, p.name || p.id),
        version: manifest.version || p.version || '1.0.0',
        mode: p.mode || 'enabled',
        enabled: p.active !== false && p.mode !== 'disabled'
      };
    });
    return { plugins: normalized };
  });
}

function fetchHomeRecommend(pluginId) {
  return http.requestJson({
    url: http.buildUrl('/api/recommend', { pluginId: pluginId || '' })
  }).then((res) => {
    const rawTracks = (res && res.tracks) || [];
    return {
      tracks: rawTracks.map((t) => http.normalizeTrack(t, t.sourceId, t.sourceName))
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
  return http.requestJson({
    url: http.buildUrl('/api/aggregate/search'),
    method: 'POST',
    data: body
  }).then((res) => {
    const buckets = (res && res.results) || [];
    const merged = [];
    buckets.forEach((b) => {
      const items = b.items || [];
      items.forEach((item) => {
        merged.push(http.normalizeTrack(item, b.sourceId, b.sourceName));
      });
    });
    return { tracks: merged };
  });
}

function resolveTrackUrl(track, quality) {
  return http.requestJson({
    url: http.buildUrl('/api/playback/resolve'),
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
    const proxied = audio.proxiedUrl || '';
    const resolved = proxied
      ? (/^https?:\/\//i.test(proxied) ? proxied : http.getBridgeUrl() + proxied)
      : (audio.url || '');
    return {
      url: resolved,
      quality: audio.quality || quality || 'high'
    };
  });
}

function fetchLyrics(track) {
  return http.requestJson({
    url: http.buildUrl('/api/lyrics/resolve'),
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
  return http.requestJson({
    url: http.buildUrl('/api/comments'),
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
  return http.requestJson({
    url: http.buildUrl('/api/plugins/' + encodeURIComponent(pluginId) + '/mode'),
    method: 'PATCH',
    data: { mode }
  });
}

function installLxScript(code, filename) {
  return http.requestJson({
    url: http.buildUrl('/api/lx-sources'),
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
      lyricsFilterMetadata: false,
      lyricsFontScale: 1,
      themeMode: 'dark',
      volume: 0.85
    },
    pluginSources: []
  };
  return http.requestJson({
    url: http.buildUrl('/api/sync'),
    method: 'PUT',
    data: { snapshot }
  });
}

function pullSyncLikedSongs() {
  return http.requestJson({ url: http.buildUrl('/api/sync') }).then((res) => {
    const snap = res && res.snapshot;
    const arr = (snap && snap.likedSongs) || [];
    return arr.map((t) => http.normalizeTrack(t, t.sourceId, '跨端同步'));
  }).catch(() => []);
}

module.exports = {
  DEFAULT_BRIDGE_URL: http.DEFAULT_BRIDGE_URL,
  getBridgeUrl: http.getBridgeUrl,
  setBridgeUrl: http.setBridgeUrl,
  formatQualityBadge: http.formatQualityBadge,
  checkHealth,
  getPluginUpdateStatus,
  triggerForcePluginUpdate,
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
  ...auth
};
