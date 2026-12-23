// Coda-Omni 原生小程序入口：初始化全局播放引擎、Bridge 地址与收藏状态。

const player = require('./utils/player');
const api = require('./utils/api');

App({
  globalData: {
    version: '0.1.12',
    bridgeUrl: ''
  },

  onLaunch() {
    this.globalData.bridgeUrl = api.getBridgeUrl();
    player.init();
  }
});
