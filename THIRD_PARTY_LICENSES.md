# 第三方开源组件与干净室声明

## 1. 干净室独立实现说明
Coda-Omni 的核心音乐业务源码、算法、插件运行时、矢量图标与工程脚本均为从零独立编写（Clean-room Implementation），**未复制或直接移植**任何受 AGPL / GPL 约束的第三方项目源代码或素材文件。

本项目在公开协议互操作层面兼容 `.codaplugin`（格式 1）与洛雪自定义音源（`globalThis.lx`）接口契约，以保障用户的插件可在全平台无缝延续。

## 2. 直接使用的开源依赖与三方组件

| 名称 | 许可证 | 用途与出处 |
| --- | --- | --- |
| `bilalgursen/liquid-glass`（经 `leishifu666/LeiBox` 收录） | MIT | 原生 Web 端 WebGL2 物理光学折射液态玻璃 React 组件引擎（位于 `clients/web/src/vendor/liquid-glass/`，完整保留原 [LICENSE](clients/web/src/vendor/liquid-glass/LICENSE)） |
| `@ui-sdk/core` / `@ui-sdk/react` | MIT | 液态玻璃组件无障碍交互原语（Button / SegmentedControl / Slider / Switch / Toast） |
| `tailwindcss` / `@tailwindcss/vite` | MIT | Web 端样式原子类与主题构建支持 |
| `react` / `react-dom` | MIT | 原生 Web 端组件渲染框架 |
| `vite` / `@vitejs/plugin-react` | MIT | Web 端构建与开发服务器 |
| `typescript` | Apache-2.0 | 静态类型检查与编译 |
| `lucide-react` | ISC | 界面矢量图标库 |
