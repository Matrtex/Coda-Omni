<div align="center">
  <img src="docs/images/logo-squircle.png" width="108" height="108" alt="Coda-Omni">

  <h1>Coda-Omni</h1>
  <h3>好的音乐，没有“围墙”。</h3>
  <p>全平台纯原生音乐播放器，支持 Windows、Linux、macOS、iOS、iPadOS、iPod touch、watchOS、Android、Wear OS、Web 与小程序。</p>

  <p>
    <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/Matrtex/Coda-Omni?style=flat-square&amp;color=27796C"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/check.yml"><img alt="Check Status" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/check.yml?branch=main&amp;style=flat-square&amp;label=Check"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/build-native-platforms.yml"><img alt="Native CI" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/build-native-platforms.yml?branch=main&amp;style=flat-square&amp;label=Native%20CI"></a>
    <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/License-PolyForm_Noncommercial_1.0.0-B45309?style=flat-square"></a>
  </p>

  <p>
    <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><strong>下载客户端</strong></a> ·
    <a href="#界面预览">界面预览</a> ·
    <a href="#核心特性">核心特性</a> ·
    <a href="#支持平台">支持平台</a> ·
    <a href="#本地开发">本地开发</a> ·
    <a href="docs/BUILD.md">多端构建</a> ·
    <a href="docs/PLUGIN_PROTOCOL.md">扩展协议</a>
  </p>

  <br>

  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/home-light.png"><img src="docs/images/screenshots/windows/home-light.png" width="90%" alt="Coda-Omni Windows"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/home-light.png"><img src="docs/images/screenshots/ios/home-light.png" width="23%" alt="Coda-Omni iPhone 主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/nowplaying-light.png"><img src="docs/images/screenshots/ios/nowplaying-light.png" width="23%" alt="Coda-Omni iPhone 歌词"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/coverflow-light.png"><img src="docs/images/screenshots/ios/coverflow-light.png" width="23%" alt="Coda-Omni iPhone Cover Flow"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/plugins-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/plugins-light.png"><img src="docs/images/screenshots/ios/plugins-light.png" width="23%" alt="Coda-Omni iPhone 插件中心"></picture>
</div>

---

> - **纯原生实现**：各端均采用所属平台原生 UI 与音频引擎开发，无 Electron / WebView 套壳。
> - **纯插件架构**：内置零商业平台代码与资源，开箱即本地无损播放器；在线声源通过社区插件按需加载并于本地沙盒运行（兼容 `.codaplugin` / `.qplug` / `globalThis.lx`）。
> - **非商业开源**：采用 **[PolyForm Noncommercial License 1.0.0](LICENSE)**，严禁任何形式的商业使用，无广告与追踪。

---

<h2 id="界面预览">界面预览</h2>

### Windows

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/home-light.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/home-dark.png"><img src="docs/images/screenshots/windows/home-dark.png" width="48%" alt="Windows 主页"></picture>
  &nbsp;
  <img src="docs/images/screenshots/windows/lyrics-dark.png" width="48%" alt="Windows 正在播放与歌词">
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/coverflow-light.png"><img src="docs/images/screenshots/windows/coverflow-light.png" width="48%" alt="Windows Cover Flow"></picture>
  &nbsp;
  <img src="docs/images/screenshots/windows/search-dark.png" width="48%" alt="Windows 新发现与搜索">
</div>

### Android

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/home-light.png"><img src="docs/images/screenshots/android/home-light.png" width="28%" alt="Android 主页"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/discover-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/discover-light.png"><img src="docs/images/screenshots/android/discover-light.png" width="28%" alt="Android 新发现"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/artist-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/artist-light.png"><img src="docs/images/screenshots/android/artist-light.png" width="28%" alt="Android 歌手主页"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/nowplaying-light.png"><img src="docs/images/screenshots/android/nowplaying-light.png" width="28%" alt="Android 正在播放"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/lyrics-light.png"><img src="docs/images/screenshots/android/lyrics-light.png" width="28%" alt="Android 同步歌词"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/profile-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/profile-light.png"><img src="docs/images/screenshots/android/profile-light.png" width="28%" alt="Android 我的与插件中心"></picture>
</div>

### Web / PWA

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/workbench-hero-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/workbench-hero-light.png"><img src="docs/images/screenshots/web/workbench-hero-light.png" width="48%" alt="Web 主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/nowplaying-lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/nowplaying-lyrics-light.png"><img src="docs/images/screenshots/web/nowplaying-lyrics-light.png" width="48%" alt="Web 正在播放与歌词"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/coverflow-stage-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/coverflow-stage-light.png"><img src="docs/images/screenshots/web/coverflow-stage-light.png" width="48%" alt="Web Cover Flow"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/report-overview-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/report-overview-light.png"><img src="docs/images/screenshots/web/report-overview-light.png" width="48%" alt="Web 听歌报告"></picture>
</div>

### iPad

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/home-light.png"><img src="docs/images/screenshots/ipad/home-light.png" width="48%" alt="iPad 主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/nowplaying-light.png"><img src="docs/images/screenshots/ipad/nowplaying-light.png" width="48%" alt="iPad 正在播放"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/coverflow-light.png"><img src="docs/images/screenshots/ipad/coverflow-light.png" width="48%" alt="iPad Cover Flow"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/library-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/library-light.png"><img src="docs/images/screenshots/ipad/library-light.png" width="48%" alt="iPad 音乐库"></picture>
</div>

### iPod touch & Apple Watch

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/touch/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/touch/home-light.png"><img src="docs/images/screenshots/touch/home-light.png" width="23%" alt="iPod touch 主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/touch/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/touch/nowplaying-light.png"><img src="docs/images/screenshots/touch/nowplaying-light.png" width="23%" alt="iPod touch 歌词"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/watch/player-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/watch/player-light.png"><img src="docs/images/screenshots/watch/player-light.png" width="23%" alt="Apple Watch 播控"></picture>
</div>

---

<h2 id="核心特性">核心特性</h2>

- **统一视觉与液态玻璃材质**：全端自适应深浅双色主题，动态背景取色与对比度护字。
- **逐字同步歌词与桌面歌词**：支持 YRC / KRC / TTML / LRC 逐字进度变色、双语翻译、景深聚焦与悬浮桌面歌词。
- **可扩展插件沙盒**：支持去中心化社区插件发现、SHA-256 校验与本地隔离运行，兼容 `.codaplugin`、`.qplug` 与洛雪脚本。
- **3D Cover Flow 与多维浏览**：支持 3D 封面流、全幅歌手与专辑详情页、跨源聚合搜索与听歌报告。
- **开放跨端同步**：通过 `/api/sync` 同步播放列表、收藏与偏好设置，打通桌面、移动、手表与轻应用。

---

<h2 id="支持平台">支持平台</h2>

| 平台 | 目录 | 技术栈 | 状态 |
| --- | --- | --- | --- |
| 核心引擎 & 桥接服务 | `core/`、`server/` | TypeScript / Rust (QuickJS) / Node.js | ✅ 已发布 |
| **Web / PWA** | `clients/web/` | React 19 + Vite + WebGL2 | ✅ 已发布 |
| **Windows** | `clients/windows/` | [Rust + Win32 原生播放器与离线安装器](docs/WINDOWS_MIGRATION.md) | 迁移验证中，v0.1.16 使用 WPF |
| **Linux** | `clients/linux/` | GTK4 + Libadwaita + GStreamer | ✅ 已发布 |
| **Android & Wear OS** | `clients/android/` | Kotlin + Jetpack Compose + Media3 | ✅ 已发布 |
| **Apple 全端** | `apple/` | SwiftUI (iOS 15+ / iPadOS / macOS / watchOS) | ✅ 已发布 |
| **小程序** | `miniapps/{wechat,alipay,douyin}/` | 微信 / 支付宝 / 抖音原生小程序 | ✅ 已发布 |
| **轻应用** | `miniapps/{quickapp,harmonyos-atomic}/` | 快应用 / 鸿蒙元服务 ArkTS | ✅ 已发布 |

---

<h2 id="本地开发">本地开发</h2>

```text
Coda-Omni/
├── core/        # 共享核心算法与协议规范
├── server/      # Rust (bridge-rs/) 与 Node.js (bridge/) 桥接服务
├── apple/       # iOS / iPadOS / iPod touch / macOS / watchOS
├── clients/     # web / windows / linux / android (含 wear)
├── miniapps/    # wechat / alipay / douyin / quickapp / harmonyos-atomic
├── tools/       # 门禁检查、图标与截图渲染、多端打包脚本
└── docs/        # 架构、设计系统、插件协议与构建文档
```

```bash
# 安装依赖并启动本地服务与 Web 端（需 Node.js >= 20、Python >= 3.10、Rust >= 1.80）
npm install
npm run dev

# 启动 Rust 桥接引擎
cargo run --release --manifest-path server/bridge-rs/Cargo.toml

# 运行全仓门禁、类型检查、测试与构建
npm run check
```

各原生端详细编译方式见 [docs/BUILD.md](docs/BUILD.md)，工程规范见 [docs/CONVENTIONS.md](docs/CONVENTIONS.md)。

---

## 许可证

本项目采用 **[PolyForm Noncommercial License 1.0.0](LICENSE)** 发布，仅限非商业使用。第三方组件与隐私说明请参阅 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) 与 [PRIVACY.md](PRIVACY.md)。

---

<p align="center">
  <a href="https://www.star-history.com/#Matrtex/Coda-Omni&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Matrtex/Coda-Omni&amp;type=Date&amp;theme=dark">
      <img src="https://api.star-history.com/svg?repos=Matrtex/Coda-Omni&amp;type=Date" alt="Star History">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://github.com/Matrtex/Coda-Omni/graphs/contributors">
    <img src="https://contrib.rocks/image?repo=Matrtex/Coda-Omni" alt="Contributors">
  </a>
</p>
