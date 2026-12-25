# Coda-Omni 项目强制开发规范（AGENTS.md）

本文件为本仓库常驻生效的工程与代码规范，所有贡献者与 AI 代理在新增、修改或重构任何代码时**必须严格遵守**，严禁破坏目录边界、全端原生原则、合规多平台原则、命名大小写、格式化标准、门禁校验与 PR 分支协作规范。

---

## 一、目录分类铁律（严禁根目录或大目录平铺）

仓库根目录仅允许存在以下 **7 个业务顶层目录（全小写）** 与标准项目根文件（`README.md`、`AGENTS.md`、`LICENSE`、`CONTRIBUTING.md`、`PRIVACY.md`、`SECURITY.md`、`THIRD_PARTY_LICENSES.md`、`CODE_OF_CONDUCT.md`、`TODO.md`、`package.json`、`tsconfig.base.json`、`.editorconfig`、`.gitattributes`、`.prettierrc.json` 等）：

| 顶层目录 | 职责与内部结构 |
| --- | --- |
| `core/` | 跨端共享无平台依赖核心引擎（`@coda-omni/core`）：`src/{models,plugin,lyrics,player,color,analytics,design}` 与 `test/`。作为所有原生端行为对齐的单一基准规范。 |
| `server/` | 服务端与插件桥接网关：`bridge/`（`@coda-omni/bridge`，独立 VM 沙盒插件运行时、洛雪脚本兼容层、HTTP Range 音频与封面代理、开放跨端同步快照 API）。 |
| `apple/` | **Apple 全端纯原生工程（干净室 SwiftUI，严禁复制外部 AGPL/GPL 源码）**：覆盖 `iOS`、`iPadOS`、`iPod touch`（最低 iOS 15.0 + 4 英寸小屏与横屏 Cover Flow 适配）、`macOS` 与 `watchOS`（`Shared/`、`CodaOmniApp/`、`CodaOmniWatch/`、`Config/`、`Tests/`）。 |
| `clients/` | **非 Apple 全平台纯原生客户端（严禁 WebView / Electron 套壳！）**：`web/`（原生 Web + PWA）、`windows/`（Rust + Win32 原生，保留 WPF 参考实现）、`linux/`（GTK4 / Qt 原生）、`android/`（Kotlin + Jetpack Compose + Media3 + QuickJS 原生，含 `wear/` Wear OS 模块）。 |
| `miniapps/` | **全平台原生小程序与轻应用（严禁 WebView 套壳页！）**：`wechat/`（微信小程序原生主源码）、`alipay/` 与 `douyin/`（自动化派生）、`quickapp/`（安卓快应用原生 `.ux`）、`harmonyos-atomic/`（鸿蒙元服务 ArkTS 原生）。 |
| `tools/` | 构建、联调、派生同步与全仓静态门禁脚本（全小写 `snake_case`）：`check_repo.py`、`dev_web.mjs` 等。 |
| `docs/` | 工程规范、架构设计、设计系统、插件契约、使用与构建手册及展示素材：`CONVENTIONS.md`、`ARCHITECTURE.md`、`DESIGN_SYSTEM.md`、`PLUGIN_PROTOCOL.md`、`BUILD.md`、`USAGE.md`、`images/`。 |

> 严禁将临时运行产物（如 `.coda-omni-data/`、`dist/`、`*.codaplugin`、`*.log`）提交到仓库工作区。

---

## 二、三条绝对红线（任何提交不得触碰）

1. **全端原生原则（零 Web 套壳）**：
   - `clients/windows/`、`clients/linux/`、`clients/android/`、`clients/watch/` 以及 `miniapps/*` 必须使用各自平台官方原生 UI 框架与原生音频引擎开发；
   - **严禁**使用 Electron、Tauri WebView、Android WebView、WKWebView 或小程序 `<web-view>` 套壳复用 `clients/web/` 页面。
   - 插件声明 HTTPS 授权回调时，仅允许 Windows 的 PluginWebAuthWindow 与 Android 的 PluginWebAuthDialog 在独立临时会话中嵌入授权页。Apple 端使用系统授权会话。禁止复用业务页面、注入提取脚本、读取网页 Cookie 或向页面开放原生对象。平台 SDK 和域名仅由外部插件提供。
2. **纯插件零内置原则（零内置商业平台 / 按需下载本地沙盒 / 严禁破解付费 DRM）**：
   - **Coda-Omni 主仓库严格零内置任何商业音乐平台代码、商业接口地址或商业平台 Logo 图标**，开箱即作为纯净本地无损音乐播放器运行；
   - 用户如需接入在线音乐平台，须自行配置外部插件分发中心（如独立部署的 `Coda-Omni-Hub` 或任意开源插件源），并在各端「音乐平台与插件中心」按需点击「下载」将 `.codaplugin` 插件包拉取至本机隔离沙盒（Windows/Linux/Web/小程序由 `coda-bridge` 运行，Android 由内置 QuickJS 运行，Apple 由内置 JavaScriptCore 运行），随时支持一键卸载；
   - **严禁**破解商业平台 VIP 付费锁、绕过 DRM 加密保护、绕过人机验证码或伪造越权凭据，同时继续兼容社区标准 `.codaplugin`（格式 1）、`.qplug` 与洛雪 `globalThis.lx` 脚本扩展。
3. **干净室与非商业原则**：
   - 所有源码、图标、算法与样式均为独立干净室实现，严禁复制受 AGPL / GPL 约束的外部项目源码或未获透明授权的商业素材；
   - 本项目采用 **PolyForm Noncommercial License 1.0.0**，严禁引入广告、内购、收费墙、第三方统计追踪 SDK 或变更非商业许可条款。

---

## 三、文件与标识符命名规范（严格区分大小写）

| 语言 / 模块 | 目录名 | 文件名 | 类型 / 组件 | 变量 / 函数 | 常量 |
| --- | --- | --- | --- | --- | --- |
| **TypeScript 核心与桥接 (`core/`, `server/bridge/`)** | `lowercase` | `kebab-case.ts` / `camelCase.ts` | `PascalCase` | `camelCase` | `UPPER_SNAKE_CASE` |
| **React TSX (`clients/web/src/`)** | `lowercase` | 组件 `PascalCase.tsx`，服务/工具 `kebab-case.ts` / `camelCase.ts`，Hook `useXxx.ts` | `PascalCase` | `camelCase` | `UPPER_SNAKE_CASE` |
| **CSS (`clients/web/src/styles/`)** | `lowercase` | `kebab-case.css` | 类名 / 变量 `kebab-case` | — | `--kebab-case` |
| **C# / WinUI (`clients/windows/`)** | `PascalCase` | `PascalCase.cs` / `.xaml` | `PascalCase` | `PascalCase`（方法）/`camelCase`（局部） | `PascalCase` |
| **Kotlin (`clients/android/`, `wearos/`)** | `lowercase` | `PascalCase.kt` | `PascalCase` | `camelCase` | `UPPER_SNAKE_CASE` |
| **Swift (`apple/`)** | `PascalCase` | `PascalCase.swift` | `PascalCase` | `camelCase` | `camelCase` |
| **Python (`tools/`)** | `lowercase` | `snake_case.py` | `PascalCase` | `snake_case` | `UPPER_SNAKE_CASE` |
| **小程序 / 快应用 / ArkTS (`miniapps/`)** | `kebab-case` | 页面 `kebab-case` / ArkTS `PascalCase.ets` | `PascalCase` | `camelCase` | `UPPER_SNAKE_CASE` |

---

## 四、统一代码格式与文件体积红线

1. **统一格式**：严格遵守 `.editorconfig`、`.gitattributes` 与 `.prettierrc.json`：
   - 全仓文本源码强制 **UTF-8（无 BOM）+ LF（`\n`）换行符 + 末尾单换行 + 无行尾空格**；
   - **缩进**：TS / TSX / JS / MJS / CSS / HTML / JSON / YAML / ETS / UX 为 **2 空格**；Python / Kotlin / Swift / C# / C++ / Rust / Gradle 为 **4 空格**；
   - **TS / TSX / JS / CSS**：JS/TS 用单引号、CSS 用双引号、句尾统一加分号、120 列宽、CSS 规则多行展开禁止压缩单行。
2. **单文件体积红线**：所有业务源码文件（TS / TSX / JS / CSS / PY / KT / CS / SWIFT / ETS / UX）**严禁超过 600 行**（不含锁定文件、生成物与三方 vendor）；超过时必须按职责合理拆分模块。

---

## 五、中文注释规范

1. **语言统一**：所有新增与修改的代码注释必须使用**简体中文**（保留必要英文技术术语如 API、CORS、Range、WASAPI、Media3、QuickJS）。
2. **文件头说明**：每个业务源码文件首行必须包含 1 行简洁准确的中文职责说明：
   - TS / TSX / JS / MJS / Swift / Kotlin / C# / ArkTS：`// 简明模块职责说明。`
   - CSS：`/* 简明样式模块职责说明。 */`
   - Python：`"""简明模块职责说明。"""`
3. **精炼克制**：仅在复杂算法、协议契约、平台兼容或安全边界处补充注释，禁止无意义废话注释。

---

## 六、提交前强制门禁（零报错方可视为完成）

每次提交或交付前，必须在仓库根目录运行全量门禁与测试：

```bash
python tools/check_repo.py
npm run typecheck
npm test
npm run build
```

或使用统一快捷命令：

```bash
npm run check
```

---

## 七、分支协作、PR 合并与发版规范

所有协作者与 AI 代理在提交改动时均须遵循本节流程，确保每次合入 `main` 前均通过全端自动化校验且粒度清晰可回滚。

1. **日常开发（建主题分支 → 提 PR → 合入 `main`）**：
   - 严禁日常功能/修复直接推送 `main`；
   - 每项独立功能或修复开短生命周期主题分支（如 `feat/direct-native-engine`、`fix/lyrics-ttml-ruby`、`docs/contributing-guide`），避免多个不相关改动捆绑进同一超大提交；
   - 推送分支并向 `main` **提 PR**，自动触发全端 CI（将 **Windows / Linux / Web / 小程序 / Android / Apple / Rust `cargo test`** 全部作为 Status Checks）；
   - **全部 Status Checks 全绿后，再通过 Squash/Merge 合入 `main`**。
2. **GitHub 分支保护 / Ruleset 推荐配置**（协作者高效不卡人）：
   - 勾选 **Require a pull request before merging** + **Require status checks to pass**（覆盖上述全端 CI 检查项）；
   - **Required approvals 设为 `0`**（或允许 `admin` 紧急旁路）：确保单人开发时仍可依靠全端 CI 守门合并，不被另一位协作者离线卡死；需要互相把关时随时发起 Review 即可。
3. **发版纪律**：
   - **严禁**把功能代码和升版本号混在同一个大 commit 里；
   - 等 `main` 上功能 PR 全部合入且全端 CI 全绿后，再单独提交一个 `chore(release): 0.1.x`（仅包含全端版本号与 `RELEASE_NOTES.md` 更新），然后打 `v0.1.x` tag 触发自动发版流水线。
4. **CI 完整性与依赖安全维护**：
   - 将 Rust Bridge 的 `cargo test`（`server/bridge-rs`）纳入 `.github/workflows/build-native-platforms.yml` 作为常驻必选 Status Check，避免依赖本地自觉运行；
   - 规范调整时同步更新 `CONTRIBUTING.md`，保持对外贡献指南与本文件一致；
   - 推送或巡检时如发现 GitHub Dependabot 漏洞告警（尤其是 Critical / High），应单独开修复分支升级依赖并走 PR 验证。
5. **AI 代理执行清单**：
   - 改动前先检查 `git status`，避免误暂存工作区中其他并行未提交文件；
   - 在主题分支完成最小职责改动并跑通本地门禁（涉及 Rust 桥接改动时加跑 `cargo test`）；
   - 推送分支、创建 PR，确认全端 Status Checks 全绿后再执行 Squash/Merge；未经用户明确要求，不强推 `main`、不跳过 CI。
