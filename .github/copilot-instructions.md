# Coda-Omni 仓库级工程约束

- 必须严格遵守仓库根目录的 `AGENTS.md` 与 `docs/CONVENTIONS.md`。
- 根目录仅允许 7 大顶层业务目录：`core/`、`server/`、`apple/`、`clients/`、`miniapps/`、`tools/`、`docs/`。
- **全端原生原则**：严禁使用 Electron、WebView 或小程序 `<web-view>` 套壳复用 Web 页面。
- **纯净宿主原则**：严禁内置、预置或发布任何商业音乐平台插件与抓取源码。
- 所有业务源码文件须 `<= 600` 行，强制 UTF-8 无 BOM + LF 换行 + 首行简体中文模块职责说明。
- 提交前必须执行 `npm run check`（涵盖 `python tools/check_repo.py`、`typecheck`、`test`、`build`）并保证全部通过。
