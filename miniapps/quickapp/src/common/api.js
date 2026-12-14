// 快应用原生 Bridge 协议客户端：基于 @system.fetch 与 @system.storage。

import fetch from '@system.fetch'
import storage from '@system.storage'

const STORAGE_BRIDGE_KEY = 'coda_omni_quickapp_bridge'
const DEFAULT_BRIDGE_URL = 'http://127.0.0.1:4318'

let cachedBridgeUrl = DEFAULT_BRIDGE_URL

function normalizeUrl(raw) {
  const s = String(raw || '').trim()
  return s ? s.replace(/\/+$/, '') : DEFAULT_BRIDGE_URL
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

export function listPlugins() {
  return requestJson('/api/plugins')
}

export function fetchRecommend(pluginId) {
  return requestJson('/api/recommend', { query: { pluginId: pluginId || '' } })
}

export function searchTracks(keyword, pluginId) {
  return requestJson('/api/search', {
    query: { keyword, type: 'song', pluginId: pluginId || '', page: 1, limit: 30 }
  })
}

export function resolveTrackUrl(track) {
  return requestJson('/api/track/url', {
    method: 'POST',
    body: {
      pluginId: track.pluginId || track.platform || '',
      trackId: track.id,
      quality: 'high',
      track
    }
  })
}

export function fetchLyrics(track) {
  return requestJson('/api/lyrics', {
    query: {
      pluginId: track.pluginId || track.platform || '',
      trackId: track.id,
      title: track.title || '',
      artist: track.artist || ''
    }
  })
}

export function formatQuality(q) {
  const map = { hires: 'Hi-Res', lossless: 'FLAC', flac: 'FLAC', high: '320k', standard: '128k' }
  return map[String(q || '').toLowerCase()] || 'HQ'
}
