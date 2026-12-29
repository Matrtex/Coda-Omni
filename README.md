<h1 align="center"><img src="docs/images/logo-squircle.png" width="44" height="44" align="absmiddle" alt="双音符图标"> Coda-Omni</h1>

<p align="center">在 Windows 和 Android 上离线听歌。</p>

<p align="center">
  <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><strong>下载客户端</strong></a> ·
  <a href="#支持平台">安装</a> ·
  <a href="#windows-实机">实机图</a> ·
  <a href="docs/USAGE.md">指南</a> ·
  <a href="RELEASE_NOTES.md">更新日志</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/laptop-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/laptop-light.png">
    <img src="docs/images/screenshots/windows/laptop-light.png" width="100%" alt="Coda-Omni Windows 主页，左侧是资料库，右侧是歌单与专辑，底部是播放栏">
  </picture>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/home-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/home-light.png">
    <img src="docs/images/screenshots/android/home-light.png" width="23%" alt="Android v0.1.2 实机参考，主页与歌单">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/artist-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/artist-light.png">
    <img src="docs/images/screenshots/android/artist-light.png" width="23%" alt="Android v0.1.2 实机参考，歌手主页">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/nowplaying-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/nowplaying-light.png">
    <img src="docs/images/screenshots/android/nowplaying-light.png" width="23%" alt="Android v0.1.2 实机参考，正在播放">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/lyrics-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/lyrics-light.png">
    <img src="docs/images/screenshots/android/lyrics-light.png" width="23%" alt="Android v0.1.2 实机参考，同步歌词">
  </picture>
  <br>
  <sub>Windows 原生客户端与 Android 历史实机（v0.1.2）<br>在线内容需另装音源插件</sub>
</p>

## Windows 实机

<p align="center">
  <a href="docs/images/screenshots/windows/lyrics-dark.png"><img src="docs/images/screenshots/windows/laptop-playback.png" width="420" alt="正在播放，左侧显示专辑封面，右侧突出当前歌词"></a>
  <a href="docs/images/screenshots/windows/desktop-lyrics-fisheye.png"><img src="docs/images/screenshots/windows/laptop-desktop.png" width="420" alt="桌面左侧的透明歌词"></a>
  <br>
  <sub>全屏逐字歌词 · 透明桌面歌词</sub>
</p>

<p align="center">
  <a href="docs/images/screenshots/windows/playlist-cover-dark.png"><img src="docs/images/screenshots/windows/laptop-playlist.png" width="420" alt="自建歌单与自选封面"></a>
  <a href="docs/images/screenshots/windows/sources-dark.png"><img src="docs/images/screenshots/windows/laptop-sources.png" width="420" alt="音乐平台与插件中心"></a>
  <br>
  <sub>自建歌单与封面 · 音乐平台与插件管理</sub>
</p>

### 歌手、专辑与播放细节

<p align="center"><sub>以下六张截自 Windows v0.1.20，账号信息已模糊处理。</sub></p>

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-artist.png" width="100%" alt="Taylor Swift 歌手详情，最新发行、歌曲排行和专辑">
  <br>
  <sub>歌手详情 · 最新发行与歌曲排行</sub>
</p>

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-album.png" width="100%" alt="Lover 专辑简介、曲目和播放栏">
  <br>
  <sub>专辑简介与曲目</sub>
</p>

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-flow.png" width="420" alt="3D 封面流">
  <img src="docs/images/screenshots/windows/laptop-wall.png" width="420" alt="专辑墙">
  <br>
  <sub>3D 封面流 · 专辑墙</sub>
</p>

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-quality.png" width="420" alt="音质选择">
  <img src="docs/images/screenshots/windows/laptop-tools.png" width="420" alt="歌词工具">
  <br>
  <sub>音质选择 · 歌词工具</sub>
</p>

## 支持平台

从 [GitHub Releases](https://github.com/Matrtex/Coda-Omni/releases/latest) 下载与设备匹配的文件。首次使用无需登录。

- **[Windows x64](clients/windows/README.md)**　运行 `*-Windows-x64-Full-Setup.exe`，把音乐文件夹拖进窗口，或按 `Ctrl + O` 选歌。
- **[Android 8.0 及以上](clients/android/README.md)**　手机、平板和折叠屏安装 `*-Android.apk`，从资料库导入本地歌曲。
- **Wear OS（API 30 及以上）**　在手表上安装 `*-WearOS.apk`，通过屏幕按钮控制播放、查看同步歌词。

把同名的 `.lrc` 或 `.ttml` 文件和歌曲放在同一目录，打开「正在播放」查看同步歌词。Windows 还可以从托盘开启透明桌面歌词。

Windows 在你确认后校验完整安装包并[覆盖升级](docs/WINDOWS_MIGRATION.md)。Android 和 Wear OS 可用同一签名的新版 APK 覆盖安装。

[Linux](clients/linux/README.md)、[Web / PWA](clients/web) 和[小程序](miniapps)为参考工程。当前没有 iOS、iPadOS、macOS 或 watchOS 安装包。

## 在线音源与隐私

播放器不内置商业音源。在「平台与账号」中自行添加可信插件源，按需安装插件。在线搜索、完整播放和歌单同步取决于插件能力、账号权限与订阅，禁止绕过付费限制或 DRM。

**Windows 和 Android 手机、平板的本地宿主会自动更新已安装的插件。** 手机和平板在前台检查本地插件，连接远程 Bridge 时遵循服务端更新策略。 Windows 首次从你配置的 HTTPS 目录安装插件时，符合校验条件的原生扩展可自动获得执行权限。请只添加你信任的来源。

歌单和听歌记录默认保存在本机，诊断报告不会自动上传。登录前请核对授权网站。若使用远程 Bridge，授权结果会传给该服务。[隐私说明](PRIVACY.md) · [安全反馈](SECURITY.md)

<details>
<summary>插件格式、授权与更新机制</summary>

支持 `.codaplugin`、`.qplug` 和洛雪脚本。Windows 通过 [Rust Bridge](server/bridge-rs) 运行插件，Android 可在设备内运行通用插件包，本地宿主不加载原生扩展，无法保证依赖原生扩展的整曲播放。受控目录提供新版时，宿主校验包摘要后切换版本，失败可重试。重启后继续恢复需要完整日志、可读且有效的注册表和可用存储。社区镜像回退仅处理支持的下载地址，不覆盖 GitHub Releases。

只有 Rust Bridge 支持原生扩展。授权绑定目录来源、插件 ID、包摘要和原生库摘要。换源、来源不明或已撤权时，在 Windows「音乐平台」的「更多」菜单中选择「启用原生扩展」重新授权。完整性校验失败时请先重装插件。本地 ZIP、普通 URL 和开发目录不会自动获得或继承授权。[插件协议](docs/PLUGIN_PROTOCOL.md) · [Bridge 接口](docs/bridge-api-contract.md)

</details>

<details>
<summary>本地开发与构建</summary>

在仓库根目录使用 Node.js 20+ 和 Python 3.12+ 运行检查。构建原生端前请参阅[构建指南](docs/BUILD.md)。

```bash
npm ci
npm run check
cargo test --manifest-path server/bridge-rs/Cargo.toml
```

Windows 正式版和隔离试用版由同一份 [NativeLab 源码](clients/windows/NativeLab/README.md) 构建。正式版使用 Rust 与 Win32，试用版单独保存安装记录与曲库，WPF 工程保留作参考。

```powershell
python tools/build_windows.py --test --out-dir "$env:TEMP/coda-full"
python tools/build_native_lab.py --out-dir "$env:TEMP/coda-lab"
```

Android 与 Wear OS 使用 JDK 17、Android SDK 36 和 Gradle 8.10.2。

```bash
cd clients/android
gradle :shared:testDebugUnitTest :app:assembleDebug :wear:assembleDebug
```

[项目架构](docs/ARCHITECTURE.md) · [工程规范](docs/CONVENTIONS.md) · [贡献指南](CONTRIBUTING.md) · [持续集成](https://github.com/Matrtex/Coda-Omni/actions)

</details>

仅限非商业使用。[PolyForm Noncommercial License 1.0.0](LICENSE) · [第三方许可](THIRD_PARTY_LICENSES.md)
