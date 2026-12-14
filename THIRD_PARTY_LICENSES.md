# 第三方开源组件与干净室声明

## 1. 干净室独立实现说明
Coda-Omni 的全部源码、算法、视觉样式表、矢量图标与工程脚本均为从零独立编写（Clean-room Implementation），**未复制或直接移植**任何受 AGPL / GPL 约束的第三方项目源代码或素材文件。

本项目在公开协议互操作层面兼容 `.codaplugin`（格式 1）与洛雪自定义音源（`globalThis.lx`）接口契约，以保障用户的插件投资可在全平台无缝延续。

## 2. 直接使用的开源依赖

| 包名 | 许可证 | 用途 |
| --- | --- | --- |
| `react` / `react-dom` | MIT | 原生 Web 端组件渲染框架 |
| `vite` / `@vitejs/plugin-react` | MIT | Web 端构建与开发服务器 |
| `typescript` | Apache-2.0 | 静态类型检查与编译 |
| `lucide-react` | ISC | 界面矢量图标库 |
