# Coda-Omni Windows 纯原生桌面端

基于 **.NET 10 WPF + 自定义 HLSL 液态玻璃折射着色器 + Win11 原生 DWM 材质 + 内嵌单文件 Rust 桥接引擎** 构建（零 WebView2 / Electron 套壳）。

## 旗舰特性
- **统一深浅双套液态玻璃与动态对比度引擎**：深色烟熏黑曜石 / 浅色 iPadOS 26 双区折光唯一参数基准（`LiquidGlassMaterial` + `LiquidGlassSurface`），搭配 `AdaptiveContrast` 动态背景亮度检测组件，自动适配亮色封面与浅色界面杜绝白底白字。
- **开箱即用内置多平台合规适配与离线无损**：内置网易云音乐、QQ 音乐（支持 QQ 互联 OAuth2 + 微信双通道扫码登录）、哔哩哔哩音乐、酷狗音乐、Apple 音乐发现五大公开适配器，直接拖放本地 `MP3 / FLAC / M4A / WAV / OGG` 与同名 `.lrc / .ttml` 即刻播放；完整保留 `.codaplugin` / `.qplug` / 洛雪脚本扩展实验室。
- **Apple Music 级同步歌词与沉浸播放舞台**：120fps GPU 离屏缓存展开动效、手势下拉缩放收起、逐字/逐行进度柔焦变色歌词、对称景深模糊、滚轮阅读聚焦、正下方 6 档音质弹性切换、真实评论总数角标、鼠标悬停音量滚轮微调。
- **纯原生 3D Cover Flow 封面流与全站细节体验**：硬件加速 WPF `Viewport3D` 立体封面流舞台（支持滚轮/左右键/点击切换、镜像倒影地板与点击居中封面翻转查看曲目）、动态随机音乐热搜探索与全量单曲/歌手/专辑浏览页、全站零 Win32 蓝框悬停与深浅圆角玻璃右键菜单。
- **原生托盘玻璃菜单与无底框水波桌面歌词**：对标网易云 / QQ 音乐的液态玻璃系统托盘右键菜单（播控、滚轮调音、四态模式、桌面歌词与鼠标穿透锁定）以及无底框 60fps 液态水波覆色桌面悬浮歌词。
- **一键独立安装与自动热更新**：内置纯原生 `CodaOmni.Setup` 安装向导与 GitHub Release 版本检测 / 静默热更新。

## 编译与运行（Windows 10/11 + .NET 10 SDK + Rust）

```powershell
# 1. 编译内嵌 Rust 桥接引擎
cargo build --release --manifest-path server/bridge-rs/Cargo.toml

# 2. 编译并启动 Windows 原生客户端
dotnet build clients/windows/CodaOmni.Windows.sln -c Release
dotnet run --project clients/windows/CodaOmni.Windows\CodaOmni.Windows.csproj

# 3. 运行 131 项行为回归与实机端到端自检
dotnet run --project clients/windows/CodaOmni.Windows.Tests\CodaOmni.Windows.Tests.csproj -c Release --no-build
```
