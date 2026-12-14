// 支付宝小程序音乐库页逻辑：展示本地收藏、历史播放与实时听歌统计。

const player = require('../../utils/player');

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
    displayTracks: []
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
  },

  onUnload() {
    if (this._unsub) this._unsub();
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
