# Coda-Omni 全平台原生架构规范

## 1. 核心架构理念
1. **目录边界**　`core/`、`server/`、`clients/`、`miniapps/`、`tools/` 和 `docs/` 各自维护独立模块。
2. **原生客户端**　本分支支持 Windows（Rust + Win32）和 Android（Kotlin + Compose）。各端调用原生音频管线，禁止套壳复用 Web 页面。
3. **单一行为基线（`core/`）**　将领域模型、音质命名、`.codaplugin` 清单校验、LRC/YRC/TTML 逐字歌词解析、队列洗牌、封面主色量化与听歌报告算法沉淀在 `@coda-omni/core`，作为全端对拍基准。
4. **插件隔离**　本地播放不依赖插件。Windows 由 `server/bridge-rs` 托管 QuickJS 沙盒，按 [Bridge 契约](bridge-api-contract.md) 处理授权、检索和媒体代理。Android 可在设备上运行 QuickJS。音源由用户按需安装。
5. **统一深浅液态玻璃与动态对比度**　全端深色（烟熏黑曜石）与浅色（双区折射）各维护唯一一套光学参数基准，并由 `AdaptiveContrast` 动态背景亮度检测组件统一保障高光封面与浅色页面的前景可读性。

---

## 2. 顶层目录与模块地图（10 秒定位指南）

```text
Coda-Omni/
├── core/                           # 跨端共享无平台依赖基准引擎 (@coda-omni/core)
│   ├── native/                     # Rust 音频解码与输出
│   ├── library/                    # SQLite 曲库索引
│   └── src/{models,plugin,lyrics,player,color,analytics,design}/
│
├── server/                         # Rust 本地网关与 Node.js 桥接服务
│   ├── bridge-rs/                  # Rust + QuickJS 单文件轻量引擎（随 Windows 安装或独立部署）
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
├── clients/                        # 各平台客户端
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
│   │   ├── NativeLab/              # Rust 正式版与隔离试用版共用的播放器
│   │   ├── Installer/              # Full 离线安装、覆盖升级与回滚
│   │   ├── CodaOmni.Windows/       # 保留的 WPF 对照源和构建资源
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
| **微信 / 支付宝 / 抖音小程序** | `miniapps/{wechat,alipay,douyin}/` | 原生 WXML / AXML / TTML | `BackgroundAudioManager` | `utils/{http,auth,api}.js` 分层封装，主源改动后自动派生两端 |
| **快应用 / 鸿蒙元服务** | `miniapps/{quickapp,harmonyos-atomic}/` | `.ux` / ArkTS 原生组件与服务卡片 | 原生 Audio / `AVPlayer` | 独立 `BridgeService` 对接标准 Bridge 路由 |

---

## 4. 开放跨端数据同步架构
Coda-Omni 统一定义 `SyncSnapshot`（v1）开放 JSON 快照契约，覆盖「我喜欢」、自建歌单、听歌记录、界面与音质偏好、用户插件源列表与播放检查点，通过 `server/bridge` 与 `server/bridge-rs` 的 `/api/sync` 以及本地 JSON 导入/导出实现全平台无缝同步。

---

## 5. 分段点播时间轴、片时钟与错误分类共享契约

1. **单一无平台契约核心（`core/native`，`default-features = false`）**
   - 关闭默认 `playback` 特性后，`core/native` 仅依赖 Rust 标准库（零外部 crate），集中定义：
     - `timeline`：纳秒级累计时长、按源采样率四舍五入的半开区间定位（`locate`）、同清单刷新（`refresh`）、按已消费后缀校验帧数与末包补齐（`verify`）、排空后终态与 `1500 ms` 估时保护（`after_drain`），以及统一 `#CODA-REMEASURE:1` 与九位小数 `#EXTINF` 的 HLS 清单编解码。
     - `fragment_clock`：无平台 I/O 的单音轨 fMP4 `moov`/`moof`/`mdat` 盒头与采样表时长核对，严格执行 `5 ms + 0.5 / scale` 容差、单片 `<= 600 s` 及样本总字节与 `mdat` 精确一致的坏片拒收规则。
     - `failure`：封闭的 `Stage` / `Reason` / `Failure`、`SegmentError`（`fetch` / `timeout` / `clock`）、固定响应头 `x-coda-segment-error` 及 HTTP 状态码分类映射。
   - 共享样本唯一真源位于 `core/native/tests/fixtures/timeline.csv`（23 组向量）与 `silent.mp4`，严禁复制到其他模块；各端测试均按相对路径直接读取。
2. **依赖方向与跨端隔离**
   - **Rust 单向复用**：`server/bridge-rs` 通过路径依赖引入 `coda-native`（`default-features = false`），仅在宿主侧保留 `open_plain` 防链接文件门禁与 Axum `IntoResponse` 响应封装；`clients/windows/NativeLab` 使用 `coda-native` 默认 `playback` 特性复用解码、状态机与输出管线。禁止反向依赖或向 `core/native` 引入平台/网络/插件代码。
   - **Android Kotlin 离线独立适配与 Media3 真实接入**：
     - `clients/android/shared` 通过 `SegmentContract.kt`、`FragmentClock.kt`、`SegmentedPlayback.kt` 与 `StreamAccess.kt` 以纯 Kotlin 与 JVM 标准库离线独立实现同一契约，不耦合 Rust/JNI 工具链；`StreamResourceException` 不挂载原始底层网络异常以避免票据与回环地址进入日志/异常链，`fetchWhenAvailable` 的队列锁等待可取消且受总等待上限约束。
     - `clients/android/app` 播放器生产路径通过 `PlaybackCoordinator.kt`（分段流跳播不按过期 `durationMs` 夹逼、切档取消严格传播 `CancellationException`）、`CodaPlaybackService.kt` + `StreamReplacement.kt`（切档候选流复用同一分段定位与就绪校验）、`StreamSourceFactory.kt`（`SegmentLoadErrorPolicy` 对确定性 `502` 不重试、瞬态错误有界重试、传输中断独立归类为 `Fetch/ShortRead`）、`SegmentedForwardingPlayer.kt` / `SegmentedStreamSession.kt` / `SegmentedPlaybackErrors.kt`（按 `#CODA-REMEASURE:1` 提交前按原目标刷新重选、提交后回填不倒跳、`SegmentedAudioSink` 终态后缀帧校验与 IPC 脱敏透传）及 `PlaybackCoordinatorBinding.kt`（结构化 `stage`/`reason`/`frameDelta` 诊断与精准提示）真实消费上述契约。
   - **商业平台与 Hub 边界**：所有商业平台特有协议解析、加解密解码与第三方实现仅存在于外部插件与 Hub 仓库；主仓仅承载通用、平台无关的播放契约与宿主安全边界。
3. **兼容性、已知边界与回退策略**
   - **向后兼容**：无可识别 fMP4 初始化时钟的旧素材继续沿用原描述符估算时长、不输出 `#CODA-REMEASURE:1`，客户端跳过额外清单刷新与分片探测并保留原有 `1500 ms` 提前结束防线；旧宿主未返回 `x-coda-segment-error` 或返回未知值时，客户端按普通 `Fetch / Rejected` 降级处理；Android `StreamResourceException` 继承 `IOException`，保持 Media3 及既有调用方兼容。
   - **已知边界**：跳过未测量前缀的远跳（如 `cold_far`）在未拉取前缀片前不冒充精确、沿用初始估时，提交前清单漂移按原目标重选，提交后后台回填不导致已推进进度倒跳，后缀校验仅验证实际消费片段；输出设备探活（`output`）仅适用于播放器输出层，不由 Bridge 或本地代理宿主覆盖；Android JVM 单测在 Robolectric 下用轻量音频渲染器替代缺失的硬件 `MediaCodec`，真机/模拟器 Media3 与 `AudioTrack` 路径由 `SegmentedMedia3IsolatedTest` 独立复跑验证。
   - **分步回退**：按「`core/native` 纯核心 -> `server/bridge-rs` 适配 -> `clients/android/shared` 宿主与错误边界 -> `clients/android/app` 播放器真实接入 -> 隔离测试与文档」拆分独立本地提交，可按提交逆序 `git revert` 逐层回退，亦可保留任一前置阶段而不影响普通 URL / Blob 播放链路。
