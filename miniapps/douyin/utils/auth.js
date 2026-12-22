// 小程序平台账号登录（扫码、短信、Cookie）、云端平台目录引导与云端资料库拉取接口。

const http = require('./http');

function getBootstrap(refresh) {
  const path = refresh ? '/api/bootstrap?refresh=1' : '/api/bootstrap';
  return http.requestJson({ url: http.buildUrl(path) }).catch(() => ({
    configured: false,
    discoveryMode: 'community',
    disclaimerAccepted: false,
    availablePlatforms: []
  }));
}

function setBootstrapConfig(repoUrl, reset) {
  return http.requestJson({
    url: http.buildUrl('/api/bootstrap/config'),
    method: 'POST',
    data: { repoUrl: repoUrl || '', reset: Boolean(reset) }
  });
}

function connectBootstrapPlatforms(ids, force, acceptDisclaimer) {
  return http.requestJson({
    url: http.buildUrl('/api/bootstrap/connect'),
    method: 'POST',
    data: { ids, force: Boolean(force), acceptDisclaimer: Boolean(acceptDisclaimer) }
  });
}

function uninstallPlugin(pluginId) {
  return http.requestJson({
    url: http.buildUrl('/api/plugins/' + encodeURIComponent(pluginId)),
    method: 'DELETE'
  });
}

function togglePlatform(sourceId, enabled) {
  return http.requestJson({
    url: http.buildUrl('/api/platforms/' + encodeURIComponent(sourceId) + '/toggle'),
    method: 'PATCH',
    data: { enabled: Boolean(enabled) }
  });
}

function getAuthSummary() {
  return http.requestJson({ url: http.buildUrl('/api/auth/summary') })
    .then((res) => (res && res.platforms) || [])
    .catch(() => []);
}

function createQrLogin(sourceId, channel) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/auth/qr/create'),
    method: 'POST',
    data: channel ? { channel } : {}
  });
}

function pollQrLogin(sourceId, key) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/auth/qr/poll'),
    method: 'POST',
    data: { key }
  });
}

function cancelQrLogin(sourceId, key) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/auth/qr/cancel'),
    method: 'POST',
    data: { key }
  }).catch(() => ({ ok: true }));
}

function sendSmsCode(sourceId, phone, countryCode) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/auth/sms/send'),
    method: 'POST',
    data: { phone, countryCode: countryCode || '86' }
  });
}

function smsLogin(sourceId, phone, code, countryCode) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/auth/sms/login'),
    method: 'POST',
    data: { phone, code, countryCode: countryCode || '86' }
  });
}

function cookieLogin(sourceId, cookie) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/auth/cookie'),
    method: 'POST',
    data: { cookie }
  });
}

function logoutAuth(sourceId) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/auth/logout'),
    method: 'POST',
    data: {}
  });
}

function fetchSourceLibrary(sourceId) {
  return http.requestJson({
    url: http.buildUrl('/api/sources/' + encodeURIComponent(sourceId) + '/library')
  }).then((res) => ({
    playlists: (res && res.playlists) || [],
    likedSongs: ((res && res.likedSongs) || []).map((t) => http.normalizeTrack(t, sourceId, '账号同步'))
  }));
}

function fetchPluginRepo(repoUrl) {
  return http.requestJson({
    url: http.buildUrl('/api/plugin-repos'),
    method: 'POST',
    data: { url: repoUrl }
  }).then(() => http.requestJson({ url: http.buildUrl('/api/plugin-repos/fetch', { url: repoUrl }) }));
}

function installPluginUrl(url, sha256) {
  return http.requestJson({
    url: http.buildUrl('/api/plugins/install-url'),
    method: 'POST',
    data: { url, sha256 }
  });
}

module.exports = {
  getBootstrap,
  setBootstrapConfig,
  connectBootstrapPlatforms,
  uninstallPlugin,
  togglePlatform,
  getAuthSummary,
  createQrLogin,
  pollQrLogin,
  cancelQrLogin,
  sendSmsCode,
  smsLogin,
  cookieLogin,
  logoutAuth,
  fetchSourceLibrary,
  fetchPluginRepo,
  installPluginUrl
};
