# Coda-Omni 全平台原生架构规范

## 1. 核心架构理念（第一性原理）
1. **全端原生体验，拒绝 Web 套壳**：桌面端（Windows / Linux）、移动端（Android）、手表端（Wear OS / watchOS）及小程序/快应用分别基于平台原生 UI 与音频管线开发，确保低内存占用、原生材质质感与系统级媒体控制集成。
2. **共享行为基线（`core/`）**：将领域模型、统一音质命名与码率计算、`.codaplugin` 清单校验、LRC/YRC/TTML 歌词解析、队列洗牌算法、封面主色量化及听歌报告聚合沉淀在 `core/`，作为 Web 端直接运行库以及其他原生端对拍测试的黄金标准。
3. **纯净宿主插件化**：任何平台本体均不硬编码第三方商业音乐服务接口，统一通过独立沙盒运行时加载用户自行导入的 `.codaplugin`（格式 1）与洛雪 `globalThis.lx` 脚本。

## 2. 各平台原生技术选型

| 平台 | 目录 | UI 框架 | 音频与系统集成 | 插件承载方式 |
| --- | --- | --- | --- | --- |
| **Web / PWA** | `clients/web/` | React 19 + 原生 CSS Design System | 双轨 HTMLAudio / Web Audio API + Media Session API | 本地/自托管 `server/bridge`（`node:vm` 沙盒） |
| **Windows** | `clients/windows/` | WinUI 3 / WPF (.NET 10) + Mica/Acrylic | WASAPI + SMTC 系统媒体控制 + 桌面悬浮歌词 | 嵌入式 JS 引擎（Jint / ClearScript V8）本机沙盒 |
| **Linux** | `clients/linux/` | GTK4 + Libadwaita | PipeWire / GStreamer + MPRIS D-Bus + 桌面歌词 | 嵌入式 QuickJS / JavaScriptCoreGTK 本机沙盒 |
| **Android** | `clients/android/` | Kotlin + Jetpack Compose | Media3 / ExoPlayer + MediaSessionService + 车载媒体 | 嵌入式 QuickJS（JNI）本机沙盒 |
| **Wear OS** | `clients/android/wear/` | Kotlin + Compose for Wear OS | 原生 Media3 / DataLayer 手机联动播控 | 手机端/Bridge 联动或本地离线播放 |
| **iOS / iPadOS / iPod touch / macOS** | `apple/` | 原生 SwiftUI（最低 iOS 15.0，专项适配 iPod touch 7 代 4 英寸小屏与 2GB 内存降级） | AVAudioEngine + NowPlaying + 横屏 Cover Flow | 系统原生 JavaScriptCore 隔离沙盒 |
| **watchOS** | `apple/CodaOmniWatch/` | SwiftUI + WatchKit | AVAudioPlayer / WatchConnectivity | 手机端/Bridge 联动或本地离线播放 |
| **全平台小程序** | `miniapps/{wechat,alipay,douyin}/` | 原生 WXML / AXML / TTML | `BackgroundAudioManager` | 连接用户自托管 `server/bridge` 网关 |
| **轻应用** | `miniapps/{quickapp,harmonyos-atomic}/` | 快应用 `.ux` / ArkTS 原生卡片 | 平台原生 Audio API | 连接用户自托管 `server/bridge` 网关或本地播放 |

## 3. 开放跨端数据同步架构
原项目依赖 Apple 私有 iCloud（CloudKit），跨生态无法互通。Coda-Omni 统一定义 `SyncSnapshot`（v1）开放 JSON 快照契约，覆盖「我喜欢」、自建歌单、听歌记录、界面与音质偏好、用户插件源列表与播放检查点，通过 `server/bridge` 的 `/api/sync` 以及本地 JSON 导入/导出实现全平台无缝同步。
