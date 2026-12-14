# Coda-Omni Windows 纯原生桌面端

基于 **.NET 10 WPF + Win11 原生 DWM Mica 材质 + 原生音频管线** 构建（零 WebView / Electron 套壳）。

## 功能特性
- Win11 原生深色标题栏、圆角与 DWM Mica 云母窗口特效（Win10 自动降级）
- 纯净宿主，不内置任何第三方商业音乐平台插件；对接本地 `@coda-omni/bridge` 安装与调用 `.codaplugin`
- 直接拖放本地 `MP3 / FLAC / M4A / WAV / OGG` 与同名 `.lrc` 歌词即刻播放
- 独立无边框置顶透明**桌面悬浮歌词窗**（支持自由拖动与双语翻译显示）
- 30 天本地听歌报告统计与我喜欢曲库持久化（`%LOCALAPPDATA%\CodaOmni`）

## 编译与运行（Windows 10/11 + .NET 10 SDK）

```powershell
cd clients/windows
dotnet build CodaOmni.Windows.sln -c Release
dotnet run --project CodaOmni.Windows\CodaOmni.Windows.csproj
```

运行行为回归自检：

```powershell
dotnet run --project CodaOmni.Windows.Tests\CodaOmni.Windows.Tests.csproj -c Release
```
