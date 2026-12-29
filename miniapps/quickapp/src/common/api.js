// 快应用原生 Bridge 协议客户端：100% 对齐 server/bridge 真实路由（@system.fetch + @system.storage）。

import fetch from '@system.fetch'
import storage from '@system.storage'

const STORAGE_BRIDGE_KEY = 'coda_omni_quickapp_bridge'
const DEFAULT_BRIDGE_URL = 'http://127.0.0.1:4318'

let cachedBridgeUrl = DEFAULT_BRIDGE_URL

function normalizeUrl(raw) {
  const s = String(raw || '').trim()
  return s ? s.replace(/\/+$/, '') : DEFAULT_BRIDGE_URL
}

function extractArtists(raw) {
  if (typeof raw === 'string' && raw) return raw
  if (Array.isArray(raw)) {
    const names = raw.map((a) => (typeof a === 'string' ? a : (a && a.name) || '')).filter(Boolean)
    if (names.length) return names.join(' / ')
  }
  return '未知歌手'
}

function normalizeTrack(item, sourceId, sourceName) {
  const albumRaw = item.album
  return {
    id: String(item.id || ''),
    sourceId: item.sourceId || sourceId || 'plugin',
    sourceName: item.sourceName || sourceName || sourceId || '插件音源',
    title: item.title || item.name || '未命名曲目',
    artist: extractArtists(item.artists || item.artist || item.artistText),
    album: typeof albumRaw === 'string' ? albumRaw : ((albumRaw && albumRaw.name) || ''),
    coverUrl: item.coverUrl || '',
    duration: item.durationMs ? Math.round(item.durationMs / 1000) : (Number(item.duration) || 0),
    durationMs: Number(item.durationMs) || 0,
    quality: item.quality || 'high',
    audioUrl: item.url || item.audioUrl || ''
  }
}

export function loadBridgeUrl() {
  return new Promise((resolve) => {
    storage.get({
      key: STORAGE_BRIDGE_KEY,
      default: DEFAULT_BRIDGE_URL,
      success(data) {
        cachedBridgeUrl = normalizeUrl(data)
        resolve(cachedBridgeUrl)
      },
      fail() {
        resolve(cachedBridgeUrl)
      }
    })
  })
}

export function saveBridgeUrl(url) {
  cachedBridgeUrl = normalizeUrl(url)
  return new Promise((resolve) => {
    storage.set({
      key: STORAGE_BRIDGE_KEY,
      value: cachedBridgeUrl,
      success() {
        resolve(cachedBridgeUrl)
      },
      fail() {
        resolve(cachedBridgeUrl)
      }
    })
  })
}

export function getCachedBridgeUrl() {
  return cachedBridgeUrl
}

function buildUrl(path, query) {
  const base = cachedBridgeUrl
  if (!query) return base + path
  const pairs = []
  Object.keys(query).forEach((k) => {
    const v = query[k]
    if (v !== undefined && v !== null && v !== '') {
      pairs.push(encodeURIComponent(k) + '=' + encodeURIComponent(String(v)))
    }
  })
  return pairs.length ? base + path + '?' + pairs.join('&') : base + path
}

function requestJson(path, options) {
  const opts = options || {}
  return new Promise((resolve, reject) => {
    fetch.fetch({
      url: buildUrl(path, opts.query),
      method: opts.method || 'GET',
      header: { 'Content-Type': 'application/json' },
      data: opts.body ? JSON.stringify(opts.body) : undefined,
      responseType: 'json',
      success(res) {
        if (res.code >= 200 && res.code < 300) {
          resolve(res.data)
        } else {
          reject(new Error('HTTP ' + res.code))
        }
      },
      fail(data, code) {
        reject(new Error('网络错误 ' + code + ': ' + data))
      }
    })
  })
}

export function checkHealth() {
  return requestJson('/api/health')
}

export function getPluginUpdateStatus() {
  return requestJson('/api/plugins/update-status').catch(() => ({
    state: 'idle',
    blocking: false,
    message: ''
  }))
}

export function triggerForcePluginUpdate() {
  return requestJson('/api/plugins/force-update', { method: 'POST', body: { refresh: true } })
}

export function listPlugins() {
  return requestJson('/api/plugins')
}

export function fetchRecommend(pluginId) {
  return requestJson('/api/recommend', { query: { pluginId: pluginId || '' } }).then((res) => ({
    tracks: ((res && res.tracks) || []).map((t) => normalizeTrack(t, t.sourceId, t.sourceName))
  }))
}

export function searchTracks(keyword, pluginId) {
  const body = { keyword, type: 'songs', limit: 25, offset: 0 }
  if (pluginId) body.sourceIds = [pluginId]
  return requestJson('/api/aggregate/search', { method: 'POST', body }).then((res) => {
    const merged = []
    ;((res && res.results) || []).forEach((b) => {
      ;(b.items || []).forEach((item) => {
        merged.push(normalizeTrack(item, b.sourceId, b.sourceName))
      })
    })
    return { tracks: merged }
  })
}

export function resolveTrackUrl(track) {
  return requestJson('/api/playback/resolve', {
    method: 'POST',
    body: {
      song: {
        id: track.id,
        sourceId: track.sourceId || 'plugin',
        title: track.title,
        artists: track.artist,
        durationMs: track.durationMs || 0
      },
      quality: 'lossless'
    }
  }).then((res) => {
    const audio = (res && res.audio) || {}
    const proxied = audio.proxiedUrl || ''
    const url = proxied ? (/^https?:\/\//i.test(proxied) ? proxied : cachedBridgeUrl + proxied) : (audio.url || '')
    return { url }
  })
}

export function fetchLyrics(track) {
  return requestJson('/api/lyrics/resolve', {
    method: 'POST',
    body: {
      song: {
        id: track.id,
        sourceId: track.sourceId || 'plugin',
        title: track.title || '',
        artists: track.artist || '',
        durationMs: track.durationMs || 0
      },
      allowCommunityFallback: true
    }
  }).then((res) => ({
    lrc: (res && res.lyrics && (res.lyrics.lrc || (res.lyrics.main && res.lyrics.main.text))) || '',
    translation: (res && res.lyrics && res.lyrics.translation) || ''
  }))
}

export function pushSyncSnapshot(likedSongs) {
  const snapshot = {
    version: 1,
    updatedAt: Date.now(),
    deviceId: 'quickapp-native',
    likedSongs: (likedSongs || []).map((t) => ({
      id: t.id,
      sourceId: t.sourceId || 'local',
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
  }
  return requestJson('/api/sync', { method: 'PUT', body: { snapshot } })
}

export function pullSyncLikedSongs() {
  return requestJson('/api/sync').then((res) => {
    const arr = (res && res.snapshot && res.snapshot.likedSongs) || []
    return arr.map((t) => normalizeTrack(t, t.sourceId, '跨端同步'))
  }).catch(() => [])
}

export function getBootstrap() {
  return requestJson('/api/bootstrap').catch(() => ({ configured: false, availablePlatforms: [] }))
}

export function connectBootstrapPlatforms(ids) {
  return requestJson('/api/bootstrap/connect', { method: 'POST', body: { ids } })
}

export function getAuthSummary() {
  return requestJson('/api/auth/summary').then((res) => (res && res.platforms) || []).catch(() => [])
}

export function createQrLogin(sourceId, channel) {
  return requestJson('/api/sources/' + encodeURIComponent(sourceId) + '/auth/qr/create', {
    method: 'POST',
    body: channel ? { channel } : {}
  })
}

export function pollQrLogin(sourceId, key) {
  return requestJson('/api/sources/' + encodeURIComponent(sourceId) + '/auth/qr/poll', {
    method: 'POST',
    body: { key }
  })
}

export function cookieLogin(sourceId, cookie) {
  return requestJson('/api/sources/' + encodeURIComponent(sourceId) + '/auth/cookie', {
    method: 'POST',
    body: { cookie }
  })
}

export function logoutAuth(sourceId) {
  return requestJson('/api/sources/' + encodeURIComponent(sourceId) + '/auth/logout', { method: 'POST', body: {} })
}

export function fetchSourceLibrary(sourceId) {
  return requestJson('/api/sources/' + encodeURIComponent(sourceId) + '/library').then((res) => ({
    playlists: (res && res.playlists) || [],
    likedSongs: ((res && res.likedSongs) || []).map((t) => normalizeTrack(t, sourceId, '账号同步'))
  }))
}

export function formatQuality(q) {
  const map = { hires: 'Hi-Res', lossless: 'FLAC', flac: 'FLAC', exhigh: '320k', high: '320k', standard: '128k' }
  return map[String(q || '').toLowerCase()] || 'HQ'
}
