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
    <a href="#支持平台">支持平台</a> ·
    <a href="#核心特性">核心特性</a> ·
    <a href="#安装与更新">安装与更新</a> ·
    <a href="#界面预览">界面预览</a> ·
    <a href="#本地开发">本地开发</a> ·
    <a href="docs/USAGE.md">使用说明</a> ·
    <a href="docs/BUILD.md">构建指南</a> ·
    <a href="docs/PLUGIN_PROTOCOL.md">扩展协议</a>
  </p>
</div>

<h2 id="支持平台">支持平台</h2>

当前主力支持 **Windows x64 与 Android（含 Wear OS）**。安装后即可直接导入本地音乐离线播放；在线搜索、播放与云同步需要自行安装可信外部插件，权限由音源和账号决定。

| 平台 | 状态 | 安装与说明 | 原生技术 |
| --- | --- | --- | --- |
| [Windows x64](clients/windows/README.md) | 主力支持 | 下载 `*-Windows-x64-Full-Setup.exe` 离线安装；拖入文件夹或按 `Ctrl+O` 导入音乐 | Rust、Win32、Direct2D、DirectWrite、D3D11、DirectComposition |
| [Android / Wear OS](clients/android/README.md) | 主力支持 | 手机、平板与折叠屏选 `*-Android.apk`（Android 8.0+），手表选 `*-WearOS.apk` | Kotlin、Jetpack Compose、Media3、QuickJS |
| Linux / Web / 小程序 | 参考工程 | 仓库保留 [Linux](clients/linux/README.md)（`*-Linux-amd64.deb`）、Web / PWA（`*-Web.zip`）与[微信](miniapps/wechat/README.md)/支付宝/抖音小程序、[快应用](miniapps/quickapp/README.md)、[鸿蒙元服务](miniapps/harmonyos-atomic/README.md)（`*-Miniapps.zip`）及自动 CI 校验 | GTK4 / Libadwaita / GStreamer、React 19、原生小程序 / ArkTS |
| iOS / iPadOS / macOS / watchOS | 暂缓下线预留 | Apple 客户端源码、截图与构建流水线已于 `v0.1.17` 从主分支下线，保留跨端协议与架构兼容预留；当前版本不提供安装包 | — |

**Windows Rust 正式版与隔离试用版**　自 `v0.1.17`（当前最新 `v0.1.21`）起，正式发布的 Windows x64 离线安装包已切换为 Rust 原生桌面端 `CodaOmni.exe`；原有 WPF 源码（`clients/windows/CodaOmni.Windows`）仅作为构建资源与历史对照保留。开发者也可以按[本地开发](#本地开发)从 [NativeLab](clients/windows/NativeLab/README.md) 构建隔离试用版 `CodaNativeLab.exe`，其使用独立安装记录与曲库目录，不干扰正式版数据。

<h2 id="核心特性">核心特性</h2>

- **本地播放与多格式歌词**　Windows 将 [Rust 音频引擎](core/native)（Symphonia 解码、WASAPI 输出，格式或设备不兼容时回退系统播放器）和 [SQLite 曲库](core/library) 静态链接到播放器，支持 YRC / KRC / QRC / TTML 逐字歌词、双语译文与独立伴唱渲染，以及支持整句译文与背景亮度自适应选色的透明悬浮桌面歌词。Android 使用 Media3 实现后台播放、多厂商锁屏/灵动岛适配与折叠屏自适应布局，并已对齐逐字与离线歌词体验。
- **低占用液态玻璃与原生交互**　Windows 按需绘制并复用静态图层与模糊结果，支持节能玻璃模式、分档动画帧率、无限 2D 专辑墙搜索、3D 封面流与液态玻璃托盘播控面板。Android 提供全宽贴底液态玻璃导航、悬浮播放胶囊、紧凑左上角操作菜单与深浅双主题动态对比度适配。
- **严格单源、分平台音质与已播缓存**　Windows 与 Android 均默认严格按单源播放并透传不可播原因，支持分平台独立音质档位、试听状态清晰标注及基于真实历史的可逆随机切歌。已播放的非试听在线音轨可缓存在本机磁盘（默认上限 512 MB，按 LRU 淘汰，可在设置中调整上限、关闭或清空），重播优先读取本地缓存。
- **插件沙盒、强制更新、隔离授权与云同步**　Windows 通过独立进程 [bridge-rs](server/bridge-rs) 运行 QuickJS 沙盒与常驻原生扩展隔离池，Android 支持设备内 QuickJS 沙盒，按 [Bridge 接口契约](docs/bridge-api-contract.md) 处理检索、封面、短期音频票据、多源账号资料库隔离与歌单/红心云同步（按音源能力声明）。受控插件目录安装含 `native-addon` 的插件时自动绑定三元组哈希授权（篡改自动持久化撤销并 fail-closed）；已安装插件在目录出现更高版本或低于 `minVersion` 时支持全端自动强制更新（强校验 64 位 SHA-256、原子目录切换、WAL 崩溃恢复与失败自动回滚）。插件声明 HTTPS 授权回调时，仅在独立隔离窗口中展示带域名来源警示的官方授权页，严禁注入脚本或读取网页 Cookie。
- **离线脱敏诊断**　Windows（「设置与关于 → 诊断与日志」）与 Android（「设置与关于 → 显示与本地诊断」）均可一键导出脱敏诊断报告（仅写入本机文件，不自动上传），分享前可自行检查内容。

本项目零内置任何商业音乐平台代码、接口域名或商业图标，严禁破解 VIP 付费锁或绕过 DRM。外部扩展支持 `.codaplugin`、`.qplug` 与洛雪 `globalThis.lx` 脚本（Windows 与 Android 均已接入洛雪脚本导入与隔离管理），使用前请阅读[插件协议](docs/PLUGIN_PROTOCOL.md)。

<h2 id="安装与更新">安装与更新</h2>

- **Windows x64**：从 [GitHub Releases](https://github.com/Matrtex/Coda-Omni/releases/latest) 下载 `Coda-Omni-<版本>-Windows-x64-Full-Setup.exe` 离线安装。从旧版 WPF（如 `v0.1.16`）升级时，安装器会沿用原安装目录、回收匹配官方摘要的旧卸载器，并在首次启动时自动迁移旧设置、曲库、收藏、自建歌单与播放历史（保留原文件）。运行中重装按文件变更协调播放器安全退出与重试；应用内更新统一校验并拉取精确匹配的官方完整安装包（`Full-Setup.exe`）与 SHA-256 摘要，经用户确认后静默覆盖升级；卸载按清单清理程序并保留个人曲库与用户文件（详见 [Windows 说明](clients/windows/README.md) 与[迁移与验收](docs/WINDOWS_MIGRATION.md)）。
- **Android & Wear OS**：从 [GitHub Releases](https://github.com/Matrtex/Coda-Omni/releases/latest) 下载 `Coda-Omni-<版本>-Android.apk` 或 `Coda-Omni-<版本>-WearOS.apk`。正式 Release 强制使用固定发布签名（CI 公开前经 `apksigner` 校验双端证书 SHA-256 指纹），支持直接原位覆盖升级，也可在应用「设置与关于」内检查新版本并流式下载安装。

<h2 id="界面预览">界面预览</h2>

按平台对称分区展示，默认折叠次要视图以保持页面紧凑；点击各分区折叠栏可查看完整实机与参考截图。

### Windows 桌面端（Rust 原生实机）

基于最新 `NativeLab`（Win32 / Direct2D / D3D11 / DirectComposition）实机截取。主页随 GitHub 深浅主题自动切换。

<table>
  <tr>
    <td width="50%" align="center" valign="top">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/windows/home-dark.png">
        <source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/windows/home-light.png">
        <img src="docs/images/screenshots/windows/home-dark.png" width="100%" alt="Windows 主页与聚合歌单库">
      </picture>
      <br><sub>主页与聚合歌单库（深 / 浅主题自适应）</sub>
    </td>
    <td width="50%" align="center" valign="top">
      <img src="docs/images/screenshots/windows/lyrics-dark.png" width="100%" alt="Windows 播放大屏与逐字歌词">
      <br><sub>播放大屏与逐字柔焦歌词</sub>
    </td>
  </tr>
</table>

<details>
  <summary>展开更多 Windows 实机界面（左侧鱼眼桌面歌词 · 自建歌单与自选封面 · 音乐平台与插件中心）</summary>
  <br>
  <table>
    <tr>
      <td width="33%" align="center" valign="top">
        <img src="docs/images/screenshots/windows/desktop-lyrics-fisheye.png" width="100%" alt="Windows 左侧鱼眼透明桌面歌词">
        <br><sub>左侧鱼眼透明桌面歌词</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <img src="docs/images/screenshots/windows/playlist-cover-dark.png" width="100%" alt="Windows 自建歌单与自选封面">
        <br><sub>自建歌单与自选封面（离线 JSON v1）</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <img src="docs/images/screenshots/windows/sources-dark.png" width="100%" alt="Windows 音乐平台与插件中心">
        <br><sub>音乐平台与插件中心</sub>
      </td>
    </tr>
  </table>
</details>

### Android 移动端（新 UI 截图预留）

> 主力支持端（手机 / 平板 / 折叠屏 / Wear OS）。自 `v0.1.7` 起，「我的」个人主页、全宽贴底液态玻璃导航栏、悬浮播放胶囊与聚焦歌词已完成重构，最新版实机截图将在下一轮 UI 细节调整后补拍。

<details>
  <summary>展开早期版本实机参考（v0.1.2，6 张，深 / 浅主题自适应）</summary>
  <br>
  <table>
    <tr>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/home-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/home-light.png"><img src="docs/images/screenshots/android/home-light.png" width="84%" alt="Android 主页（早期版本参考）"></picture>
        <br><sub>主页（早期参考）</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/discover-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/discover-light.png"><img src="docs/images/screenshots/android/discover-light.png" width="84%" alt="Android 新发现（早期版本参考）"></picture>
        <br><sub>新发现（早期参考）</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/artist-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/artist-light.png"><img src="docs/images/screenshots/android/artist-light.png" width="84%" alt="Android 歌手主页（早期版本参考）"></picture>
        <br><sub>歌手主页（早期参考）</sub>
      </td>
    </tr>
    <tr>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/nowplaying-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/nowplaying-light.png"><img src="docs/images/screenshots/android/nowplaying-light.png" width="84%" alt="Android 正在播放（早期版本参考）"></picture>
        <br><sub>正在播放（早期参考）</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/lyrics-light.png"><img src="docs/images/screenshots/android/lyrics-light.png" width="84%" alt="Android 同步歌词（早期版本参考）"></picture>
        <br><sub>同步歌词（早期参考）</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/android/profile-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/android/profile-light.png"><img src="docs/images/screenshots/android/profile-light.png" width="84%" alt="Android 我的页面（早期版本参考）"></picture>
        <br><sub>我的（早期参考）</sub>
      </td>
    </tr>
  </table>
</details>

### Linux & Web（参考工程截图预留）

| 平台 | 状态 | 预览说明 |
| --- | --- | --- |
| [Linux 桌面端](clients/linux/README.md) | 参考工程 | GTK4 / Libadwaita 原生客户端，待补充最新实机截图 |
| Web / PWA | 参考工程 | React 19 参考前端，下方折叠区保留已有参考截图（深 / 浅主题自适应） |

<details>
  <summary>展开 Web / PWA 参考截图（3 张主力视图）</summary>
  <br>
  <table>
    <tr>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/workbench-hero-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/workbench-hero-light.png"><img src="docs/images/screenshots/web/workbench-hero-light.png" width="100%" alt="Web 主工作台（参考）"></picture>
        <br><sub>主工作台（参考）</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/nowplaying-lyrics-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/nowplaying-lyrics-light.png"><img src="docs/images/screenshots/web/nowplaying-lyrics-light.png" width="100%" alt="Web 播放与歌词（参考）"></picture>
        <br><sub>播放与歌词（参考）</sub>
      </td>
      <td width="33%" align="center" valign="top">
        <picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/screenshots/web/plugins-sandbox-dark.png"><source media="(prefers-color-scheme: light)" srcset="docs/images/screenshots/web/plugins-sandbox-light.png"><img src="docs/images/screenshots/web/plugins-sandbox-light.png" width="100%" alt="Web 插件沙盒（参考）"></picture>
        <br><sub>插件沙盒（参考）</sub>
      </td>
    </tr>
  </table>
</details>

<h2 id="本地开发">本地开发</h2>

在仓库根目录运行。Windows 构建需要 Rust stable（`x86_64-pc-windows-msvc`）、MSVC C++ 工具、含 `fxc` 的 Windows SDK 和 Python 3.12+。两种安装包按需选择，输出请指定新目录。

```powershell
# 正式版 Full 安装包与安装校验
python tools/build_windows.py --test --out-dir "$env:TEMP/coda-full"

# 独立隔离试用版（NativeLab）
python tools/build_native_lab.py --out-dir "$env:TEMP/coda-lab"
```

Android 构建需要 JDK 17、Android SDK 36（`compileSdk 36` / `targetSdk 35`）和 Gradle 8.10.2。

```bash
cd clients/android
gradle :shared:testDebugUnitTest :app:testDebugUnitTest :app:assembleDebug :wear:assembleDebug
```

回到仓库根目录，使用 Node.js 20+ 安装工作区依赖并运行全仓门禁。Rust 工程各自维护 Cargo 清单。

```bash
npm ci
npm run check
cargo test --manifest-path server/bridge-rs/Cargo.toml
cargo test --manifest-path core/native/Cargo.toml
cargo test --manifest-path core/library/Cargo.toml
cargo test --manifest-path clients/windows/Installer/Cargo.toml
cargo test --manifest-path clients/windows/NativeLab/Cargo.toml --features native-lab
```

[使用说明](docs/USAGE.md) · [目录与架构](docs/ARCHITECTURE.md) · [构建指南](docs/BUILD.md) · [Windows 迁移](docs/WINDOWS_MIGRATION.md) · [工程规范](docs/CONVENTIONS.md) · [发行说明](RELEASE_NOTES.md) · [贡献指南](CONTRIBUTING.md)

## 许可证

本项目采用 **[PolyForm Noncommercial License 1.0.0](LICENSE)** 发布，仅限非商业使用。第三方组件、隐私与安全说明请参阅 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)、[PRIVACY.md](PRIVACY.md) 与 [SECURITY.md](SECURITY.md)。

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
