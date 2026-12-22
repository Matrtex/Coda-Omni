// 支付宝小程序音乐库、插件中心按需下载与听歌报告页逻辑。

const player = require('../../utils/player');
const api = require('../../utils/api');
const platform = require('../../utils/platform');

function computeTopArtist(artistCounts) {
  let topName = '暂无';
  let maxCount = 0;
  Object.keys(artistCounts || {}).forEach((name) => {
    const count = artistCounts[name] || 0;
    if (count > maxCount) {
      maxCount = count;
      topName = name;
    }
  });
  return topName;
}

function resolveIconUrl(raw) {
  if (!raw || typeof raw !== 'string') return '';
  if (/^https?:\/\//i.test(raw)) return raw;
  if (raw.charAt(0) === '/') return api.getBridgeUrl() + raw;
  return '';
}

Page({
  data: {
    section: 'favorites',
    playerState: player.getState(),
    totalMinutes: 0,
    topArtist: '暂无',
    displayTracks: [],
    repoUrlInput: '',
    catalogName: '社区扩展目录',
    discoveryMode: 'community',
    disclaimerAccepted: false,
    showCustomSource: false,
    catalogItems: [],
    busyPluginId: '',
    platforms: [],
    qrTargetName: '',
    qrTargetId: '',
    qrImageDataUrl: '',
    qrStatusText: ''
  },

  onLoad() {
    this._unsub = player.subscribe((state) => {
      const list = this.data.section === 'favorites' ? state.favorites : state.history;
      this.setData({
        playerState: state,
        totalMinutes: Math.round((state.stats.totalSeconds || 0) / 60),
        topArtist: computeTopArtist(state.stats.artistCounts),
        displayTracks: list
      });
    });
    this.loadPlatforms();
  },

  onUnload() {
    if (this._unsub) this._unsub();
    if (this._qrTimer) clearInterval(this._qrTimer);
  },

  loadPlatforms(forceRefresh) {
    api.getAuthSummary().then((list) => {
      const enriched = (list || []).map((item) => {
        const iconRaw = (item && item.source && item.source.iconUrl) || (item && item.auth && item.auth.iconUrl) || '';
        return Object.assign({}, item, {
          logoPath: resolveIconUrl(iconRaw)
        });
      });
      this.setData({ platforms: enriched });
    });
    api.getBootstrap(Boolean(forceRefresh)).then((boot) => {
      const items = ((boot && boot.availablePlatforms) || []).map((it) =>
        Object.assign({}, it, { logoPath: resolveIconUrl(it.iconUrl) })
      );
      this.setData({
        catalogName: (boot && boot.catalogName) || '社区扩展目录',
        discoveryMode: (boot && boot.discoveryMode) || 'community',
        disclaimerAccepted: Boolean(boot && boot.disclaimerAccepted),
        repoUrlInput: (boot && boot.repoUrl) || '',
        catalogItems: items
      });
    });
  },

  onRefreshCatalog() {
    this.loadPlatforms(true);
  },

  onToggleCustomSource() {
    this.setData({ showCustomSource: !this.data.showCustomSource });
  },

  onResetDiscovery() {
    api.setBootstrapConfig('', true).then(() => {
      platform.showToast('已恢复社区自动发现');
      this.loadPlatforms(false);
    }).catch(() => {
      platform.showToast('恢复失败');
    });
  },

  onRepoUrlInput(e) {
    this.setData({ repoUrlInput: e.detail.value });
  },

  onConnectCatalog() {
    const url = (this.data.repoUrlInput || '').trim();
    if (!url) {
      this.onResetDiscovery();
      return;
    }
    api.setBootstrapConfig(url, false).then(() => {
      platform.showToast('已切换自定义扩展目录');
      this.loadPlatforms(false);
    }).catch(() => {
      platform.showToast('连接自定义源失败');
    });
  },

  onDownloadCatalogItem(e) {
    const id = e.currentTarget.dataset.id;
    const force = Boolean(e.currentTarget.dataset.force);
    if (!id || this.data.busyPluginId) return;
    const run = () => {
      this.setData({ busyPluginId: id, disclaimerAccepted: true });
      api.connectBootstrapPlatforms([id], force, true).then(() => {
        platform.showToast('插件已下载并激活');
        this.setData({ busyPluginId: '' });
        this.loadPlatforms(false);
      }).catch(() => {
        platform.showToast('下载插件失败');
        this.setData({ busyPluginId: '' });
      });
    };
    if (this.data.disclaimerAccepted) {
      run();
      return;
    }
    platform.showConfirm(
      '第三方社区扩展确认',
      '以下扩展由第三方开源社区提供，仅在本地沙盒运行。请遵守各平台用户协议与版权规范。'
    ).then((ok) => {
      if (ok) run();
    });
  },

  onUninstallPlugin(e) {
    const id = e.currentTarget.dataset.id;
    if (!id) return;
    api.uninstallPlugin(id).then(() => {
      platform.showToast('已卸载插件');
      this.loadPlatforms();
    }).catch(() => {
      platform.showToast('卸载失败');
    });
  },

  onStartPlatformQr(e) {
    const sid = e.currentTarget.dataset.id;
    const name = e.currentTarget.dataset.name || sid;
    if (!sid) return;
    if (this._qrTimer) clearInterval(this._qrTimer);
    this.setData({ qrTargetId: sid, qrTargetName: name, qrImageDataUrl: '', qrStatusText: '正在生成二维码…' });
    api.createQrLogin(sid).then((res) => {
      this.setData({
        qrImageDataUrl: (res && res.imageDataUrl) || '',
        qrStatusText: (res && res.prompt) || '请使用对应平台手机客户端扫码确认'
      });
      const key = res && res.key;
      if (!key) return;
      this._qrTimer = setInterval(() => {
        api.pollQrLogin(sid, key).then((poll) => {
          if (!poll) return;
          if (poll.status === 'scanned') {
            this.setData({ qrStatusText: poll.message || '已扫码，请在手机确认' });
          } else if (poll.status === 'expired') {
            clearInterval(this._qrTimer);
            this.setData({ qrStatusText: '二维码已过期，请重新点击扫码' });
          } else if (poll.status === 'confirmed') {
            clearInterval(this._qrTimer);
            this.setData({ qrTargetId: '', qrTargetName: '', qrImageDataUrl: '', qrStatusText: '' });
            this.loadPlatforms();
          }
        }).catch(() => {});
      }, 1600);
    }).catch(() => {
      this.setData({ qrStatusText: '生成二维码失败，请检查 Bridge 连接' });
    });
  },

  onCloseQr() {
    if (this._qrTimer) clearInterval(this._qrTimer);
    this.setData({ qrTargetId: '', qrTargetName: '', qrImageDataUrl: '', qrStatusText: '' });
  },

  onLogoutPlatform(e) {
    const sid = e.currentTarget.dataset.id;
    if (!sid) return;
    api.logoutAuth(sid).then(() => this.loadPlatforms());
  },

  onSwitchSection(e) {
    const sec = e.currentTarget.dataset.sec || 'favorites';
    const state = this.data.playerState;
    this.setData({
      section: sec,
      displayTracks: sec === 'favorites' ? state.favorites : state.history
    });
  },

  onPlayItem(e) {
    const idx = Number(e.currentTarget.dataset.index);
    const track = this.data.displayTracks[idx];
    if (track) {
      player.playTrack(track, this.data.displayTracks);
    }
  },

  onPushSync() {
    player.pushSync();
  },

  onPullSync() {
    player.pullSync();
  }
});
