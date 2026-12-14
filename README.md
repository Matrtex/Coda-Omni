<div align="center">
  <img src="docs/images/logo.svg" width="108" height="108" alt="Coda-Omni 应用图标">

  <h1>Coda-Omni</h1>
  <h3>好的音乐，没有“围墙”。</h3>
  <p>面向 Web、iOS、iPadOS、macOS、Windows、Linux、Android、Wear OS、watchOS、全平台小程序与轻应用的全端原生音乐播放器宿主。</p>

  <p>
    <a href="docs/ARCHITECTURE.md"><img alt="全端原生" src="https://img.shields.io/badge/架构-全端原生_·_零Web套壳-2563EB?style=flat-square"></a>
    <a href="docs/PLUGIN_PROTOCOL.md"><img alt="插件兼容" src="https://img.shields.io/badge/扩展-兼容_.codaplugin_与_LX_脚本-0F766E?style=flat-square"></a>
    <a href="PRIVACY.md"><img alt="纯净宿主" src="https://img.shields.io/badge/合规-零内置平台_·_不发布插件-475569?style=flat-square"></a>
    <a href="LICENSE"><img alt="禁止商用" src="https://img.shields.io/badge/许可协议-严禁任何形式商用-B45309?style=flat-square"></a>
  </p>

  <p>
    <a href="#全平台原生进度">全平台进度</a> ·
    <a href="#核心特性">核心特性</a> ·
    <a href="#本地运行与门禁检查">本地开发</a> ·
    <a href="docs/CONVENTIONS.md">工程规范</a> ·
    <a href="docs/PLUGIN_PROTOCOL.md">插件协议</a>
  </p>
</div>

---

> **纯净与合规声明**：
> 1. **干净室独立实现**：本项目为参考现代音乐客户端交互理念、从零独立编写的全平台原生实现，未复制任何受 AGPL / GPL 约束的外部源码或素材。
> 2. **零内置平台 / 不发布插件**：Coda-Omni 仅为纯净音乐播放器宿主，**不内置、不预置、不发布任何第三方商业音乐平台插件或插件源**。用户可自行导入兼容的 `.codaplugin`（格式 1）插件包或洛雪 `globalThis.lx` 脚本；未安装插件时亦可直接导入本地音频与歌词离线聆听。
> 3. **严禁商用**：本项目采用 **[PolyForm Noncommercial License 1.0.0](LICENSE)**，严格禁止一切直接或间接的商业使用。

---

<h2 id="全平台原生进度">全平台原生推进矩阵（严禁 Web 套壳）</h2>

遵循**一个平台一个平台精工交付**的原则，每个端均采用所属生态原生 UI 与原生音频框架实现：

| 阶段 | 平台 | 目录 | 技术栈（纯原生） | 状态 |
| --- | --- | --- | --- | --- |
| Phase 0 | 共享核心 & 插件桥接 | `core/`、`server/bridge/` | TypeScript + Node.js VM 隔离沙盒 | ✅ 已交付 |
| Phase 1 | **Web 端（含 PWA）** | `clients/web/` | React 19 + Vite + CSS Design Tokens + Web Audio API | ✅ 已交付 |
| Phase 2 | Windows 桌面端 | `clients/windows/` | WinUI 3 / WPF (.NET 10) + WASAPI + SMTC | 🚧 规划中 |
| Phase 3 | Linux 桌面端 | `clients/linux/` | GTK4 / Libadwaita + PipeWire + MPRIS | 🚧 规划中 |
| Phase 4 | 原生 Android & Wear OS | `clients/android/` | Kotlin + Jetpack Compose + Media3 + QuickJS（含 `wear/`） | 🚧 规划中 |
| Phase 5 | Apple 全端（iOS / iPadOS / macOS / watchOS） | `apple/` | SwiftUI + AVAudioEngine + JavaScriptCore + WatchKit | 🚧 规划中 |
| Phase 6 | 全平台小程序 | `miniapps/{wechat,alipay,douyin}/` | 原生 WXML/AXML/TTML + 自动化派生 | 🚧 规划中 |
| Phase 7 | 原生轻应用 | `miniapps/{quickapp,harmonyos-atomic}/` | 快应用 `.ux` + 鸿蒙元服务 ArkTS | 🚧 规划中 |

---

<h2 id="核心特性">核心特性（Phase 1：Web 端与共享底座）</h2>

- **通透的 4px 设计语言**：桌面与平板磨砂侧边栏、手机端液态毛玻璃悬浮 Tab 栏、底部 64px 悬浮迷你播放条、详情页封面动态取色融合头图。
- **每张封面都是一种颜色**：离屏量化算法实时提取专辑封面四色流光色板，驱动全屏正在播放页多层呼吸渐变背景与主窗口微环境光。
- **逐字同步歌词引擎**：支持标准 LRC、网易云 YRC、AMLL TTML 逐字渐变扫字高亮、对唱左右分栏、双语翻译、罗马音显示、片头制作人员自动过滤及 `±0.5s` 歌词时间轴微调。
- **3D Cover Flow 封面流**：带镜像倒影的 3D 封面翻阅舞台，支持鼠标滚轮与键盘方向键切换，点击居中唱片 3D 翻转直达歌单曲目。
- **完整插件沙盒互操作**：支持上传 `.codaplugin`（ZIP 校验 + SHA-256）、挂载本机开发目录、订阅用户自定义插件源 JSON、导入洛雪 `globalThis.lx` 音源脚本；内置独立 Cookie 罐、4 MB 隔离存储、`hosts` 域名白名单及 `Range` 断点流代理。
- **离线本地曲库与听歌报告**：窗口任意处拖入 MP3 / FLAC / M4A / WAV / OGG 与同名 `.lrc`/`.ttml` 即刻播放（支持解析 ID3v2 内嵌封面）；按周/月/年/全部生成 24 小时时段统计并一键导出高清 PNG 分享卡片。
- **开放跨端同步**：通过 `@coda-omni/bridge` 快照接口与 JSON 导入导出替代封闭生态云同步，贯通后续所有原生客户端。

---

<h2 id="本地运行与门禁检查">本地运行与仓库结构</h2>

### 目录总览

```text
Coda-Omni/
├── core/        # 零平台依赖核心算法与协议规范（@coda-omni/core）
├── server/      # 本地/自托管插件桥接网关与流代理（server/bridge）
├── apple/       # Apple 全端纯原生工程（iOS / iPadOS / macOS / watchOS）
├── clients/     # 非 Apple 纯原生客户端（web / windows / linux / android 含 wear）
├── miniapps/    # 全平台原生小程序与轻应用（wechat / alipay / douyin / quickapp / harmonyos-atomic）
├── tools/       # 开发联调脚本与全仓静态门禁（check_repo.py）
└── docs/        # 工程规范、架构设计、设计系统、插件契约与使用手册
```

### 快速启动（环境要求：Node.js >= 20、Python >= 3.10）

```bash
# 1. 安装工作区依赖
npm install

# 2. 启动插件桥接服务（4318）与原生 Web 端（5173）
npm run dev
```

### 自动化门禁与测试

```bash
# 运行全仓静态门禁 + 类型检查 + 单元测试 + 生产构建
npm run check
```

---

## 许可证

本项目以 **[PolyForm Noncommercial License 1.0.0](LICENSE)** 发布：允许个人学习、研究与非商业使用，**严禁任何形式的商业用途**。详情请阅读 [LICENSE](LICENSE) 与 [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md)。
