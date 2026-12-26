# Coda-Omni 支付宝原生小程序（自动派生）

本分支支持 [Windows 和 Android](../../README.md#支持平台)。此目录保留小程序参考工程，联调时请查阅 [Bridge API 契约](../../docs/bridge-api-contract.md)。

> 本目录由 `python tools/build_miniapp_targets.py` 从 `miniapps/wechat/` 自动派生生成，请勿直接手工修改。

- 纯原生 AXML / ACSS / JS 实现，零 `<web-view>` 套壳。
- 通过 `utils/platform.js` 自动切换至 `my.request`、`my.getStorageSync` 与原生后台音频接口。
- 请使用「支付宝小程序开发者工具」导入本目录调试，并连接自托管 Coda-Omni Bridge。
