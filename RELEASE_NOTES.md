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
