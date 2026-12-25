# 贡献指南 / Contributing Guide

简体中文 | English

---

## 简体中文

感谢你考虑为 **Coda-Omni** 贡献原生客户端代码、共享核心算法、文档或问题反馈！

### 1. 重要合规前置（严禁任何形式商用 & 合规多平台原则）
在提交任何 Pull Request 之前，请确认你理解并遵守本仓库的 [PolyForm Noncommercial 1.0.0 许可证](LICENSE) 与 [AGENTS.md](AGENTS.md)：
- **严禁商用**：本仓库全部源码、设计与资源严格禁止任何形式的直接或间接商业使用。
- **纯插件零内置与版权红线**：本仓库严格零内置任何商业音乐平台适配器代码、接口域名或商业平台 Logo，仅提供纯净本地离线无损播放与标准 `.codaplugin` / `.qplug` / `globalThis.lx` 隔离沙盒按需下载引擎；严禁破解商业平台 VIP 付费锁、绕过 DRM 加密或人机验证码、伪造越权凭据，也不得提交侵权音频或未获授权的第三方受限源码。
- Windows 默认构建使用 Rust、Win32 和 Direct2D。WPF 工程保留品牌、矢量资源和历史行为对照，修改播放器后请按 [Windows 验证步骤](docs/WINDOWS_MIGRATION.md) 回归。
- **全端原生原则**：桌面端、移动端、手表端与小程序/轻应用均采用各平台原生技术栈独立构建，请勿提交 WebView / Electron 套壳实现。仅 Windows 的 PluginWebAuthWindow（含 NativeLab 的独立授权窗）和 Android 的 PluginWebAuthDialog 可在隔离会话中展示插件声明的 HTTPS 授权页，禁止加载业务页面、注入提取脚本、读取网页 Cookie 或向页面开放原生对象。

### 2. 开发与提交流程（建主题分支 → 提 PR → 合入 `main`）
1. **建主题分支**：从最新 `main` 分支拉取短生命周期主题分支，按单一职责命名（例如 `feat/direct-native-engine`、`fix/lyrics-ttml-ruby`）。
2. **遵守工程规范**：遵循 [AGENTS.md](AGENTS.md) 与 [docs/CONVENTIONS.md](docs/CONVENTIONS.md) 的目录边界、命名规范、600 行单文件上限与中文注释规范。
3. **本地预检**：提交前在仓库根目录通过本地自动化门禁（涉及 Rust 桥接改动时一并执行 `cargo test`）：
   ```bash
   npm run check
   ```
4. **提 PR 并通过全端 CI**：将主题分支推送后发起 Pull Request 至 `main`，自动触发全端 CI 校验（**Windows / Linux / Web / 小程序 / Android / Apple / Rust `cargo test`** 全部作为 Status Checks）。
5. **全绿后合入（分支保护推荐）**：确认所有 Status Checks 全部通过后再执行 **Squash/Merge** 合入 `main`；仓库推荐配置 **Require a pull request before merging** + **Require status checks to pass**，并将 **Required approvals 设为 `0`**（或允许 `admin` 紧急旁路），兼顾 CI 守门与小团队效率。
6. **发版与安全纪律**：勿将功能改动与版本号升级混入同一提交；功能 PR 都合完且 `main` 全绿后，再单独提交 `chore(release): 0.1.x` 并打 `v0.1.x` tag。定期排查并修复 GitHub Dependabot 依赖漏洞告警。
7. **提交信息规范**：遵循中文 Conventional Commits 格式（例如 `feat: 实现原生 Windows WASAPI 双轨播放引擎`、`fix: 修复 TTML 对唱声部对齐偏差`）。

---

## English

Thank you for helping improve **Coda-Omni**!

### 1. License & Compliance Prerequisites
- **Strictly Non-Commercial**: All original contributions are licensed under [PolyForm Noncommercial 1.0.0](LICENSE). Commercial use is strictly prohibited.
- **Zero Built-in Commercial Platforms & Clean-Room**: This repository ships zero commercial music platform adapters, API endpoints, or commercial brand logos. It focuses on local lossless playback and an on-demand sandboxed plugin runtime (`.codaplugin`, `.qplug`, `globalThis.lx`). Do not circumvent commercial VIP/DRM/CAPTCHA protections, forge credentials, bundle infringing media, or copy AGPL/GPL-licensed source code.
- **Native-First Architecture**: Every platform client under `clients/` and `miniapps/` must be built with its native UI and audio stack (no WebView / Electron wrappers). Only the isolated Windows (including NativeLab) and Android authorization dialogs may display plugin-declared HTTPS consent pages. Keep provider logic in external plugins and never inject scripts, read browser cookies or expose native objects.

### 2. Development Workflow (Branch → PR → Merge to `main`)
1. **Create a short-lived topic branch** off the latest `main` (e.g. `feat/direct-native-engine`, `fix/lyrics-ttml-ruby`).
2. Follow [AGENTS.md](AGENTS.md) and [docs/CONVENTIONS.md](docs/CONVENTIONS.md) (file size `<= 600` lines, UTF-8 + LF, consistent formatting).
3. Run the local verification gate before opening a PR (plus `cargo test` for Rust bridge changes):
   ```bash
   npm run check
   ```
4. **Open a Pull Request** targeting `main` to trigger full cross-platform CI (with **Windows / Linux / Web / Mini-Apps / Android / Apple / Rust `cargo test`** all tracked as Status Checks).
5. **Squash/Merge** into `main` only after all Status Checks are green. Recommended branch protection / ruleset: **Require a pull request before merging** + **Require status checks to pass**, with **Required approvals set to `0`** (or admin bypass allowed) so CI gates merges without blocking solo work.
6. **Release & Security Hygiene**: Keep feature PRs separate from version bumps. Once feature PRs are merged and `main` is green, create a standalone `chore(release): 0.1.x` commit and tag `v0.1.x`. Regularly triage and fix GitHub Dependabot alerts.
