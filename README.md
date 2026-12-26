<div align="center">
  <img src="docs/images/logo-squircle.png" width="108" height="108" alt="Coda-Omni">

  <h1>Coda-Omni</h1>
  <h3>好的音乐，没有“围墙”。</h3>
  <p>Windows 与 Android 原生音乐播放器，支持本地离线播放和按需安装音源插件。</p>

  <p>
    <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><img alt="GitHub Release" src="https://img.shields.io/github/v/release/Matrtex/Coda-Omni?style=flat-square&amp;color=27796C"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/check.yml"><img alt="Check Status" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/check.yml?branch=main&amp;style=flat-square&amp;label=Check"></a>
    <a href="https://github.com/Matrtex/Coda-Omni/actions/workflows/build-native-platforms.yml"><img alt="Native CI" src="https://img.shields.io/github/actions/workflow/status/Matrtex/Coda-Omni/build-native-platforms.yml?branch=main&amp;style=flat-square&amp;label=Native%20CI"></a>
    <a href="LICENSE"><img alt="License" src="https://img.shields.io/badge/License-PolyForm_Noncommercial_1.0.0-B45309?style=flat-square"></a>
  </p>

  <p>
    <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><strong>下载客户端</strong></a> ·
    <a href="#界面预览">界面预览</a> ·
    <a href="#核心特性">核心特性</a> ·
    <a href="#支持平台">支持平台</a> ·
    <a href="#本地开发">本地开发</a> ·
    <a href="docs/BUILD.md">构建指南</a> ·
    <a href="docs/PLUGIN_PROTOCOL.md">扩展协议</a>
  </p>
</div>

<h2 id="支持平台">支持平台</h2>

本分支支持 **Windows x64 和 Android**。安装后可以先导入本地音乐。在线搜索、播放和云同步需要自行安装可信插件，权限由音源和账号决定。

| 客户端 | 安装与入门 | 原生技术 |
| --- | --- | --- |
| [Windows x64](clients/windows/README.md) | 运行 `*-Windows-x64-Full-Setup.exe` 离线安装器。拖入文件夹或按 `Ctrl+O` 导入音乐 | Rust、Win32、Direct2D、D3D11、DirectComposition |
| [Android](clients/android/README.md) | 手机与平板选 `*-Android.apk`。配套手表模块单独生成 `*-WearOS.apk` | Kotlin、Jetpack Compose、Media3、QuickJS |

**试用 Rust 桌面端**　[NativeLab](clients/windows/NativeLab/README.md) 同时构建正式版 `CodaOmni.exe` 和隔离试用版 `CodaNativeLab.exe`。试用版有独立的安装记录和曲库。已发布的 v0.1.16 使用 WPF，要体验本分支请按[本地开发](#本地开发)构建。

<h2 id="核心特性">核心特性</h2>

- **本地播放与歌词**　Windows 将 [Rust 音频引擎](core/native) 和 [SQLite 曲库](core/library) 链接到播放器，通过 Symphonia 解码、WASAPI 输出。支持逐字歌词、翻译和悬浮桌面歌词。Android 用 Media3 实现后台播放与系统媒体控制。
- **低占用液态玻璃**　桌面端按需绘制，复用静态图层和模糊结果，只更新变化区域，减少空闲时的 CPU 和 GPU 工作。使用电池时可开启「节能玻璃模式」或降低动画帧率。
- **已播音频缓存**　Windows 可将已播放的非试听在线音轨缓存在本机磁盘，重播优先读取缓存。默认上限 512 MB，超出上限时按最近最少使用（LRU）顺序淘汰，可在设置中调整或清空。
- **离线诊断**　在 Windows「设置与关于 → 诊断与日志」中导出脱敏报告。报告仅写入本机，分享前可自行检查。
- **插件与云同步**　Windows 用 [bridge-rs](server/bridge-rs) 作为统一本地网关，在独立进程的 QuickJS 沙盒运行插件。按[接口契约](docs/bridge-api-contract.md)处理检索、封面、音频票据和账号隔离。登录后可按插件能力同步歌单、回写收藏。Android 也支持设备内 QuickJS 沙盒。

本项目不内置商业音乐平台。外部扩展支持 `.codaplugin`、`.qplug` 和洛雪 `globalThis.lx` 脚本，使用前请阅读[插件协议](docs/PLUGIN_PROTOCOL.md)。

<h2 id="界面预览">界面预览</h2>

### Windows

以下为原桌面端界面参考，Rust 版的功能与迁移范围见[验收说明](docs/WINDOWS_MIGRATION.md)。

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/home-dark.png"><img src="docs/images/screenshots/windows/home-light.png" width="48%" alt="Windows 主页"></picture>
  &nbsp;
  <img src="docs/images/screenshots/windows/lyrics-dark.png" width="48%" alt="Windows 正在播放与歌词">
</div>

### Android

<div align="center">
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/home-light.png"><img src="docs/images/screenshots/android/home-light.png" width="28%" alt="Android 主页"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/discover-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/discover-light.png"><img src="docs/images/screenshots/android/discover-light.png" width="28%" alt="Android 新发现"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/artist-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/artist-light.png"><img src="docs/images/screenshots/android/artist-light.png" width="28%" alt="Android 歌手主页"></picture>
  <br><br>
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/nowplaying-light.png"><img src="docs/images/screenshots/android/nowplaying-light.png" width="28%" alt="Android 正在播放"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/lyrics-light.png"><img src="docs/images/screenshots/android/lyrics-light.png" width="28%" alt="Android 同步歌词"></picture>
  &nbsp;&nbsp;
  <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/profile-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/profile-light.png"><img src="docs/images/screenshots/android/profile-light.png" width="28%" alt="Android 我的与插件中心"></picture>
</div>

<h2 id="本地开发">本地开发</h2>

在仓库根目录运行。Windows 构建需要 Rust stable（MSVC）、MSVC C++ 工具、含 `fxc` 的 Windows SDK 和 Python 3.12+。两种安装包按需选择，试用包请指定新目录。

```powershell
# 独立试用版
python tools/build_native_lab.py --out-dir "$env:TEMP/coda-lab"

# 正式版和安装校验
python tools/build_windows.py --test --out-dir "$env:TEMP/coda-full"
```

Android 构建需要 JDK 17、Android SDK 35 和 Gradle 8.10.2。

```bash
cd clients/android
gradle :shared:testDebugUnitTest :app:testDebugUnitTest :app:assembleDebug :wear:assembleDebug
```

回到仓库根目录，使用 Node.js 20+ 安装工作区依赖并运行门禁。Rust 工程各自维护 Cargo 清单。

```bash
npm ci
npm run check
cargo test --manifest-path server/bridge-rs/Cargo.toml
cargo test --manifest-path core/native/Cargo.toml
cargo test --manifest-path clients/windows/NativeLab/Cargo.toml --features native-lab
```

[目录与架构](docs/ARCHITECTURE.md) · [构建指南](docs/BUILD.md) · [工程规范](docs/CONVENTIONS.md) · [贡献指南](CONTRIBUTING.md)

## 许可证

本项目采用 **[PolyForm Noncommercial License 1.0.0](LICENSE)** 发布，仅限非商业使用。第三方组件与隐私说明请参阅 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md) 与 [PRIVACY.md](PRIVACY.md)。

---

<p align="center">
  <a href="https://www.star-history.com/#Matrtex/Coda-Omni&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=Matrtex/Coda-Omni&amp;type=Date&amp;theme=dark">
      <img src="https://api.star-history.com/svg?repos=Matrtex/Coda-Omni&amp;type=Date" alt="Star History">
    </picture>
  </a>
</p>

<p align="center">
  <a href="https://github.com/Matrtex/Coda-Omni/graphs/contributors">
    <img src="https://contrib.rocks/image?repo=Matrtex/Coda-Omni" alt="Contributors">
  </a>
</p>
