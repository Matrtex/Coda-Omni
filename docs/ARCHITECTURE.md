# Coda-Omni 全平台原生架构规范

## 1. 核心架构理念
1. **每端独立成家，边界干净利落**：7 个顶层目录严格分工（`core/`、`server/`、`apple/`、`clients/`、`miniapps/`、`tools/`、`docs/`），客户端之间零跨目录源码耦合，所有端仅通过标准 Bridge HTTP 协议与本地原生能力交互。
2. **全端纯原生，零 WebView 套壳**：桌面端（Windows Rust + Win32 / Linux GTK4）、移动端（Android Compose / Apple SwiftUI）、手表端（Wear OS / watchOS）及小程序/元服务全部采用各自平台官方原生 UI 框架与原生音频管线。
3. **单一行为基线（`core/`）**：将领域模型、音质命名、`.codaplugin` 清单校验、LRC/YRC/TTML 逐字歌词解析、队列洗牌、封面主色量化与听歌报告算法沉淀在 `@coda-omni/core`，作为全端对拍基准。
4. **合规开箱多平台与扩展沙盒并行**：通过 `server/bridge-rs/src/providers/` 内置网易云音乐、QQ 音乐（QQ 互联 OAuth2 + 微信双通道扫码）、哔哩哔哩音乐、酷狗音乐、Apple 音乐发现五大合规公开适配器与本地离线无损播放，仅访问公开内容与用户本人合法登录权限（严禁破解 DRM / VIP）；完整保留 `.codaplugin` / `.qplug` / 洛雪 `globalThis.lx` 扩展沙盒作为高级实验室能力。
5. **统一深浅液态玻璃与动态对比度**：全端深色（烟熏黑曜石）与浅色（iPadOS 26 双区折射）各维护唯一一套光学参数基准，并由 `AdaptiveContrast` 动态背景亮度检测组件统一保障高光封面与浅色页面的前景可读性。

---

## 2. 顶层目录与模块地图（10 秒定位指南）

```text
Coda-Omni/
├── core/                           # 跨端共享无平台依赖基准引擎 (@coda-omni/core)
│   └── src/{models,plugin,lyrics,player,color,analytics,design}/
│
├── server/                         # 桥接引擎双实现（同一 HTTP 契约，零业务漂移）
│   ├── bridge-rs/                  # Rust + QuickJS 单文件轻量引擎（供 Windows 内嵌与独立部署）
│   │   └── src/
│   │       ├── lib.rs, main.rs
│   │       ├── domain/             # models.rs · auth_store.rs
│   │       ├── runtime/            # js_runtime · plugin_manager · lx_manager · host_ops · host_net · crypto_host · cookie_jar · zip_util · shims/
│   │       └── http/               # mod.rs（纯路由装配）· plugins · sources · auth · bootstrap · media · proxy · sync
│   └── bridge/                     # Node.js + node:vm 桥接服务 (@coda-omni/bridge)
│       └── src/
│           ├── cli.ts, server.ts   # HTTP 服务入口装配
│           ├── http/requestUtils.ts
│           ├── routes/             # pluginRoutes · mediaRoutes · authRoutes · bootstrapRoutes · proxySyncRoutes
│           ├── runtime/            # pluginHost · hostApi · sandboxBuilder
│           ├── lx/lxRuntime.ts
│           └── installer/zip.ts
│
├── clients/                        # 非 Apple 全平台纯原生客户端
│   ├── web/                        # React 19 + 原生 CSS Design System + PWA
│   │   └── src/
│   │       ├── services/           # audioEngine.ts（双轨 Crossfade）· artworkColor · localAudio · bridge/{http,bootstrap,plugins,media,auth,index}.ts
│   │       ├── state/              # NavigationContext · PlaybackProgressContext（60fps 隔离）· PlaybackContext · AppContext · useBridgeState · useLibraryStore
│   │       ├── components/         # common/ · layout/ · player/ · plugins/{CloudCatalogSection,PlatformAccountsSection,PlatformAuthModal,AdvancedExtensionsPanel}
│   │       ├── pages/              # Home · Explore · Search · CoverFlow · Library · Detail · Report · Plugins · Settings
│   │       ├── styles/             # tokens · layout · controls · cards · surfaces · home · liquid-glass · floating-bar · player · coverflow
│   │       └── vendor/liquid-glass/# 仅保留实际引用的 WebGL2 光学引擎与主题波浪切换原语
│   │
│   ├── windows/                    # Rust 原生播放器、Win32 安装器及 WPF 对照源
│   │   ├── CodaOmni.Windows/
│   │   │   ├── Models/             # MusicModels · LyricModels · AuthModels
│   │   │   ├── Services/
│   │   │   │   ├── Bridge/         # BridgeHttpTransport · BridgeClient · BridgeMediaClient · BridgePluginClient · BridgeAuthClient · BridgeProcessHost
│   │   │   │   ├── Audio/          # NativeAudioEngine
│   │   │   │   ├── Library/        # LocalLibraryService · ShowcaseDemoService
│   │   │   │   └── Platform/       # ArtworkBrushHelper · DwmGlassHelper
│   │   │   ├── Styles/             # CodaTheme · CodaThemeLight · CodaTemplates
│   │   │   ├── ViewModels/         # MainViewModel（按核心/Playback/Library/Auth 四域拆分为 partial）
│   │   │   └── Views/
│   │   │       ├── MainWindow.xaml(.cs)
│   │   │       ├── Shell/          # SidebarView · FloatingPlayerBarView
│   │   │       ├── Pages/          # HomePageView · SearchPageView · LibraryPageView · NowPlayingPageView · ReportPageView · PlatformsPageView
│   │   │       └── Dialogs/        # PlatformAuthDialog · DesktopLyricsWindow
│   │   └── CodaOmni.Windows.Tests/ # 18 项回归与本地 HttpListener 端到端测试
│   │
│   ├── android/                    # Kotlin + Jetpack Compose + Media3 原生端
│   │   ├── shared/                 # 手机与 Wear OS 共享模型、歌词解析、队列与 Bridge 客户端
│   │   ├── app/src/main/kotlin/dev/codaomni/android/
│   │   │   ├── MainActivity.kt     # 精简主壳
│   │   │   ├── playback/           # CodaPlaybackService · OemMediaCompat（全 8 厂商灵动岛/播控适配）· PlaybackCoordinator
│   │   │   └── ui/
│   │   │       ├── components/     # LiquidGlass · FloatingMiniPlayer · LibraryComponents · ArtworkLoader · PlatformAuthDialog
│   │   │       ├── nowplaying/     # NowPlayingScreen · NowPlayingSubPanels
│   │   │       └── screens/        # HomeScreen · SearchScreen · LibraryScreen · PlatformsScreen
│   │   └── wear/                   # Wear OS 手表独立原生端
│   │
│   └── linux/                      # Python + GTK4 + Libadwaita + GStreamer + MPRIS 原生端
│       ├── src/coda_omni_linux/
│       │   ├── app.py              # GTK4 应用外壳与播放协调
│       │   ├── core/               # models.py · bridge_client.py
│       │   ├── media/              # audio_engine.py · mpris_service.py
│       │   └── ui/                 # theme.py · lyrics_window.py · platform_auth_dialog.py · pages/{home,search,lyrics,report,platforms}_page.py
│       └── tests/test_linux_core.py
│
├── apple/                          # Apple 全端纯原生 SwiftUI 工程（iOS 15+ / iPadOS / iPod touch / macOS / watchOS）
│   ├── project.yml                 # XcodeGen 统一工程描述（自动覆盖全部分层子目录）
│   ├── Shared/
│   │   ├── Audio/                  # NativeAudioPlayer · SystemMediaSession（AVAudioSession / NowPlaying / RemoteCommand）
│   │   ├── Library/                # LocalLibraryStore
│   │   ├── Models/                 # MusicModels · LyricParser
│   │   ├── Network/                # BridgeClient · BridgeAuthModels
│   │   ├── Color/                  # ArtworkColorExtractor
│   │   ├── Plugins/                # PluginSandboxRuntime
│   │   └── Demo/                   # ShowcaseSeed
│   ├── CodaOmniApp/
│   │   ├── App/                    # CodaOmniApp · DeviceProfile
│   │   └── Views/
│   │       ├── Shell/              # MainRootView · SidebarView · FloatingMiniBarView · LiquidGlassLensTabBar
│   │       ├── Pages/              # HomeView · SearchView · LibraryView · CoverFlowView
│   │       ├── NowPlaying/         # NowPlayingSheetView · LyricsStageView
│   │       ├── Platforms/          # PlatformsView · PlatformAuthSheetView
│   │       └── Components/         # AppleMusicEditorialShelf · TrackListView · VisualComponents
│   ├── CodaOmniWatch/              # watchOS 原生伴侣端
│   └── Tests/                      # Swift XCTest 单元测试
│
├── miniapps/                       # 全平台原生小程序与轻应用（零 <web-view> 套壳）
│   ├── wechat/                     # 微信小程序原生主源码（utils/{platform,http,auth,api,lyrics,player}.js）
│   ├── alipay/                     # 由 tools/build_miniapp_targets.py 自动派生
│   ├── douyin/                     # 由 tools/build_miniapp_targets.py 自动派生
│   ├── quickapp/                   # 安卓快应用原生 .ux
│   └── harmonyos-atomic/           # 鸿蒙元服务 ArkTS 原生（pages/Index.ets + components/{TrackRowItem,HomeTabView,SearchTabView,PlayerTabView,LibraryTabView}.ets）
│
├── tools/                          # 仓库静态门禁、开发联调、小程序派生与发行打包脚本
└── docs/                           # 架构、设计系统、插件契约、构建与使用手册
```

---

## 3. 各平台核心技术栈与隔离边界

| 平台 | 目录 | UI 框架 | 音频与系统媒体集成 | 与 Bridge 交互边界 |
| --- | --- | --- | --- | --- |
| **Web / PWA** | `clients/web/` | React 19 + 原生 CSS Design System | 双轨 `DualDeckAudioEngine`（Crossfade）+ Media Session API | `services/bridge/*` 统一 REST 调用，高频进度由 `PlaybackProgressContext` 隔离 |
| **Windows** | `clients/windows/` | Rust、Win32、DirectWrite、Direct2D、D3D11 和 DirectComposition | WASAPI、系统解码回退、桌面歌词和媒体快捷键 | 同目录 Bridge 通过 WinHTTP 通信，回环端口由系统分配，控制请求校验会话。详见 [Windows 迁移](WINDOWS_MIGRATION.md) |
| **Linux** | `clients/linux/` | GTK4 + Libadwaita | GStreamer + MPRIS D-Bus + 桌面歌词窗 | `core/bridge_client.py` 零第三方依赖标准库 HTTP |
| **Android & Wear OS** | `clients/android/` | Kotlin + Jetpack Compose | Media3 ExoPlayer + `MediaLibraryService` + `OemMediaCompat`（全 8 厂商适配） | `shared/` 共享 `BridgeApiClient`，`PlaybackCoordinator` 隔离状态 |
| **Apple 全端** | `apple/` | SwiftUI（iOS 15+ / macOS 13+ / watchOS 9+） | `AVPlayer` + `SystemMediaSession`（锁屏/灵动岛/CarPlay） | `Shared/Network/BridgeClient.swift` + `LocalLibraryStore` 本地持久化 |
| **微信 / 支付宝 / 抖音小程序** | `miniapps/{wechat,alipay,douyin}/` | 原生 WXML / AXML / TTML | `BackgroundAudioManager` | `utils/{http,auth,api}.js` 分层封装，主源改动后自动派生两端 |
| **快应用 / 鸿蒙元服务** | `miniapps/{quickapp,harmonyos-atomic}/` | `.ux` / ArkTS 原生组件与服务卡片 | 原生 Audio / `AVPlayer` | 独立 `BridgeService` 对接标准 Bridge 路由 |

---

## 4. 开放跨端数据同步架构
Coda-Omni 统一定义 `SyncSnapshot`（v1）开放 JSON 快照契约，覆盖「我喜欢」、自建歌单、听歌记录、界面与音质偏好、用户插件源列表与播放检查点，通过 `server/bridge` 与 `server/bridge-rs` 的 `/api/sync` 以及本地 JSON 导入/导出实现全平台无缝同步。
