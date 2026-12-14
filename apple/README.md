# Coda-Omni Apple 全端纯原生工程

干净室从零独立编写的 SwiftUI 全端原生实现，覆盖 **iOS、iPadOS、iPod touch（第 7 代，iOS 15.0+）、macOS 与 watchOS**。

## 关键架构特征
- **原生覆盖 iPod touch（第 7 代）**：部署目标下探至 `iOS 15.0`，通过 `DeviceProfile` 自动识别 4 英寸（`320×568pt`）窄屏与 2GB 内存设备，启用紧凑间距排版与低开销流光背景降级，同时内置经典横屏 3D Cover Flow。
- **本机原生 `JavaScriptCore` 插件沙盒**：直接在设备上安全运行用户自行导入的 `.codaplugin`（格式 1）脚本，严格校验 `hosts` 域名白名单，不内置、不发布任何第三方商业音乐平台插件。
- **原生系统集成**：`AVPlayer` 音频管线、`MPNowPlayingInfoCenter` 锁屏与耳机线控、watchOS 数字表冠调节音量。

## 在 macOS 上生成 Xcode 工程并构建

```bash
cd apple
xcodegen generate
open CodaOmni.xcodeproj
```
