// 支付宝小程序推荐首页逻辑：连接 Bridge 网关、拉取插件推荐与驱动全局播放。

const api = require('../../utils/api');
const platform = require('../../utils/platform');
const player = require('../../utils/player');

Page({
  data: {
    platformLabel: '微信原生',
    bridgeInput: '',
    bridgeOnline: false,
    loading: false,
    plugins: [],
    selectedPluginId: '',
    tracks: [],
    pluginUpdateState: 'idle',
    pluginUpdateMessage: '',
    playerState: player.getState()
  },

  onLoad() {
    const names = { wechat: '微信原生', alipay: '支付宝原生', douyin: '抖音原生' };
    this.setData({
      platformLabel: names[platform.getPlatformName()] || '小程序原生',
      bridgeInput: api.getBridgeUrl()
    });
    this._unsub = player.subscribe((state) => {
      this.setData({ playerState: state });
    });
    this.refreshAll();
  },

  onUnload() {
    if (this._unsub) this._unsub();
  },

  onBridgeInput(e) {
    this.setData({ bridgeInput: e.detail.value });
  },

  onSaveBridge() {
    const saved = api.setBridgeUrl(this.data.bridgeInput);
    this.setData({ bridgeInput: saved });
    platform.showToast('已更新网关地址');
    this.refreshAll();
  },

  onRefresh() {
    this.refreshAll();
  },

  onSelectPlugin(e) {
    const pluginId = e.currentTarget.dataset.id || '';
    this.setData({ selectedPluginId: pluginId });
    this.loadRecommend(pluginId);
  },

  refreshAll() {
    this.setData({ loading: true });
    api.checkHealth().then(() => {
      this.setData({ bridgeOnline: true });
      api.getPluginUpdateStatus().then((st) => this.applyForceUpdateStatus(st));
      return api.listPlugins();
    }).then((res) => {
      const list = Array.isArray(res) ? res : (res && res.plugins) || [];
      const enabled = list.filter((p) => p.enabled !== false);
      this.setData({ plugins: enabled });
      return this.loadRecommend(this.data.selectedPluginId);
    }).catch(() => {
      this.setData({
        bridgeOnline: false,
        loading: false
      });
    });
  },

  loadRecommend(pluginId) {
    this.setData({ loading: true });
    return api.fetchHomeRecommend(pluginId).then((res) => {
      const rawTracks = (res && (res.tracks || res.songs || res.items)) || [];
      const normalized = rawTracks.map((t) => Object.assign({}, t, {
        qualityBadge: api.formatQualityBadge(t.quality)
      }));
      this.setData({
        tracks: normalized,
        loading: false
      });
    }).catch(() => {
      this.setData({ tracks: [], loading: false });
    });
  },

  onPlayTrack(e) {
    const idx = Number(e.currentTarget.dataset.index);
    const track = this.data.tracks[idx];
    if (!track) return;
    player.playTrack(track, this.data.tracks);
  },

  onTogglePlay() {
    player.togglePlay();
  },

  onPlayNext() {
    player.playNext(false);
  },

  applyForceUpdateStatus(st) {
    if (!st || typeof st !== 'object') return;
    const state = st.state || 'idle';
    const message = st.message || (state === 'failed' ? '插件更新失败，请重试' : '正在更新必要插件…');
    this.setData({ pluginUpdateState: state, pluginUpdateMessage: message });
  },

  onRetryForceUpdate() {
    this.setData({ pluginUpdateState: 'updating', pluginUpdateMessage: '正在更新必要插件…' });
    api.triggerForcePluginUpdate().then((st) => {
      this.applyForceUpdateStatus(st);
      if (!st || st.state !== 'failed') {
        this.refreshAll();
      }
    }).catch(() => {
      this.setData({ pluginUpdateState: 'failed', pluginUpdateMessage: '插件更新失败，请重试' });
    });
  },

  onOpenPlayer() {
    platform.switchTab('/pages/player/player');
  }
});
