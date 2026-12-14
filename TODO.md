# Coda-Omni 全平台原生推进路线（TODO）

采用**一个平台一个平台交付、全端原生零 Web 套壳**的推进策略，每个平台完成后均须通过全仓静态门禁 `tools/check_repo.py` 与对应生态构建/测试。

- [x] **Phase 0 · 共享核心与插件桥接底座**
  - [x] `core/`：领域模型、音质格式化、`.codaplugin` 清单校验、LRC/YRC/TTML 逐字歌词解析、队列状态机、封面主色量化、听歌报告引擎、Design Tokens（6 项单元测试通过）
  - [x] `server/bridge/`：零依赖 ZIP 解包、`node:vm` 插件沙盒、Cookie 罐、`coda.crypto`/`codec`、洛雪 `globalThis.lx` 兼容层、HTTP Range 代理、开放跨端同步 API（全链路集成测试通过）
  - [x] `tools/check_repo.py`：全仓目录边界、600 行红线、UTF-8/LF、中文文件头、版本一致性、防 WebView 套壳红线与小程序自动派生一致性门禁

- [x] **Phase 1 · 原生 Web 端（`clients/web/`）**
  - [x] 4px 网格设计系统、LeiBox（MIT）WebGL2 液态玻璃组件、桌面/平板磨砂侧边栏、手机液态玻璃底栏、底部 64px 悬浮播放条
  - [x] 全屏「正在播放」封面流光背景、逐字卡拉 OK 歌词、歌词偏移微调、多平台评论、播放队列、睡眠定时、AutoMix 交叉淡化
  - [x] 3D Cover Flow 带倒影封面流、听歌报告与 PNG 分享卡片导出
  - [x] 推荐、探索、聚合搜索、音乐库、封面取色详情页、本地离线音频/歌词拖入播放、插件与自定义音源管理中心、跨端同步与 PWA 清单

- [x] **Phase 2 · 纯原生 Windows 桌面端（`clients/windows/`）**
  - [x] .NET 10 WPF 纯原生界面（DWM Acrylic / Mica 材质、深色流光视觉、桌面独立悬浮歌词窗）
  - [x] 原生音频播放与队列控制、本地离线音频导入、Bridge 协议通信与 `CodaOmni.Windows.Tests`（8 项行为回归测试本机全过）

- [x] **Phase 3 · 纯原生 Linux 桌面端（`clients/linux/`）**
  - [x] GTK4 + Libadwaita 原生界面、GStreamer 原生音频管线、MPRIS2 D-Bus 系统媒体集成、`.desktop` 桌面入口
  - [x] 核心协议与歌词/队列模块单测（`unittest` 本机全过）

- [x] **Phase 4 · 纯原生 Android 与 Wear OS 客户端（`clients/android/`）**
  - [x] `:shared` 共享 Kotlin 领域模型、LRC 解析器、队列状态机与 Bridge HTTP 客户端
  - [x] `:app` 主端：Kotlin + Jetpack Compose 原生界面、Media3 / ExoPlayer 后台播放服务、正在播放沉浸页与逐行歌词
  - [x] `:wear` 手表端：Kotlin + Compose for Wear OS（表冠滚轮/紧凑播控与微歌词，已接入多端 CI）

- [x] **Phase 5 · Apple 全端纯原生工程（`apple/`，干净室独立编写）**
  - [x] `project.yml`（XcodeGen）与 `Shared/` 跨端 Swift 核心（模型、LRC 解析、`JavaScriptCore` 原生插件沙盒、`AVPlayer` + `MPNowPlayingInfoCenter`）
  - [x] iOS / iPadOS / **iPod touch** 原生 SwiftUI 客户端（最低部署目标 **iOS 15.0** 支持末代 iPod touch 7 代；`DeviceProfile` 适配 4 英寸 320pt 小屏紧凑排版、横屏 Cover Flow 与 2GB 低内存流光降级）
  - [x] macOS 原生 SwiftUI 桌面端与 watchOS 原生伴侣端（表冠音量调节 + 紧凑播控，已接入 macOS GitHub Actions CI）

- [x] **Phase 6 · 全平台原生小程序（`miniapps/`）**
  - [x] `miniapps/wechat/`：原生微信小程序主源（WXML / WXSS / JS，`BackgroundAudioManager` 后台播放、推荐/搜索/播放/听歌报告）
  - [x] `miniapps/alipay/` & `miniapps/douyin/`：通过 `tools/build_miniapp_targets.py` 自动派生多端原生小程序并纳入 `--check` 门禁

- [x] **Phase 7 · 全平台原生轻应用（`miniapps/`）**
  - [x] `miniapps/quickapp/`：安卓快应用原生 `.ux` 工程（`@system.audio` / `@system.fetch` / `@system.storage`，零 WebView）
  - [x] `miniapps/harmonyos-atomic/`：鸿蒙元服务 ArkTS Stage 模型原生轻应用（`@kit.MediaKit` `AVPlayer` + 2×4 桌面原生播控卡片，零 WebView）
