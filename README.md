<h1 align="center"><img src="docs/images/logo-squircle.png" width="44" height="44" align="absmiddle" alt="双音符图标"> Coda-Omni</h1>

<p align="center">在 Windows 和 Android 上离线与插件化听歌的纯原生音乐播放器。</p>

<p align="center">
  <a href="https://github.com/Matrtex/Coda-Omni/releases/latest"><strong>下载客户端</strong></a> ·
  <a href="#v0122-亮点">新特性</a> ·
  <a href="#windows-实机">Windows 实机</a> ·
  <a href="#android-实机">Android 实机</a> ·
  <a href="#支持平台">安装</a> ·
  <a href="docs/USAGE.md">指南</a> ·
  <a href="#开源致谢">致谢</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/laptop-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/laptop-light.png">
    <img src="docs/images/screenshots/windows/laptop-light.png" width="100%" alt="Coda-Omni Windows v0.1.22 主页，左侧是资料库与歌单分组，右侧是专属歌单与精选推荐，底部是液态玻璃悬浮播放栏">
  </picture>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/home-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/home-light.png">
    <img src="docs/images/screenshots/android/home-light.png" width="23%" alt="Android v0.1.22 G 唱片室主页，黑胶唱片封套与新到唱片列表">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/artist-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/artist-light.png">
    <img src="docs/images/screenshots/android/artist-light.png" width="23%" alt="Android v0.1.22 歌手海报艺术字详情页与歌曲排行">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/nowplaying-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/nowplaying-light.png">
    <img src="docs/images/screenshots/android/nowplaying-light.png" width="23%" alt="Android v0.1.22 液态玻璃播放大屏与流光银盐背景">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/lyrics-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/lyrics-light.png">
    <img src="docs/images/screenshots/android/lyrics-light.png" width="23%" alt="Android v0.1.22 全屏景深同步歌词与底栏 4 枚液态玻璃圆钮">
  </picture>
  <br>
  <sub>Windows 与 Android v0.1.22 原生客户端实拍（随系统自动切换深浅主题）<br>演示账号昵称均已脱敏为「Omni音友」，在线内容需另装音源插件</sub>
</p>

## v0.1.22 亮点

- **零商业平台内置代码架构**：主仓库严格不内置任何商业音乐平台代码、接口域名或平台图标，开箱即纯净无损本地播放器；在线能力全部通过可信外部插件包（`.codaplugin` / `.qplug` / 洛雪脚本）在隔离沙盒按需加载。
- **Windows V2 桌面体验与 720p–4K 界面缩放**：全新唱片内页（Record Index）风格「设置」与「音乐平台」，支持拖拽排优与停用组折叠；支持自动或手动保存 75%–175% 界面缩放与窗口自适配重排；透明桌面歌词支持**双球跨卡自由混搭配色**（深底/浅底独立混搭与跟随封面取色）。
- **Android 唱片室极简主页与多形态适配**：默认「唱片室」主页保留音源筛选与右上角主音源头像，原有功能统一收口至「我的」与设置入口，并可切换编辑画廊与六格快选；新增「我的」主音源弹簧叠卡、自建歌单全屏详情页（1:1 自定义封面与跨端 JSON v1 迁移）、V2 唱片内页设置与「我的音源 / 插件商店」分离管理，全面适配手机、折叠屏与大屏平板五档宽度及竖横屏布局。
- **海报艺术字、在线发评与 2FA 渠道切换**：Windows 与 Android 歌手详情页内置 23 套智能海报级艺术字与封面主色无缝融底引擎；播放大屏支持内联查看与**原地发表歌曲评论**，通用登录流程支持平台无关的两步验证（2FA）渠道切换与验证码重发契约。

## Windows 实机

<p align="center">
  <a href="docs/images/screenshots/windows/lyrics-dark.png"><img src="docs/images/screenshots/windows/laptop-playback.png" width="420" alt="正在播放大屏，左侧展示专辑封面，右侧呈现景深逐字同步歌词"></a>
  <a href="docs/images/screenshots/windows/comments-dark.png"><img src="docs/images/screenshots/windows/laptop-comments.png" width="420" alt="播放大屏右栏内联歌曲评论，支持热门/最新切换与底部原地发表评论"></a>
  <br>
  <sub>全屏逐字歌词 · 内联评论与原地发评</sub>
</p>

<p align="center">
  <a href="docs/images/screenshots/windows/desktop-lyrics-fisheye.png"><img src="docs/images/screenshots/windows/laptop-desktop.png" width="420" alt="桌面左侧的透明鱼眼弹性歌词与音乐平台主窗口"></a>
  <a href="docs/images/screenshots/windows/settings-dark.png"><img src="docs/images/screenshots/windows/laptop-settings.png" width="420" alt="V2 唱片内页设置，包含 720p-4K 界面缩放与双球跨卡自由混搭桌面歌词主题"></a>
  <br>
  <sub>左侧鱼眼透明桌面歌词 · V2 设置与双球跨卡混搭配色</sub>
</p>

<p align="center">
  <a href="docs/images/screenshots/windows/playlist-cover-dark.png"><img src="docs/images/screenshots/windows/laptop-playlist.png" width="420" alt="离线自建歌单与 1:1 自定义封面、主色氛围融底"></a>
  <a href="docs/images/screenshots/windows/sources-dark.png"><img src="docs/images/screenshots/windows/laptop-sources.png" width="420" alt="V2 音乐平台与插件中心，支持拖拽排优、停用组折叠与按需安装"></a>
  <br>
  <sub>自建歌单与 1:1 自选封面 · V2 音乐平台与插件中心</sub>
</p>

### 歌手海报、专辑与播放细节

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-artist.png" width="100%" alt="歌手海报级艺术字详情页，包含封面情绪无缝融底、最新发行、歌曲排行与专辑列表">
  <br>
  <sub>歌手海报艺术字详情页 · 最新发行与歌曲排行</sub>
</p>

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-album.png" width="100%" alt="专辑详情页，呈现封面主色融底、专辑曲目与悬浮播放栏">
  <br>
  <sub>专辑主色融底与曲目列表</sub>
</p>

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-flow.png" width="420" alt="3D 唱片封面流">
  <img src="docs/images/screenshots/windows/laptop-wall.png" width="420" alt="无限专辑墙与搜索">
  <br>
  <sub>3D 封面流 · 无限专辑墙</sub>
</p>

<p align="center">
  <img src="docs/images/screenshots/windows/laptop-quality.png" width="420" alt="播放大屏液态玻璃音质选择水珠">
  <img src="docs/images/screenshots/windows/laptop-tools.png" width="420" alt="播放大屏液态玻璃歌词与播控工具水珠">
  <br>
  <sub>液态玻璃音质选择 · 歌词与播控工具</sub>
</p>

## Android 实机

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/album-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/album-light.png">
    <img src="docs/images/screenshots/android/album-light.png" width="19%" alt="Android 专辑详情页，封面主色无缝融底与曲目列表">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/profile-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/profile-light.png">
    <img src="docs/images/screenshots/android/profile-light.png" width="19%" alt="Android 新版「我的」页面，主音源置顶弹簧叠卡与歌单分组">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/profile-expanded-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/profile-expanded-light.png">
    <img src="docs/images/screenshots/android/profile-expanded-light.png" width="19%" alt="Android 「我的」账号管理叠卡展开态与底部收起控制">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/sources-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/sources-light.png">
    <img src="docs/images/screenshots/android/sources-light.png" width="19%" alt="Android V2 音乐平台与账号「我的音源」常驻展开与插件商店切换">
  </picture>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/settings-dark.png">
    <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/settings-light.png">
    <img src="docs/images/screenshots/android/settings-light.png" width="19%" alt="Android V2 唱片内页设置，包含外观、音频缓存刻度与系统更新">
  </picture>
  <br>
  <sub>专辑主色融底 · 新版「我的」叠卡 · 账号叠卡展开态 · 「我的音源」常驻展开 · V2 设置</sub>
</p>

## 支持平台

从 [GitHub Releases](https://github.com/Matrtex/Coda-Omni/releases/latest) 下载与设备匹配的文件。首次使用无需登录。

- **[Windows x64](clients/windows/README.md)**　运行 `*-Windows-x64-Full-Setup.exe`，把音乐文件夹拖进窗口，或按 `Ctrl + O` 选歌。
- **[Android 8.0 及以上](clients/android/README.md)**　手机、平板和折叠屏安装 `*-Android.apk`，从资料库导入本地歌曲。
- **Wear OS（API 30 及以上）**　在手表上安装 `*-WearOS.apk`，通过屏幕按钮控制播放、查看同步歌词。

把同名的 `.lrc` 或 `.ttml` 文件和歌曲放在同一目录，打开「正在播放」查看同步歌词。Windows 还可以从托盘或设置页开启透明桌面歌词（经典居中 / 左侧鱼眼）并自由混搭深浅底配色。

Windows 在你确认后校验完整安装包并[覆盖升级](docs/WINDOWS_MIGRATION.md)。Android 和 Wear OS 可用同一签名的新版 APK 覆盖安装。

[Linux](clients/linux/README.md)、[Web / PWA](clients/web) 和[小程序](miniapps)为参考工程。当前没有 iOS、iPadOS、macOS 或 watchOS 安装包。

## 在线音源与隐私

播放器不内置任何商业音乐平台代码、接口域名或平台图标。在「音乐平台」中自行添加可信插件源，按需安装插件。在线搜索、完整播放、歌单同步、发表评论与两步验证（2FA）取决于插件能力、账号权限与订阅，禁止绕过付费限制或 DRM。

**Windows 和 Android 手机、平板的本地宿主会自动更新已安装的插件。** 手机和平板在前台检查本地插件，连接远程 Bridge 时遵循服务端更新策略。Windows 安装或更新包含原生扩展的插件时，在完成 SHA-256 完整性与路径边界校验后默认自动启用。请只添加你信任的来源。

歌单和听歌记录默认保存在本机，诊断报告不会自动上传。登录前请核对授权网站。若使用远程 Bridge，授权结果会传给该服务。[隐私说明](PRIVACY.md) · [安全反馈](SECURITY.md)

<details>
<summary>插件格式、授权与更新机制</summary>

支持 `.codaplugin`、`.qplug` 和洛雪脚本。Windows 通过 [Rust Bridge](server/bridge-rs) 运行插件，Android 可在设备内运行通用插件包，本地宿主不加载原生扩展，无法保证依赖原生扩展的整曲播放。受控目录提供新版时，宿主校验包摘要后切换版本，失败可重试。重启后继续恢复需要完整日志、可读且有效的注册表和可用存储。社区镜像回退仅处理支持的下载地址，不覆盖 GitHub Releases。

只有 Rust Bridge 支持原生扩展。安装、更新与启动加载时会严格校验插件包与原生库的 SHA-256 摘要及目录边界，校验通过即默认自动启用，无需手动启用或重新授权；如遇完整性校验失败，请重新安装插件。[插件协议](docs/PLUGIN_PROTOCOL.md) · [Bridge 接口](docs/bridge-api-contract.md)

</details>

<details>
<summary>本地开发与构建</summary>

在仓库根目录使用 Node.js 20+ 和 Python 3.12+ 运行检查。构建原生端前请参阅[构建指南](docs/BUILD.md)。

```bash
npm ci
npm run check
cargo test --manifest-path server/bridge-rs/Cargo.toml
```

Windows 正式版和隔离试用版由同一份 [NativeLab 源码](clients/windows/NativeLab/README.md) 构建。正式版使用 Rust 与 Win32 / Direct2D / DirectComposition，试用版单独保存安装记录与曲库，WPF 工程保留作参考。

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

## 开源致谢

Coda-Omni 得益于以下优秀开源项目与开放社区数据源（所有核心业务均为独立干净室实现）：

- **Rust 音频与 Windows 原生生态**：[Symphonia](https://github.com/pdeljanov/Symphonia)（MPL-2.0）、[rodio](https://github.com/RustAudio/rodio) / [CPAL](https://github.com/RustAudio/cpal)（MIT / Apache-2.0）、[lofty-rs](https://github.com/Serial-ATA/lofty-rs)（MIT / Apache-2.0）、[SQLite](https://www.sqlite.org/) & [rusqlite](https://github.com/rusqlite/rusqlite)（Public Domain / MIT）、[windows-rs](https://github.com/microsoft/windows-rs)（MIT / Apache-2.0）、[Tokio](https://github.com/tokio-rs/tokio) / [Axum](https://github.com/tokio-rs/axum) / [reqwest](https://github.com/seanmonstar/reqwest)（MIT / Apache-2.0）、[QuickJS](https://bellard.org/quickjs/) & [rquickjs](https://github.com/DelSkayn/rquickjs)（MIT）
- **Android 原生生态**：[Jetpack Compose](https://developer.android.com/compose)、[AndroidX Media3](https://github.com/androidx/media) 与 [AndroidX WebKit](https://developer.android.com/jetpack/androidx/releases/webkit)（Apache-2.0）、[quickjs-kt](https://github.com/dokar3/quickjs-kt)（Apache-2.0）
- **开放歌词数据源、图标与开源字体**：[amll-ttml-db](https://github.com/amll-dev/amll-ttml-db)（CC0-1.0）、[LRCLIB](https://lrclib.net/)（MIT / Open API）、[Lucide](https://github.com/lucide-icons/lucide)（ISC）、[Google Fonts](https://github.com/google/fonts) 开源展示字体集（SIL OFL 1.1 / Apache-2.0）
- **Web 参考端与工具链**：[React](https://github.com/facebook/react)、[Vite](https://github.com/vitejs/vite)、[Tailwind CSS](https://github.com/tailwindlabs/tailwindcss)（MIT）、[TypeScript](https://github.com/microsoft/TypeScript)（Apache-2.0）

> 声明：本项目与上述开源项目及组织均无任何官方隶属、合作或背书关系。完整第三方组件许可与源码出处请参阅 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。

仅限非商业使用。[PolyForm Noncommercial License 1.0.0](LICENSE) · [第三方许可](THIRD_PARTY_LICENSES.md)
