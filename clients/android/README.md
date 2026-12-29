# Coda-Omni Android 与 Wear OS 纯原生端

本分支支持 [Windows 和 Android](../../README.md#支持平台)。Android 手机与平板使用 `*-Android.apk`，配套的 Wear OS 模块单独生成 `*-WearOS.apk`。两者都使用 Kotlin、Jetpack Compose 和 Media3。

Android 手机与平板可使用设备内的 QuickJS 沙盒运行用户安装的插件。连接自托管 [Rust 网关](../../server/bridge-rs) 时，请参阅 [Bridge API 契约](../../docs/bridge-api-contract.md)。在线歌单和收藏同步取决于插件能力和账号授权。

## 模块划分与特性

- `:shared`：手机与手表共享的纯 Kotlin 核心（领域模型、音质格式化、YRC / KRC / TTML / LRC 多格式歌词解析、四态队列状态机、`BridgeApiClient`）。
- `:app`：Android 手机 / 平板原生客户端：
  - 统一深浅双套 `LiquidGlassSpec` 液态玻璃体系、连续曲率圆角与顶部滚动渐隐雾幕；
  - 单行水平渐隐轮播货架、卡片独立液态玻璃播放按钮（含三柱律动声波）、点击 `>` 区块标题进入完整集合页；
  - 搜索页按选中平台实时拉取随机热门搜索词（横向渐隐滚动）与全平台切换；
  - 沉浸式正在播放舞台：手势下拉缩放关闭、透明进度滑块、四态动态播放模式图标、进度同步逐字/逐行变色歌词（支持手动滚动 38% 黄金区聚焦与 3.2 秒回弹）、真实评论总数角标与同心圆角「热门 / 最新」评论页；
  - 播放音质优先使用插件为当前歌曲返回的档位（保留 `actualQuality` 与试听最高优先级），缺失时读取该音源的静态声明。仅在有多个档位且允许切换时显示菜单，并保留不可用原因。手动切换遇到试听片段或返回档位不符时，保留当前播放进度和音质偏好。
  - 手机、平板在前台检查本地插件更新，校验 SHA-256 并限制 ZIP 解压规模。连接远程 Bridge 时遵循服务端更新策略。本地通用包不加载原生扩展，无法保证依赖原生扩展的整曲播放。
  - 索引写入或激活失败时尝试恢复旧版。日志完整、索引可读有效且存储可用时，重启可继续恢复。恢复受阻时，本地插件暂时隔离，修复存储后可在设置中点「立即刷新」重试。
  - Media3 `MediaSessionService` 后台播放与 8 大国产/海外厂商通知栏及灵动岛媒体适配（`OemMediaCompat`）。
- `:wear`：Wear OS 安卓手表原生客户端（屏幕按钮控制播放并显示同步歌词）。

## 插件授权登录

手机和平板只在已启用的插件提供 `auth@1.webLoginAuthorizeUrl` 时显示直接授权入口。确认页面域名后，在独立窗口中完成官方验证。回调有效期为 5 分钟，应用只接收授权页主动返回的一次性结果。插件校验通过后才会显示登录成功。使用远端 Bridge 时，凭据交给该 Bridge 验证，请只连接可信服务。

授权窗口通过系统网页组件的多配置文件功能隔离会话，关闭后清理临时配置。系统组件不支持该功能时，可升级系统网页组件或使用已有凭据手动登录。仅声明 `webLoginUrl` 的旧插件继续使用系统浏览器和手动入口。

## 构建说明（Android Studio / JDK 17 + Android SDK 35 + Gradle 8.10.2）

```bash
cd clients/android
gradle :shared:testDebugUnitTest :app:testDebugUnitTest :app:assembleDebug :wear:assembleDebug
```
