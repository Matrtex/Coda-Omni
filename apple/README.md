# Coda-Omni Apple 全端纯原生工程

干净室从零独立编写的 SwiftUI 全端原生实现，覆盖 **iOS、iPadOS、iPod touch（第 7 代，iOS 15.0+）、macOS 与 watchOS**，与 Windows 旗舰版保持深浅双套单一液态玻璃美学与交互 100% 同步。

## 关键架构与体验特征
- **统一深浅双套液态玻璃基准 (`CodaLiquidGlassSpec`)**：悬浮播放胶囊、底栏透镜导航、卡片播放按钮、居中 3 秒轻提示、右侧/底部待播抽屉、音质弹性下拉与顶部滚动渐隐雾幕全量共用同一深浅参数基准。
- **Apple Music 风格逐字进度歌词舞台**：支持 YRC / KRC / TTML 逐字与标准 LRC 逐行柔焦进度变色、对称景深模糊、手动滑动 38% 黄金区阅读聚焦与 3.2 秒回弹；顶部手势下拉缩放关闭、音质 6 档正下方弹性下拉、真实评论总数角标与同心圆角「热门 / 最新」评论面板。
- **全页可点区块与动态平台热搜**：主页单行水平渐隐货架支持点击 `>` 进入完整集合视图，搜索页按选中平台实时拉取随机热搜词横向渐隐选择。
- **原生覆盖 iPod touch（第 7 代）与 Apple Watch**：部署目标下探至 `iOS 15.0`，`DeviceProfile` 自动识别 4 英寸（`320×568pt`）窄屏与 2GB 内存设备并启用低开销降级；watchOS 9+ 独立腕表端支持数码表冠调音与同步歌词。
- **本地 `JavaScriptCore` 沙盒与原生系统集成**：`AVPlayer` 音频管线、`MPNowPlayingInfoCenter` 锁屏与耳机线控、本地离线导入与 `.codaplugin` 安全沙盒。

## 在 macOS 上生成 Xcode 工程并构建

```bash
cd apple
xcodegen generate
open CodaOmni.xcodeproj
```
