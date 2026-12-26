# Coda-Omni 原生小程序（微信主源）

本分支支持 [Windows 和 Android](../../README.md#支持平台)。此目录保留微信小程序参考工程，联调时请查阅 [Bridge API 契约](../../docs/bridge-api-contract.md)。

该工程是微信、支付宝和抖音小程序的**唯一人工维护源码**（纯 WXML / WXSS / JS，零 `<web-view>` 套壳），使用微信原生 `wx.getBackgroundAudioManager()` 实现后台与锁屏播放控制。

## 自动派生支付宝与抖音小程序

请勿手动修改 `miniapps/alipay/` 与 `miniapps/douyin/`，统一在仓库根目录运行派生工具同步生成：

```bash
python tools/build_miniapp_targets.py
```

## 本地调试步骤

1. 先在局域网或开发机启动 Coda-Omni 插件桥接服务（`http://127.0.0.1:4318` 仅适用于同机调试）：
   ```bash
   npm run dev:bridge:rust
   ```
2. 使用「微信开发者工具」打开 `miniapps/wechat/`（开启“不校验合法域名”以便本机调试，或配置 HTTPS 反向代理到自托管 Bridge）。
3. 支付宝小程序请用「支付宝小程序开发者工具」打开 `miniapps/alipay/`；抖音小程序请用「抖音开发者工具」打开 `miniapps/douyin/`。

## 合规与开源声明

- 本小程序作为 `Coda-Omni Bridge` 的纯原生前端（零 `<web-view>` 套壳），仅接入桥接端提供的合规公开音源与用户本人授权会话，严禁绕过平台付费或 DRM 限制。
- 遵循仓库根目录 `LICENSE`（PolyForm Noncommercial License 1.0.0），严禁用于任何商业用途。
