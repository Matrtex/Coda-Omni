// 支付宝小程序正在播放页逻辑：同步订阅播放状态、控制歌词滚动与播控操作。

const player = require('../../utils/player');

const SLEEP_PRESETS = [0, 15, 30, 60];
const MODE_LABELS = {
  sequence: '循环',
  single: '单曲',
  shuffle: '随机'
};

Page({
  data: {
    activePanel: 'cover',
    playerState: player.getState(),
    playModeLabel: '循环',
    lyricScrollTarget: ''
  },

  onLoad() {
    this._unsub = player.subscribe((state) => {
      const targetIdx = Math.max(0, state.activeLyricIndex - 2);
      this.setData({
        playerState: state,
        playModeLabel: MODE_LABELS[state.playMode] || '循环',
        lyricScrollTarget: state.activeLyricIndex >= 0 ? ('lrc-' + targetIdx) : ''
      });
    });
  },

  onUnload() {
    if (this._unsub) this._unsub();
  },

  onSwitchPanel(e) {
    const panel = e.currentTarget.dataset.panel || 'cover';
    this.setData({ activePanel: panel });
  },

  onTogglePlay() {
    player.togglePlay();
  },

  onPrev() {
    player.playPrev();
  },

  onNext() {
    player.playNext(false);
  },

  onSeekChange(e) {
    player.seekTo(Number(e.detail.value) || 0);
  },

  onCycleMode() {
    player.cyclePlayMode();
  },

  onToggleFavorite() {
    player.toggleFavorite();
  },

  onAdjustOffset(e) {
    const delta = Number(e.currentTarget.dataset.delta) || 0;
    player.adjustLyricOffset(delta);
  },

  onPickQueueTrack(e) {
    const idx = Number(e.currentTarget.dataset.index);
    const track = this.data.playerState.queue[idx];
    if (track) player.playTrack(track);
  },

  onCycleSleep() {
    const current = this.data.playerState.sleepMinutesLeft || 0;
    const idx = SLEEP_PRESETS.indexOf(current);
    const nextMin = SLEEP_PRESETS[(idx + 1) % SLEEP_PRESETS.length];
    player.setSleepTimer(nextMin);
  }
});
