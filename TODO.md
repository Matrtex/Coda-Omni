# Coda-Omni 全平台原生推进路线（TODO）

采用**一个平台一个平台交付、全端原生零 Web 套壳**的推进策略，每个平台完成后均须通过对应原生编译、功能验收与 `npm run check` 门禁。

- [x] **Phase 0 · 共享核心与插件桥接底座**
  - [x] `core/`：领域模型、音质格式化、`.codaplugin` 清单校验、LRC/YRC/TTML 逐字歌词解析、队列状态机、封面主色量化、听歌报告引擎、Design Tokens（6 项单元测试通过）
  - [x] `server/bridge/`：零依赖 ZIP 解包、`node:vm` 插件沙盒、Cookie 罐、`coda.crypto`/`codec`、洛雪 `globalThis.lx` 兼容层、HTTP Range 代理、开放跨端同步 API（全链路集成测试通过）
  - [x] `tools/check_repo.py`：全仓目录边界、600 行红线、UTF-8/LF、中文文件头与版本一致性门禁

- [x] **Phase 1 · 原生 Web 端（`clients/web/`）**
  - [x] 4px 网格设计系统、桌面/平板磨砂侧边栏、手机液态玻璃底栏、底部 64px 悬浮播放条
  - [x] 全屏「正在播放」封面流光背景、逐字卡拉 OK 歌词、歌词偏移微调、多平台评论、播放队列、睡眠定时、AutoMix 交叉淡化
  - [x] 3D Cover Flow 带倒影封面流、听歌报告与 PNG 分享卡片导出
  - [x] 推荐、探索、聚合搜索、音乐库、封面取色详情页、本地离线音频/歌词拖入播放、插件与自定义音源管理中心、跨端同步与 PWA 清单

- [ ] **Phase 2 · 纯原生 Windows 桌面端（`clients/windows/`）**
  - [ ] WinUI 3 / WPF (.NET 10) 纯原生界面（Mica / Acrylic 材质、动态流光 Direct2D/Composition 背景）
  - [ ] WASAPI 独占/共享音频引擎、本地离线缓存、SMTC 系统媒体控制、桌面悬浮歌词、嵌入式插件运行时

- [ ] **Phase 3 · 纯原生 Linux 桌面端（`clients/linux/`）**
  - [ ] GTK4 + Libadwaita / Qt 原生界面、PipeWire/GStreamer 音频管道、MPRIS D-Bus 媒体集成、桌面歌词

- [ ] **Phase 4 · 纯原生 Android 与 Wear OS 客户端（`clients/android/`）**
  - [ ] 主端：Kotlin + Jetpack Compose 原生界面、Media3 / ExoPlayer 后台播放、通知栏与车载媒体服务、QuickJS 离线插件引擎
  - [ ] `clients/android/wear/`：Kotlin + Compose for Wear OS（表冠滚轮、离线/手机联动播控与微型歌词）

- [ ] **Phase 5 · Apple 全端纯原生工程（`apple/`，干净室独立编写）**
  - [ ] iOS / iPadOS 原生 SwiftUI 客户端（Cover Flow、灵动岛/锁屏播控、JavaScriptCore 插件沙盒）
  - [ ] macOS 原生 SwiftUI 桌面端（全局快捷键、桌面歌词、多输出设备切换）
  - [ ] watchOS 原生伴侣端（SwiftUI + WatchKit，通过 GitHub Actions macOS CI 持续构建）

- [ ] **Phase 6 · 全平台原生小程序（`miniapps/`）**
  - [ ] `miniapps/wechat/`：原生微信小程序（WXML / WXSS / JS，`BackgroundAudioManager`）
  - [ ] `miniapps/alipay/` & `miniapps/douyin/`：通过 `tools/build_miniapp_targets.py` 自动派生多端小程序

- [ ] **Phase 7 · 全平台原生轻应用（`miniapps/`）**
  - [ ] `miniapps/quickapp/`：安卓快应用原生 `.ux` 工程
  - [ ] `miniapps/harmonyos-atomic/`：鸿蒙元服务 ArkTS 原生卡片与轻播放页
