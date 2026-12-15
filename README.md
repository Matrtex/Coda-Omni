<div align="center">
  <img src="docs/images/logo-squircle.png" width="108" height="108" alt="Coda-Omni 应用图标">

  <h1>Coda-Omni</h1>
  <h3>好的音乐，没有“围墙”。</h3>
  <p>面向 Web、Windows、Linux、Android、Wear OS、iOS、iPadOS、iPod touch、macOS、watchOS、全平台小程序与原生轻应用的全端原生音乐播放器宿主。</p>

  <p>
    <a href="docs/ARCHITECTURE.md"><img alt="全平台" src="https://img.shields.io/badge/全平台-Apple_·_Android_·_桌面_·_Web_·_小程序-34424F?style=flat-square"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/Matrtex/Coda-Omni?style=flat-square&amp;color=27796C"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/check.yml"><img alt="Check Status" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/check.yml?branch=main&amp;style=flat-square&amp;label=Check"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/build-native-platforms.yml"><img alt="Native CI" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/build-native-platforms.yml?branch=main&amp;style=flat-square&amp;label=Native%20CI"></a>
    <a href="docs/PLUGIN_PROTOCOL.md"><img alt="插件兼容" src="https://img.shields.io/badge/扩展-兼容_.codaplugin_与_LX_脚本-0F766E?style=flat-square"></a>
    <a href="LICENSE"><img alt="非商业使用协议 · 禁止商用" src="https://img.shields.io/badge/许可协议-严禁任何形式商用-B45309?style=flat-square"></a>
  </p>

  <p>
    <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><strong>下载客户端</strong></a> ·
    <a href="#界面预览">界面预览</a> ·
    <a href="#全平台原生进度">全平台矩阵</a> ·
    <a href="#核心特性">核心特性</a> ·
    <a href="#本地运行与门禁检查">本地开发</a> ·
    <a href="docs/BUILD.md">多端构建</a> ·
    <a href="docs/CONVENTIONS.md">工程规范</a> ·
    <a href="docs/PLUGIN_PROTOCOL.md">插件协议</a>
  </p>

  <br>

  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/workbench-hero-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/workbench-hero-light.png"><img src="docs/images/screenshots/web/workbench-hero-light.png" width="90%" alt="Coda-Omni Web 工作台"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/home-light.png"><img src="docs/images/screenshots/ios/home-light.png" width="23%" alt="Coda-Omni iPhone 推荐主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/nowplaying-light.png"><img src="docs/images/screenshots/ios/nowplaying-light.png" width="23%" alt="Coda-Omni iPhone 逐字歌词页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/coverflow-light.png"><img src="docs/images/screenshots/ios/coverflow-light.png" width="23%" alt="Coda-Omni iPhone 3D Cover Flow"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/plugins-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/plugins-light.png"><img src="docs/images/screenshots/ios/plugins-light.png" width="23%" alt="Coda-Omni iPhone 插件与跨端同步"></picture>
  <p><sub>Web / 桌面端与原生 iPhone / iPad / iPod touch / Apple Watch / Windows 实机截图 · 随 GitHub 深浅模式自动切换银白/深空灰 MacBook Pro、iPad 与 iPod touch、冰川蓝/深空灰 iPhone 及原色钛银/深空黑 Apple Watch Ultra · 纯净离线示范曲库渲染，零内置商业音乐平台插件</sub></p>
</div>

---

> **纯净与合规声明**：
> 1. **干净室独立实现**：本项目为参考现代音乐客户端交互理念、从零独立编写的全平台原生实现，未复制任何受 AGPL / GPL 约束的外部源码或素材。
> 2. **零内置平台 / 不发布插件**：Coda-Omni 仅为纯净音乐播放器宿主，**不内置、不预置、不发布任何第三方商业音乐平台插件或插件源**。用户可自行导入兼容的 `.codaplugin`（格式 1）插件包或洛雪 `globalThis.lx` 脚本；未安装插件时亦可直接导入本地音频与歌词离线聆听。
> 3. **严禁商用**：本项目采用 **[PolyForm Noncommercial License 1.0.0](LICENSE)**，严格禁止一切直接或间接的商业使用。

---

<h2 id="界面预览">液态玻璃视效、逐字歌词、3D Cover Flow 与插件沙盒</h2>

Web / PWA 工作台采用 React 19 + WebGL2 光学液态玻璃引擎构建，实时提取专辑封面四色呼吸流光，支持 LRC / YRC / AMLL TTML 逐字渐变高亮、3D 镜像倒影 Cover Flow、24 小时听歌节奏分布与高清 PNG 分享卡片导出，并统一对接自托管 `@coda-omni/bridge` 插件沙盒。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/nowplaying-lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/nowplaying-lyrics-light.png"><img src="docs/images/screenshots/web/nowplaying-lyrics-light.png" width="48%" alt="全屏正在播放与逐字渐变歌词"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/coverflow-stage-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/coverflow-stage-light.png"><img src="docs/images/screenshots/web/coverflow-stage-light.png" width="48%" alt="3D Cover Flow 封面流"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/report-overview-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/report-overview-light.png"><img src="docs/images/screenshots/web/report-overview-light.png" width="48%" alt="听歌报告与 24 小时分布"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/plugins-sandbox-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/plugins-sandbox-light.png"><img src="docs/images/screenshots/web/plugins-sandbox-light.png" width="48%" alt="插件中心与洛雪兼容沙盒"></picture>
  <p><sub>上：正在播放四色流光与逐字卡拉OK同步歌词 · 3D 镜像倒影 Cover Flow ｜ 下：24 小时听歌节奏分布与分享卡片 · `.codaplugin` 与洛雪脚本沙盒中心</sub></p>
</div>

## iPad 原生客户端（大屏双栏与 3D 封面流）

针对 iPadOS 宽屏与分屏深度适配侧边导航栏、本地离线曲库、音乐库统计报告与手势 Cover Flow，内置 `JavaScriptCore` 本地安全沙盒并随系统浅色/深色外观无缝切换。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/home-light.png"><img src="docs/images/screenshots/ipad/home-light.png" width="48%" alt="Coda-Omni iPad 推荐主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/nowplaying-light.png"><img src="docs/images/screenshots/ipad/nowplaying-light.png" width="48%" alt="Coda-Omni iPad 正在播放弹窗"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/coverflow-light.png"><img src="docs/images/screenshots/ipad/coverflow-light.png" width="48%" alt="Coda-Omni iPad 3D Cover Flow"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/library-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/library-light.png"><img src="docs/images/screenshots/ipad/library-light.png" width="48%" alt="Coda-Omni iPad 音乐库与听歌报告"></picture>
  <p><sub>上：iPad 宽屏首页推荐 · 全屏正在播放逐字歌词弹窗 ｜ 下：3D Cover Flow 立体封面舞台 · 音乐库与累计听歌报告（浅色银白 / 深色深空灰边框）</sub></p>
</div>

## iPod touch 经典专版（iOS 15.0+）与 Apple Watch 独立伴侣端

面向第 7 代 iPod touch 4 英寸紧凑屏幕与低内存设备进行流光渲染降级，并独立构建 watchOS 9+ 腕表原生 `AVPlayer` 音频流客户端，支持数码表冠调音、同步歌词与 Bridge 歌单直连。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/touch/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/touch/home-light.png"><img src="docs/images/screenshots/touch/home-light.png" width="23%" alt="Coda-Omni iPod touch 首页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/touch/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/touch/nowplaying-light.png"><img src="docs/images/screenshots/touch/nowplaying-light.png" width="23%" alt="Coda-Omni iPod touch 歌词页"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/watch/player-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/watch/player-light.png"><img src="docs/images/screenshots/watch/player-light.png" width="23%" alt="Coda-Omni Apple Watch 原生播控"></picture>
  <p><sub>左起：iPod touch 紧凑主页 · iPod touch 逐字歌词页（经典银白 / 深空灰机身） ｜ 右：Apple Watch 原生腕表播控与同步歌词（原色钛银 / 深空黑表壳）</sub></p>
</div>

## Windows 原生桌面端（.NET 10 WPF + DWM Acrylic/Mica）

零 WebView2 / Electron 封装的纯原生 WPF 桌面客户端，接入系统底层 DWM Mica 半透明质感、硬件媒体键与独立透明桌面歌词悬浮窗，完整覆盖本地导入、逐字/双语歌词微调、评论查看与开放跨端同步。

<div align="center">
  <img src="docs/images/screenshots/windows/home-dark.png" width="48%" alt="Coda-Omni Windows 原生主页">
  &nbsp;
  <img src="docs/images/screenshots/windows/lyrics-dark.png" width="48%" alt="Coda-Omni Windows 同步歌词与评论">
  <p><sub>左：Windows 原生本地曲库与插件聚合推荐主页 ｜ 右：多格式逐字双语同步歌词、时间轴偏移微调与听友评论</sub></p>
</div>

---

<h2 id="全平台原生进度">全平台原生交付矩阵（严禁 Web 套壳）</h2>

全仓每个端均采用所属生态原生 UI 与原生音频框架实现，并通过 `tools/check_repo.py` 强制执行防 WebView 套壳静态扫描：

| 阶段 | 平台 | 目录 | 技术栈（纯原生） | 交付状态 |
| --- | --- | --- | --- | --- |
| Phase 0 | 共享核心 & 插件桥接 | `core/`、`server/bridge/` | TypeScript + Node.js VM 隔离沙盒 | ✅ 已交付（单测与门禁通过） |
| Phase 1 | **Web 端（含 PWA）** | `clients/web/` | React 19 + Vite + WebGL2 液态玻璃 + Web Audio API | ✅ 已交付（生产构建与双色实机截图） |
| Phase 2 | **Windows 桌面端** | `clients/windows/` | .NET 10 WPF + DWM Acrylic/Mica + 桌面歌词窗 | ✅ 已交付（18 项回归测试 + 原生截图） |
| Phase 3 | **Linux 桌面端** | `clients/linux/` | GTK4 + Libadwaita + GStreamer + MPRIS2 D-Bus | ✅ 已交付（字节码校验与核心单测通过） |
| Phase 4 | **Android & Wear OS** | `clients/android/` | Kotlin + Jetpack Compose + Media3 + Compose for Wear OS | ✅ 已交付（4/4 单测 + APK/Wear 包体 CI 通过） |
| Phase 5 | **Apple 全端（iOS / iPadOS / iPod touch / macOS / watchOS）** | `apple/` | SwiftUI（下探 iOS 15.0 兼容 iPod touch 7 代）+ AVPlayer + JavaScriptCore + WatchKit | ✅ 已交付（全端 CI 编译测试 + 模拟器真机截图） |
| Phase 6 | **全平台原生小程序** | `miniapps/{wechat,alipay,douyin}/` | 原生 WXML/AXML/TTML + `BackgroundAudioManager` + 自动派生工具 | ✅ 已交付（主源与派生一致性及联调单测通过） |
| Phase 7 | **全平台原生轻应用** | `miniapps/{quickapp,harmonyos-atomic}/` | 安卓快应用 `.ux` (`@system.audio`) + 鸿蒙元服务 ArkTS (`AVPlayer` + 桌面卡片) | ✅ 已交付（静态门禁与零套壳校验通过） |

---

<h2 id="核心特性">核心特性</h2>

- **通透的 4px 设计语言与液态玻璃材质**：Web 端接入 MIT 开源 WebGL2 液态玻璃组件（支持全屏液态波浪深浅切换），Windows 端使用原生 DWM Acrylic/Mica，Linux 端使用 Libadwaita，Apple 端使用 SwiftUI Material 并针对 iPod touch 7 代（4 英寸 320pt / 2GB 内存）做紧凑与低开销流光降级。
- **每张封面都是一种颜色**：离屏量化算法实时提取专辑封面四色流光色板，驱动全屏正在播放页多层呼吸渐变背景与主窗口微环境光。
- **逐字同步歌词引擎**：支持标准 LRC、网易云 YRC、AMLL TTML 逐字渐变扫字高亮、对唱左右分栏、双语翻译、罗马音显示、片头制作人员自动过滤及 `±0.5s` 歌词时间轴微调。
- **3D Cover Flow 封面流**：带镜像倒影的 3D 封面翻阅舞台（Web 与 Apple 横屏原生均支持），支持滚轮/手势与方向键切换。
- **完整插件沙盒互操作**：支持上传 `.codaplugin`（ZIP 校验 + SHA-256）、挂载本机开发目录、订阅用户自定义插件源 JSON、导入洛雪 `globalThis.lx` 音源脚本；内置独立 Cookie 罐、4 MB 隔离存储、`hosts` 域名白名单及 `Range` 断点流代理；Apple 端提供原生 `JavaScriptCore` 本地沙盒。
- **离线本地曲库与听歌报告**：支持本地音频/歌词离线导入与播放统计，Web 端支持一键导出高清 PNG 分享卡片。
- **开放跨端同步**：通过 `@coda-omni/bridge` 快照接口与 JSON 导入导出替代封闭生态云同步，贯通桌面、移动、手表、小程序与轻应用。

---

<h2 id="本地运行与门禁检查">本地运行与仓库结构</h2>

### 目录总览

```text
Coda-Omni/
├── core/        # 零平台依赖核心算法与协议规范（@coda-omni/core）
├── server/      # 本地/自托管插件桥接网关与流代理（server/bridge）
├── apple/       # Apple 全端纯原生工程（iOS / iPadOS / iPod touch / macOS / watchOS + AppIcon 资源）
├── clients/     # 非 Apple 纯原生客户端（web / windows / linux / android 含 wear）
├── miniapps/    # 全平台原生小程序与轻应用（wechat / alipay / douyin / quickapp / harmonyos-atomic）
├── tools/       # 全端高清图标生成（make_icon.py）、硬件外壳渲染（frame_screenshots.py）、小程序派生与静态门禁（check_repo.py）
└── docs/        # 工程规范、架构设计、设计系统、插件契约、多端构建手册及双主题展示素材（images/）
```

### 快速启动（核心联调：Node.js >= 20、Python >= 3.10）

```bash
# 1. 安装工作区依赖
npm install

# 2. 启动插件桥接服务（4318）与原生 Web 端（5173）
npm run dev
```

### 自动化门禁、图标生成与多端构建

```bash
# 全仓静态门禁（含目录边界、600 行红线、防 WebView 套壳、小程序派生一致性）+ 类型检查 + 单测 + Web 构建
npm run check

# 一键重新生成 docs/images/logo-squircle.png 与 Apple / Android / Windows / Linux / Web / 轻应用高清应用图标
python tools/make_icon.py

# 为多平台实机原始截图批量渲染双色硬件外壳（MacBook Pro / iPhone / iPad / iPod touch / Watch / Windows）
python tools/frame_screenshots.py <raw_screenshots_dir>

# 从微信主源自动派生支付宝与抖音原生小程序
python tools/build_miniapp_targets.py
```

各原生桌面、移动、手表、小程序与轻应用的详细编译步骤请参阅 [docs/BUILD.md](docs/BUILD.md)。

---

## 致谢与许可证

本项目原创与修改部分以 **[PolyForm Noncommercial License 1.0.0](LICENSE)** 发布：允许个人学习、研究与非商业使用，**严禁任何形式的商业用途**。第三方组件声明与许可详情请参阅 [LICENSE](LICENSE)、[PRIVACY.md](PRIVACY.md) 与 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。

---

<p align="center">
  <a href="https://www.star-history.com/#Matrtex/Coda-Omni&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Matrtex/Coda-Omni&amp;type=Date&amp;theme=dark">
      <img src="https://api.star-history.com/svg?repos=Matrtex/Coda-Omni&amp;type=Date" alt="Matrtex/Coda-Omni Star 趋势">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://github.com/Matrtex/Coda-Omni/graphs/contributors">
    <img src="https://contrib.rocks/image?repo=Matrtex/Coda-Omni" alt="Coda-Omni 贡献者">
  </a>
</p>
