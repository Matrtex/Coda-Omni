# 贡献指南 / Contributing Guide

简体中文 | English

---

## 简体中文

感谢你考虑为 **Coda-Omni** 贡献原生客户端代码、共享核心算法、文档或问题反馈！

### 1. 重要合规前置（严禁任何形式商用 & 严禁提交商业平台插件）
在提交任何 Pull Request 之前，请确认你理解并遵守本仓库的 [PolyForm Noncommercial 1.0.0 许可证](LICENSE) 与 [AGENTS.md](AGENTS.md)：
- **严禁商用**：本仓库全部源码、设计与资源严格禁止任何形式的直接或间接商业使用。
- **纯净宿主红线**：严禁向本仓库提交任何内置第三方音乐平台抓取逻辑、商业音源插件包、侵权音频或未获授权的第三方受限源码。
- **全端原生原则**：桌面端、移动端、手表端与小程序/轻应用均采用各平台原生技术栈独立构建，请勿提交 WebView / Electron 套壳实现。

### 2. 开发与提交流程
1. 从 `main` 分支拉取最新代码，按主题创建分支（例如 `feat/windows-wasapi-engine` 或 `fix/lyrics-ttml-ruby`）。
2. 遵循 [AGENTS.md](AGENTS.md) 与 [docs/CONVENTIONS.md](docs/CONVENTIONS.md) 的目录边界、命名规范、600 行单文件上限与中文注释规范。
3. 提交前必须通过全部自动化门禁：
   ```bash
   npm run check
   ```
4. 提交信息遵循中文 Conventional Commits 格式（例如 `feat: 实现原生 Windows WASAPI 双轨播放引擎`、`fix: 修复 TTML 对唱声部对齐偏差`）。

---

## English

Thank you for helping improve **Coda-Omni**!

### 1. License & Compliance Prerequisites
- **Strictly Non-Commercial**: All original contributions are licensed under [PolyForm Noncommercial 1.0.0](LICENSE). Commercial use is strictly prohibited.
- **Clean-Room & Zero Built-in Plugins**: Do not submit third-party commercial music platform scrapers, bundled plugins, or copy AGPL/GPL-licensed source code.
- **Native-First Architecture**: Every platform client under `clients/` and `miniapps/` must be built with its native UI and audio stack (no WebView / Electron wrappers).

### 2. Development Workflow
1. Branch off `main` with a clear topic name.
2. Follow [AGENTS.md](AGENTS.md) and [docs/CONVENTIONS.md](docs/CONVENTIONS.md) (file size `<= 600` lines, UTF-8 + LF, consistent formatting).
3. Run the full verification gate before opening a PR:
   ```bash
   npm run check
   ```
