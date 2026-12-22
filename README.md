<div align="center">
  <img src="docs/images/logo-squircle.png" width="108" height="108" alt="Coda-Omni 应用图标">

  <h1>Coda-Omni</h1>
  <h3>好的音乐，没有“围墙”。</h3>
  <p>面向 Web、Windows、Linux、Android、Wear OS、iOS、iPadOS、iPod touch、macOS、watchOS、全平台小程序与原生轻应用的全端纯原生音乐播放器。</p>

  <p>
    <a href="docs/ARCHITECTURE.md"><img alt="全平台" src="https://img.shields.io/badge/全平台-Apple_·_Android_·_桌面_·_Web_·_小程序-34424F?style=flat-square"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/Matrtex/Coda-Omni?style=flat-square&amp;color=27796C"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/check.yml"><img alt="Check Status" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/check.yml?branch=main&amp;style=flat-square&amp;label=Check"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/build-native-platforms.yml"><img alt="Native CI" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/build-native-platforms.yml?branch=main&amp;style=flat-square&amp;label=Native%20CI"></a>
    <a href="docs/PLUGIN_PROTOCOL.md"><img alt="扩展协议" src="https://img.shields.io/badge/扩展-多平台原生适配_·_.codaplugin_·_LX-0F766E?style=flat-square"></a>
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
    <a href="docs/PLUGIN_PROTOCOL.md">扩展协议</a>
  </p>

  <br>

  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/home-light.png"><img src="docs/images/screenshots/windows/home-light.png" width="90%" alt="Coda-Omni Windows 纯原生桌面端实机主页"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/home-light.png"><img src="docs/images/screenshots/ios/home-light.png" width="23%" alt="Coda-Omni iPhone 推荐主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/nowplaying-light.png"><img src="docs/images/screenshots/ios/nowplaying-light.png" width="23%" alt="Coda-Omni iPhone 逐字进度歌词页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/coverflow-light.png"><img src="docs/images/screenshots/ios/coverflow-light.png" width="23%" alt="Coda-Omni iPhone 3D Cover Flow"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ios/plugins-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ios/plugins-light.png"><img src="docs/images/screenshots/ios/plugins-light.png" width="23%" alt="Coda-Omni iPhone 平台与扩展中心"></picture>
  <p><sub>Windows 纯原生桌面旗舰端实机截图（账号个人信息已脱敏）与原生移动端生态预览 · 随 GitHub 深浅模式自动切换</sub></p>
</div>

---

> **合规与开源声明**：
> 1. **干净室纯原生实现**：本项目从零独立编写全平台原生 UI 与音频管线（零 Electron / WebView 套壳），未复制任何受 AGPL / GPL 约束的外部源码或商业素材。
> 2. **纯插件零内置架构**：主仓库严格不包含任何商业音乐平台代码、商业 API 地址、硬编码插件源网址或商业平台图标，开箱即作为纯净本地无损音乐播放器使用。在线声源通过去中心化开放社区协议（`topic:coda-omni-plugin`）自动发现或用户手动导入 `.codaplugin` / `.qplug` / 洛雪 `globalThis.lx` 扩展，经首次确认与 SHA-256 校验后在设备本地隔离沙盒（QuickJS / JavaScriptCore / Bridge）运行，随时支持一键卸载；**严禁破解 VIP 付费锁、绕过 DRM 加密或人机校验**。
> 3. **严禁商用**：本项目采用 **[PolyForm Noncommercial License 1.0.0](LICENSE)**，严格禁止一切直接或间接的商业使用，永无广告、内购或第三方追踪 SDK。

---

<h2 id="界面预览">Windows 原生旗舰桌面端（.NET 10 WPF + GPU 液态折光着色器）</h2>

零 WebView2 / Electron 封装的纯原生 WPF 旗舰客户端，内嵌单文件 Rust 桥接引擎（`coda-bridge.exe`），搭载自定义 HLSL 实时光学折射着色器、全应用深浅单一参数 `LiquidGlassSurface` 与 `AdaptiveContrast` 动态背景对比度自适应组件、120fps 离屏缓存大屏动效、纯原生硬件加速 3D `Cover Flow 封面流`、对标网易云 / QQ 音乐的原生液态玻璃托盘右键菜单与无底框液态水波进度桌面歌词。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/home-light.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/home-dark.png"><img src="docs/images/screenshots/windows/home-dark.png" width="48%" alt="Coda-Omni Windows 原生深浅双色主页"></picture>
  &nbsp;
  <img src="docs/images/screenshots/windows/lyrics-dark.png" width="48%" alt="Coda-Omni Windows 沉浸式正在播放与同步歌词舞台">
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/coverflow-light.png"><img src="docs/images/screenshots/windows/coverflow-light.png" width="48%" alt="Coda-Omni Windows 原生 3D Cover Flow 封面流"></picture>
  &nbsp;
  <img src="docs/images/screenshots/windows/search-dark.png" width="48%" alt="Coda-Omni Windows 聚合搜索与动态随机热词探索">
  <p><sub>上：Windows 原生主页（深色黑曜水晶 / 浅色晶透银雾折光胶囊与单行渐隐货架） · 沉浸式封面流光与逐字进度同步歌词大屏 ｜ 下：纯原生 WPF 3D Cover Flow 镜像倒影封面流 · 按平台实时随机音乐热词与全量单曲/歌手/专辑浏览页</sub></p>
</div>

## Android 15 原生旗舰移动端（Jetpack Compose + OriginOS 7 物理液态玻璃）

纯原生 Kotlin + Jetpack Compose + Media3 + 本地 QuickJS 隔离沙盒实现，搭载 Android 13+ **AGSL 深浅双模式实时物理液态玻璃着色器**（轻透空间模糊 + 紧凑外缘光学倒角折射 + 1dp 纤锐 45° 斜角边缘光 + 点触弥散光）、全端统一 Apple SF Symbols 符号体系、Apple Music 同款全幅沉浸歌手详情头图、极简 **`3 + 1`（主页 · 新发现 · 我的 + 搜索球）** 悬浮底栏、水状黏性 Metaball 播放功能展开球以及去中心化社区插件按需一键下载。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/home-light.png"><img src="docs/images/screenshots/android/home-light.png" width="28%" alt="Coda-Omni Android 主页与 3+1 液态玻璃底栏"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/discover-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/discover-light.png"><img src="docs/images/screenshots/android/discover-light.png" width="28%" alt="Coda-Omni Android 新发现与多源探索"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/artist-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/artist-light.png"><img src="docs/images/screenshots/android/artist-light.png" width="28%" alt="Coda-Omni Android 全幅沉浸歌手详情与物理液态玻璃按钮"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/nowplaying-light.png"><img src="docs/images/screenshots/android/nowplaying-light.png" width="28%" alt="Coda-Omni Android 正在播放无损流光舞台"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/lyrics-light.png"><img src="docs/images/screenshots/android/lyrics-light.png" width="28%" alt="Coda-Omni Android 进度同步逐字歌词舞台"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/profile-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/profile-light.png"><img src="docs/images/screenshots/android/profile-light.png" width="28%" alt="Coda-Omni Android 我的个人资产与去中心化插件中心"></picture>
  <p><sub>上：Android 15 原生主页（7 平台插件 Logo + 3+1 实时折射底栏与播放胶囊） · 1:1 桌面级「新发现」 · Apple Music 同款全幅沉浸歌手页（零底缝渐隐 + 统一光学液态玻璃浮球） ｜ 下：无损流光正在播放 · 逐字进度景深歌词大屏 · 「我的」个人资产与开放社区插件中心（随 GitHub 深浅模式自动切换）</sub></p>
</div>

## Web / PWA 原生客户端（浏览器实机效果）

全端统一设计语言在现代浏览器中的原生实现（React 19 + WebGL2 液态玻璃 + 双轨 Crossfade 音频引擎），支持离线 PWA 安装、3D Cover Flow 封面舞台、30 天听歌报告导出分享卡片与全平台扫码账号同步。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/workbench-hero-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/workbench-hero-light.png"><img src="docs/images/screenshots/web/workbench-hero-light.png" width="48%" alt="Coda-Omni Web 工作台主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/nowplaying-lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/nowplaying-lyrics-light.png"><img src="docs/images/screenshots/web/nowplaying-lyrics-light.png" width="48%" alt="Coda-Omni Web 全屏正在播放与同步歌词"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/coverflow-stage-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/coverflow-stage-light.png"><img src="docs/images/screenshots/web/coverflow-stage-light.png" width="48%" alt="Coda-Omni Web 3D Cover Flow 封面流"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/report-overview-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/report-overview-light.png"><img src="docs/images/screenshots/web/report-overview-light.png" width="48%" alt="Coda-Omni Web 听歌报告与 24 小时分布"></picture>
  <p><sub>上：Web 原生主页工作台 · 全屏流光与同步歌词 ｜ 下：Web 3D 镜像倒影 Cover Flow · 24 小时听歌节奏分布与分享卡片</sub></p>
</div>

## iPad 原生客户端（大屏双栏与 3D 封面流）

针对 iPadOS 宽屏与分屏深度适配侧边导航栏、单行水平渐隐货架、点击 `>` 展开完整集合页、同心圆角评论排序、弹性音质下拉、手势下拉关闭与 3D Cover Flow，内置 `JavaScriptCore` 本地安全沙盒并随系统浅色/深色外观无缝切换。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/home-light.png"><img src="docs/images/screenshots/ipad/home-light.png" width="48%" alt="Coda-Omni iPad 推荐主页"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/nowplaying-light.png"><img src="docs/images/screenshots/ipad/nowplaying-light.png" width="48%" alt="Coda-Omni iPad 正在播放弹窗"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/coverflow-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/coverflow-light.png"><img src="docs/images/screenshots/ipad/coverflow-light.png" width="48%" alt="Coda-Omni iPad 3D Cover Flow"></picture>
  &nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/ipad/library-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/ipad/library-light.png"><img src="docs/images/screenshots/ipad/library-light.png" width="48%" alt="Coda-Omni iPad 音乐库与听歌报告"></picture>
  <p><sub>上：iPad 宽屏首页推荐 · 全屏正在播放逐字进度歌词弹窗 ｜ 下：3D Cover Flow 立体封面舞台 · 音乐库与累计听歌报告（浅色银白 / 深色深空灰边框）</sub></p>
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

---

<h2 id="全平台原生进度">全平台原生交付矩阵（严禁 Web 套壳）</h2>

全仓每个端均采用所属生态原生 UI 与原生音频框架实现，并通过 `tools/check_repo.py` 强制执行防 WebView 套壳、单文件 600 行红线与全端版本号一致性静态扫描：

| 阶段 | 平台 | 目录 | 技术栈（纯原生） | 交付状态 |
| --- | --- | --- | --- | --- |
| Phase 0 | 共享核心 & 双核桥接引擎 | `core/`、`server/bridge-rs/`、`server/bridge/` | TypeScript + Rust/QuickJS 单文件引擎 + Node.js VM 沙盒 | ✅ 已交付（核心 8 项 + Rust 13 项 + Bridge 3 项测试通过） |
| Phase 1 | **Web 端（含 PWA）** | `clients/web/` | React 19 + Vite + WebGL2 液态玻璃 + 双轨 Crossfade Audio | ✅ 已交付（生产构建与双色实机截图） |
| Phase 2 | **Windows 桌面端** | `clients/windows/` | .NET 10 WPF + HLSL 物理液态玻璃着色器 + 托盘玻璃菜单 + 水波桌面歌词 | ✅ 已交付（285 项回归测试 + 一键 `.exe` 安装向导） |
| Phase 3 | **Linux 桌面端** | `clients/linux/` | GTK4 + Libadwaita + GStreamer + MPRIS2 D-Bus | ✅ 已交付（6/6 单测 + `.deb` 安装包） |
| Phase 4 | **Android & Wear OS** | `clients/android/` | Kotlin + Jetpack Compose + Media3 + 8 厂商媒体适配 + Wear OS | ✅ 已交付（单测 + APK / Wear APK 自动发版） |
| Phase 5 | **Apple 全端（iOS / iPadOS / iPod touch / macOS / watchOS）** | `apple/` | SwiftUI（下探 iOS 15.0）+ AVPlayer + JavaScriptCore + WatchKit | ✅ 已交付（全端 CI 编译测试 + `.dmg` / `.ipa` 自动发版） |
| Phase 6 | **全平台原生小程序** | `miniapps/{wechat,alipay,douyin}/` | 原生 WXML/AXML/TTML + `BackgroundAudioManager` + 自动派生工具 | ✅ 已交付（主源与派生 40 文件一致及联调单测通过） |
| Phase 7 | **全平台原生轻应用** | `miniapps/{quickapp,harmonyos-atomic}/` | 安卓快应用 `.ux` (`@system.audio`) + 鸿蒙元服务 ArkTS (`AVPlayer` + 桌面卡片) | ✅ 已交付（静态门禁与零套壳校验通过） |

---

<h2 id="核心特性">核心特性</h2>

- **OriginOS 7 / iOS 26 统一物理液态玻璃光学基准**：全端统一采用空间体系轻透模糊（`10–11.5dp`）、紧凑外缘倒角光学折射与微色散、动态透彩增艳及物理级 `1dp` 45° 斜角边缘光（彻底告别 360° 死板白边），搭配点触弥散光与 `AdaptiveContrast` 动态亮度护字，确保深浅双色与多彩封面上文字始终锐利通透。
- **Apple Music 风格进度同步歌词变色**：覆盖 YRC / KRC / AMLL TTML 逐字与标准 LRC 逐行柔焦流光变色、对称高斯景深模糊、滚轮 38% 黄金区阅读聚焦（3.2s 自动回弹）、对唱分栏、双语翻译、罗马音及 `±0.5s` 偏移微调。
- **纯插件按需下载 + 跨端隔离沙盒**：主程序零内置商业平台，零法律与合规包袱；用户连接外部插件分发源（如独立部署的插件 Hub 或开源订阅源）后可按需点击下载目标平台插件包至本机沙盒运行（Windows/Linux/Web/小程序走 `coda-bridge`，Android 走本机 QuickJS，Apple 走本机 JavaScriptCore），支持 SHA-256 完整性校验、动态图标与一键卸载，同时完整兼容 `.codaplugin`（格式 1）、`.qplug` 与洛雪 `globalThis.lx` 脚本。
- **单行水平渐隐货架与全页深入探索**：所有推荐歌单、精选专辑与搜索热词均支持流畅横向滚动与右侧柔焦渐隐引导，所有带 `>` 的分区标题均可一键展开完整集合视图；搜索页按选中平台实时拉取并随机展示热门搜索词。
- **精细桌面与移动交互**：弹性 6 档音质正下方下拉切换、真实评论总数角标与同心圆角「热门 / 最新」排序、四态动态播放模式图标、鼠标悬停音量区滚轮调音、顶部抓手随手势下拉缩放收起、Windows 液态玻璃系统托盘菜单与无底框液态水波桌面歌词。
- **3D Cover Flow 与开放跨端同步**：支持镜像倒影 3D 封面舞台、30 天听歌报告统计、高清 PNG 分享卡片，并通过 `/api/sync` 开放快照打通桌面、手机、手表、小程序与轻应用。

---

<h2 id="本地运行与门禁检查">本地运行与仓库结构</h2>

### 目录总览

```text
Coda-Omni/
├── core/        # 零平台依赖核心算法与协议规范（@coda-omni/core）
├── server/      # 双实现跨端桥接网关（Rust 单文件引擎 bridge-rs/ 与 Node.js 沙盒 bridge/）
├── apple/       # Apple 全端纯原生工程（iOS / iPadOS / iPod touch / macOS / watchOS + AppIcon 资源）
├── clients/     # 非 Apple 纯原生客户端（web / windows / linux / android 含 wear）
├── miniapps/    # 全平台原生小程序与轻应用（wechat / alipay / douyin / quickapp / harmonyos-atomic）
├── tools/       # 图标生成（make_icon.py）、硬件外壳渲染（frame_screenshots.py）、小程序派生、全平台打包与静态门禁（check_repo.py）
└── docs/        # 工程规范、架构设计、设计系统、扩展契约、多端构建手册及双主题展示素材（images/）
```

### 快速启动（核心联调：Node.js >= 20、Python >= 3.10、Rust >= 1.80）

```bash
# 1. 安装工作区依赖
npm install

# 2. 启动插件桥接服务（4318）与原生 Web 端（5173）
npm run dev

# 或运行轻量 Rust 桥接引擎（纯插件零内置 + QuickJS 隔离沙盒）
cargo run --release --manifest-path server/bridge-rs/Cargo.toml
```

### 自动化门禁、图标生成与多端构建

```bash
# 全仓静态门禁（含目录边界、600 行红线、防 WebView 套壳、全端版本号校验、小程序派生一致性）+ 类型检查 + 单测 + Web 构建
npm run check

# 一键重新生成 docs/images/logo-squircle.png 与全端高清「破界飞跃双音」应用图标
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
