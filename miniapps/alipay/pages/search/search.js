// 支付宝小程序聚合搜索页逻辑：维护搜索历史、调用 Bridge 聚合搜索与快速入队。

const api = require('../../utils/api');
const platform = require('../../utils/platform');
const player = require('../../utils/player');

const KEY_SEARCH_HISTORY = 'coda_omni_search_history';

Page({
  data: {
    keyword: '',
    searching: false,
    searched: false,
    historyKeywords: [],
    results: [],
    playerState: player.getState()
  },

  onLoad() {
    this.setData({
      historyKeywords: platform.getStorageSync(KEY_SEARCH_HISTORY, []) || []
    });
    this._unsub = player.subscribe((state) => {
      this.setData({ playerState: state });
    });
  },

  onUnload() {
    if (this._unsub) this._unsub();
  },

  onKeywordInput(e) {
    this.setData({ keyword: e.detail.value });
  },

  onPickHistory(e) {
    const kw = e.currentTarget.dataset.kw || '';
    this.setData({ keyword: kw }, () => this.onDoSearch());
  },

  onClearHistory() {
    platform.setStorageSync(KEY_SEARCH_HISTORY, []);
    this.setData({ historyKeywords: [] });
  },

  onDoSearch() {
    const kw = String(this.data.keyword || '').trim();
    if (!kw) {
      platform.showToast('请输入搜索关键词');
      return;
    }

    const updatedHistory = [kw]
      .concat(this.data.historyKeywords.filter((item) => item !== kw))
      .slice(0, 12);
    platform.setStorageSync(KEY_SEARCH_HISTORY, updatedHistory);

    this.setData({
      historyKeywords: updatedHistory,
      searching: true,
      searched: true
    });

    api.searchTracks(kw, '', 1).then((res) => {
      const list = (res && (res.tracks || res.songs || res.items)) || [];
      const mapped = list.map((item) => Object.assign({}, item, {
        qualityBadge: api.formatQualityBadge(item.quality)
      }));
      this.setData({
        results: mapped,
        searching: false
      });
    }).catch((err) => {
      this.setData({ results: [], searching: false });
      platform.showToast(err.message || '搜索失败');
    });
  },

  onPlayResult(e) {
    const idx = Number(e.currentTarget.dataset.index);
    const track = this.data.results[idx];
    if (!track) return;
    player.playTrack(track, this.data.results);
  },

  onEnqueueNext(e) {
    const idx = Number(e.currentTarget.dataset.index);
    const track = this.data.results[idx];
    if (!track) return;
    player.enqueueNext(track);
  },

  onTogglePlay() {
    player.togglePlay();
  },

  onOpenPlayer() {
    platform.switchTab('/pages/player/player');
  }
});
