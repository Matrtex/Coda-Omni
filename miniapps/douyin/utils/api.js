// Coda-Omni Bridge 协议客户端：负责自托管网关配置、健康检测、搜索与播放地址获取。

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

function checkHealth() {
  return platform.requestJson({ url: buildUrl('/api/health') });
}

function listPlugins() {
  return platform.requestJson({ url: buildUrl('/api/plugins') });
}

function fetchHomeRecommend(pluginId) {
  return platform.requestJson({
    url: buildUrl('/api/recommend', { pluginId: pluginId || '' })
  });
}

function searchTracks(keyword, pluginId, page) {
  return platform.requestJson({
    url: buildUrl('/api/search', {
      keyword,
      type: 'song',
      pluginId: pluginId || '',
      page: page || 1,
      limit: 30
    })
  });
}

function resolveTrackUrl(track, quality) {
  return platform.requestJson({
    url: buildUrl('/api/track/url'),
    method: 'POST',
    data: {
      pluginId: track.pluginId || track.platform || '',
      trackId: track.id,
      quality: quality || 'high',
      track
    }
  });
}

function fetchLyrics(track) {
  return platform.requestJson({
    url: buildUrl('/api/lyrics', {
      pluginId: track.pluginId || track.platform || '',
      trackId: track.id,
      title: track.title || '',
      artist: track.artist || ''
    })
  });
}

function formatQualityBadge(quality) {
  const map = {
    hires: 'Hi-Res',
    lossless: 'FLAC',
    flac: 'FLAC',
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
  fetchHomeRecommend,
  searchTracks,
  resolveTrackUrl,
  fetchLyrics,
  formatQualityBadge
};
