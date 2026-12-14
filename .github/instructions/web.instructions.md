---
applyTo: "core/**,server/bridge/**,clients/web/**"
---

# Core / Bridge / Web 端开发规范

- 严格遵守 `.editorconfig` 与 `.prettierrc.json`（2 空格缩进、TS/JS 单引号、CSS 双引号、句尾分号、LF 换行）。
- 样式表按职责拆分至 `clients/web/src/styles/*.css`（`kebab-case`），单文件不超过 600 行。
- React 组件使用 `PascalCase.tsx`，首行必须带 1 行简体中文模块说明注释。
- `server/bridge/` 的插件沙盒禁止暴露 Node 原生模块，代理端点必须保留 SSRF 内网地址阻断。
- 修改后必须运行 `npm run check`。
