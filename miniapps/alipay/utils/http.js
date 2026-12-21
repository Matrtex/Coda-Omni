// 小程序 Bridge HTTP 基础工具：负责网关地址读写、查询参数拼接与曲目数据归一化。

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
  buildUrl,
  extractLocalizedName,
  normalizeTrack,
  formatQualityBadge,
  requestJson: platform.requestJson
};
