# Coda-Omni Android 与 Wear OS 纯原生端

基于 **Kotlin + Jetpack Compose + AndroidX Media3 (ExoPlayer) + Compose for Wear OS** 构建的多模块纯原生工程（**严禁 WebView 套壳**）。

## 模块划分
- `:shared`：手机与手表共享的纯 Kotlin 核心（领域模型、音质格式化、LRC 歌词解析、队列状态机、`BridgeApiClient`）。
- `:app`：Android 手机 / 平板原生客户端（Media3 `MediaSessionService` 后台播放与通知栏/车载播控、动态封面流光播放页、同步歌词、本地音频导入与插件管理）。
- `:wear`：Wear OS 安卓手表原生客户端（圆形表盘自适应、`ScalingLazyColumn` 与表冠滚轮播控、微型同步歌词）。

## 构建说明（Android Studio / JDK 17 + Android SDK 35）

```bash
cd clients/android
gradle :app:assembleDebug :wear:assembleDebug
```
