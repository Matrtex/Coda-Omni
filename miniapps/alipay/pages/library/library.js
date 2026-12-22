// 支付宝小程序音乐库页逻辑：展示本地收藏、历史播放与实时听歌统计。

const player = require('../../utils/player');
const api = require('../../utils/api');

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

Page({
  data: {
    section: 'favorites',
    playerState: player.getState(),
    totalMinutes: 0,
    topArtist: '暂无',
    displayTracks: [],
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

  loadPlatforms() {
    const builtinLogos = { netease: true, qqmusic: true, kugou: true, kuwo: true, qishui: true, itunes: true, bilibili: true };
    api.getAuthSummary().then((list) => {
      const enriched = (list || []).map((item) => {
        const sid = (item && item.source && item.source.id ? String(item.source.id) : '').toLowerCase();
        return Object.assign({}, item, {
          logoPath: builtinLogos[sid] ? `/assets/platforms/${sid}.png` : ''
        });
      });
      this.setData({ platforms: enriched });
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
