# Coda-Omni 抖音原生小程序（自动派生）

> 本目录由 `python tools/build_miniapp_targets.py` 从 `miniapps/wechat/` 自动派生生成，请勿直接手工修改。

- 纯原生 TTML / TTSS / JS 实现，零 `<web-view>` 套壳。
- 通过 `utils/platform.js` 自动切换至 `tt.request`、`tt.getStorageSync` 与 `tt.getBackgroundAudioManager()`。
- 请使用「抖音开发者工具」导入本目录调试，并连接自托管 Coda-Omni Bridge。
