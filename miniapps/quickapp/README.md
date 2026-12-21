# Coda-Omni 安卓快应用（QuickApp 原生轻应用）

本目录为安卓主流厂商（小米、华为、OPPO、vivo、荣耀等）统一的 **快应用（QuickApp）纯原生 `.ux` 工程**，零 `<web>` 套壳，直接调用快应用原生接口：

- `@system.audio`：原生系统音频播放引擎
- `@system.fetch`：原生网络客户端（对接自托管 `Coda-Omni Bridge`）
- `@system.storage`：本地持久化（网关地址、收藏、最近播放与听歌统计）
- `@system.router` / `@system.prompt`：原生多页路由与轻提示

## 构建与调试

1. 安装快应用官方工具链 `hap-toolkit` 或使用「快应用 IDE」打开 `miniapps/quickapp/`：
   ```bash
   cd miniapps/quickapp
   npm install
   npm run build
   ```
2. 启动开发机或局域网中的 `Coda-Omni Bridge`（默认 `http://127.0.0.1:4318`），在首页输入网关地址即可连接使用。

## 合规与非商业许可声明

- 连接本地或自托管 `Coda-Omni Bridge` 使用多平台公开/用户授权音源，严禁破解商业平台 VIP 付费锁或绕过 DRM 加密保护。
- 遵循仓库 `LICENSE`（PolyForm Noncommercial License 1.0.0），严禁用于任何商业用途。
