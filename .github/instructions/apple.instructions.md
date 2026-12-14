---
applyTo: "apple/**"
---

# Apple 全端原生开发规范（iOS / iPadOS / macOS / watchOS）

- 严格遵守干净室重写红线：所有 SwiftUI 视图、AVAudioEngine 音频管线、JavaScriptCore 插件沙盒与歌词渲染均须独立编写，严禁复制外部 AGPL/GPL 源码。
- 使用 XcodeGen（`project.yml`）声明各 Target 边界，严禁在 `apple/` 根目录平铺 `.swift` 文件。
- 遵循 4 空格缩进、LF 换行、单文件 `<= 600` 行及文件首行简体中文职责说明注释。
- 兼容 `.codaplugin`（格式 1）与开放跨端同步快照（`SyncSnapshot` v1），绝不内置或发布任何第三方音乐平台插件。
