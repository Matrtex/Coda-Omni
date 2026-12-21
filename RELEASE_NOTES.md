## Coda-Omni 0.1.0

### 简体中文
- **全平台视觉与交互深度统一（iOS / iPadOS / iPod touch / macOS / watchOS / Android / Wear OS / Windows / Linux / Web / 小程序）**：
  - **统一深浅双套液态玻璃单一光学基准**：全应用所有液态玻璃组件（悬浮播放胶囊、歌单/精选卡片播放按钮、居中 3 秒轻提示、右侧播放列表抽屉、音质弹性切换浮层、系统托盘菜单与进度水珠）共享唯一深色烟熏黑曜石与浅色 iPadOS 26 双区折光参数，零黑边、零独立参数漂移；全端焕新「破界飞跃双音」连续曲率应用图标。
  - **动态背景亮度检测与自适应对比度组件 (`AdaptiveContrast`)**：默认在深色/彩色光幕下保持纯净白字；当专辑封面或浅色界面背景偏白时自动微调前景文字、评论列表、输入框、待播队列与未登录引导按钮至高对比墨色体系，杜绝白底白字。
  - **Apple Music 风格进度同步歌词变色与景深聚焦**：Windows、Web、Apple 与 Android 全端支持逐字（YRC / KRC / TTML）与标准 LRC 行内柔焦流光推进变色、对称向外高斯景深模糊、手动滚轮 38% 黄金区阅读聚焦与 3.2 秒自动回弹。
  - **开箱即用内置多平台合规适配与 Rust 轻量桥接引擎 (`server/bridge-rs/`)**：内置网易云音乐、QQ 音乐、哔哩哔哩音乐、酷狗音乐、Apple 音乐发现五大合规公开适配器与本地离线无损播放；新增 QQ 音乐官方 QQ 互联 OAuth2 + 微信开放平台双通道扫码登录、网易云/QQ/B 站真实头像与个人专属每日推荐歌单同步；完整保留 `.codaplugin` / `.qplug` / 洛雪 `globalThis.lx` 高级扩展沙盒。
  - **全新高频交互与随机发现体验**：单行水平轮播货架（支持滚轮横滑、纵向防误触锁与右侧柔焦渐隐引导）、全页带 `>` 区块标题（含我的歌单、推荐歌单、为你精选、为你挑选、热门唱片、单曲、歌手、专辑与歌手主页分区）均可一键进入完整集合浏览页、按平台动态随机拉取热门音乐搜索词与随机探索推荐（支持一键「↻ 换一批」与横向渐隐滚动）、卡片独立液态玻璃播放按钮与三柱律动声波、音质胶囊正下方 6 档弹性下拉切换、真实评论总数角标与同心圆角「热门/最新」排序、顶部下拉抓手随鼠标缩放收起、播放模式四态动态图标、鼠标悬停音量条滚轮微调音量。
  - **Windows 旗舰专属增强**：纯原生 WPF 硬件加速 3D `Cover Flow 封面流`（镜像倒影地板、方向键/滚轮翻阅与点击翻转曲目卡）、对标主流体验的原生液态玻璃系统托盘右键菜单（播控、音量滚轮、模式切换、桌面歌词与鼠标穿透锁定）、无底框纯透明液态水波进度桌面歌词、全站零 Win32 蓝框悬停与深浅圆角玻璃右键菜单、120fps GPU 离屏缓存大屏展开动效与全链路切歌并发防串扰保护。

### English
- **Cross-Platform Flagship Visual & Interaction Unification (Apple, Android & Wear OS, Windows, Linux, Web/PWA, Mini-Apps)**:
  - **Single-Spec Light & Dark Liquid Glass Architecture**: Unified optical glass parameters across floating player pill, card play buttons, 3s centered toasts, queue drawer, elastic quality dropdown, tray menu, and crystal progress droplet, paired with the refreshed continuous-curvature app icon set.
  - **Dynamic Background Luminance & Adaptive Contrast Component (`AdaptiveContrast`)**: Defaults to crisp white foreground over dark/colorful stage backdrops and automatically calibrates typography, comments, inputs, queue items, and sidebar auth cards to high-contrast ink whenever the backdrop luminance becomes bright.
  - **Apple Music-Style Progress-Synced Karaoke Lyrics**: Smooth multi-line feathered sweep coloring for both word-timed (YRC/KRC/TTML) and standard LRC lyrics across Windows, Web, Apple, and Android, alongside symmetric depth-of-field blur and scroll-to-focus browsing.
  - **Out-of-the-Box Compliant Multi-Platform Adapters & Rust Lightweight Bridge (`server/bridge-rs/`)**: Built-in public/guest adapters for NetEase Cloud Music, QQ Music (with upgraded dual-channel QQ OAuth2 + WeChat QR login), Bilibili Music, Kugou Music, and Apple Music Discovery, plus local lossless playback and optional `.codaplugin` / `.qplug` / `globalThis.lx` extension sandbox.
  - **Refined Controls, 3D Cover Flow & Randomized Discovery**: Pure native WPF hardware-accelerated 3D Cover Flow with mirror reflections & flip tracklists, horizontal fading shelves with anti-hijack scroll guard, clickable `>` full collection views (songs, artists, albums, playlists), randomized live music hot-search & discovery feed with one-click shuffle, elastic 6-tier quality switcher, compact real comment count badges, 4-state dynamic play-mode icons, drag-down Now Playing dismiss, hover mouse-wheel volume adjustment, theme-aware Liquid Glass context menus & hover states (zero Win32 blue highlights), Windows native Liquid Glass tray menu, borderless liquid-wave desktop lyrics, and race-free track switching.

---

## Coda-Omni 0.0.1

### 简体中文
- **首个全平台原生零套壳音乐播放器宿主里程碑正式发布**：
  - 严格采用干净室独立实现与 **PolyForm Noncommercial License 1.0.0** 非商业许可协议，零内置第三方商业音乐平台插件或版权音源，仅作为标准化开源宿主运行。
  - **共享核心与跨端桥接网关 (`core/`、`server/bridge/`)**：完整实现 `.codaplugin`（格式 1）ZIP 安装包校验（SHA-256）、Node.js VM 安全沙盒、洛雪 `globalThis.lx` 兼容运行时、`Range` 断点流代理及 `/api/sync` 跨端快照同步网关。
  - **Web / PWA 工作台 (`clients/web/`)**：React 19 + Vite + MIT WebGL2 液态玻璃材质、实时专辑封面四色呼吸流光提取、YRC / LRC / AMLL TTML 逐字渐变歌词、3D Cover Flow 封面流、24 小时听歌节奏分布与 PNG 分享卡片导出。
  - **Windows / Linux 桌面原生端**：Windows 采用 .NET 10 WPF + DWM Acrylic/Mica 与独立桌面悬浮歌词窗（支持系统媒体键）；Linux 采用 Python + GTK4 + Libadwaita + GStreamer + MPRIS2 D-Bus。
  - **Android & Wear OS 原生端 (`clients/android/`)**：Kotlin + Jetpack Compose + Media3 `ExoPlayer` 多模块工程，全面兼容手机、平板与独立 Wear OS 腕表端直连歌词播放。
  - **Apple 全生态原生端 (`apple/`)**：纯 SwiftUI + `AVPlayer` + 本地 `JavaScriptCore` 沙盒，下探兼容 **iOS 15.0+（iPod touch 7 代 4 英寸 / 2GB 内存专项优化）**、iPhone、iPadOS、macOS 13+ 与独立 watchOS 9+ 腕表伴侣端。
  - **全平台小程序与原生轻应用 (`miniapps/`)**：微信小程序原生主源码配合自动化派生工具一键同步生成支付宝与抖音小程序（各 25 个源文件），覆盖快应用（QuickApp `.ux`）与鸿蒙元服务（HarmonyOS NEXT ArkTS Stage + 桌面万能卡片）。
- **全端高清图标体系与双色实机视觉规范**：
  - 新增 `tools/make_icon.py` 与 `tools/frame_screenshots.py`，统一生成并配置全端高精 Squircle 应用图标与多架构 `.ipa` / `.dmg` / `.exe` / `.apk` 自动发版产线。

### English
- **Initial Cross-Platform Native Release (Zero-WebView Clean-Room Architecture)**:
  - Released under **PolyForm Noncommercial License 1.0.0** as a pure music player host without any built-in commercial streaming services or copyrighted media sources.
  - **Shared Core & Plugin Bridge**: Standardized `.codaplugin` (format 1) VM sandbox, `globalThis.lx` script compatibility layer, HTTP `Range` stream proxy, and `/api/sync` state synchronization.
  - **Native Desktop, Mobile, Watch & Mini-Apps**: Pure native implementations spanning Web/PWA (React 19 + WebGL2 Liquid Glass), Windows (.NET 10 WPF), Linux (GTK4 + GStreamer), Android & Wear OS (Kotlin + Jetpack Compose + Media3), Apple platforms (SwiftUI + AVPlayer + JavaScriptCore targeting iOS 15+ / iPod touch / iPadOS / macOS / watchOS), WeChat/Alipay/Douyin Mini-Programs, Android QuickApp, and HarmonyOS Atomic Services.
