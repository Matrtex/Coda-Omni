# Coda-Omni 项目工程与代码规范

> 本规范与仓库根目录 [AGENTS.md](../AGENTS.md)、[.editorconfig](../.editorconfig)、[.prettierrc.json](../.prettierrc.json) 及自动门禁 [tools/check_repo.py](../tools/check_repo.py) 保持严格一致。

## 1. 仓库顶层目录分类铁律

根目录统一收敛为 6 个全小写业务顶层目录，禁止在根目录或大目录顶层散乱平铺业务文件：

```text
.
├── core/                       # 跨端共享无平台依赖核心引擎（@coda-omni/core）
│   ├── src/
│   │   ├── models/             # 领域模型、音质与码率格式化
│   │   ├── plugin/             # .codaplugin 清单校验与协议类型
│   │   ├── lyrics/             # LRC / YRC / AMLL TTML 逐字歌词解析与游标
│   │   ├── player/             # 播放队列纯函数状态机
│   │   ├── color/              # 封面四色流光主色调量化
│   │   ├── analytics/          # 听歌报告多周期聚合
│   │   └── design/             # 4px 网格与排版 Design Tokens
│   ├── native/                 # Rust 音频引擎
│   ├── library/                # SQLite 曲库
│   └── test/                   # 核心单元测试
├── server/
│   ├── bridge-rs/              # Rust + QuickJS 本地网关
│   └── bridge/                 # 本地/自托管 Node.js 插件桥接与代理服务（@coda-omni/bridge）
├── clients/                    # 各平台纯原生客户端（严禁任何 WebView / Electron 套壳）
│   ├── web/                    # Phase 1：原生 Web 端（React 19 + Vite + PWA）
│   ├── windows/                # Rust / Win32 原生桌面端，保留 WPF 设计资源
│   ├── linux/                  # Phase 3：GTK4 / Libadwaita 纯原生桌面端
│   └── android/                # Phase 4：Kotlin + Jetpack Compose + Media3 + QuickJS（含 wear/）
├── miniapps/                   # 全平台原生小程序与轻应用（严禁 WebView 套壳页）
│   ├── wechat/                 # 微信小程序原生主源码
│   ├── alipay/                 # 自动派生的支付宝小程序
│   ├── douyin/                 # 自动派生的抖音小程序
│   ├── quickapp/               # 安卓快应用原生 .ux
│   └── harmonyos-atomic/       # 鸿蒙元服务 ArkTS 原生
├── tools/                      # 开发联调、派生构建与静态门禁脚本（snake_case）
└── docs/                       # 项目文档手册与展示素材
```

## 2. 命名与大小写约定
- **目录**：除 C# 生态惯例目录外，全仓目录一律全小写或 `kebab-case`。
- **TypeScript / React**：组件文件与组件名 `PascalCase.tsx`；工具/服务/样式 `kebab-case` 或 `camelCase`；Hook `useXxx.ts`；禁止新增 `var`。
- **CSS**：所有样式表按职责拆分存放于 `clients/web/src/styles/`，文件名、类名与自定义变量统一 `kebab-case`，禁止压缩单行规则。
- **Python**：`snake_case.py` 与 `snake_case` 函数变量，`PascalCase` 类，`UPPER_SNAKE_CASE` 常量。

## 3. 格式化、行尾与体积红线
- 全仓源码强制 **UTF-8（无 BOM）+ LF（`\n`）换行符 + 末尾单换行 + 无行尾空格**。
- 业务源码文件**严格禁止超过 600 行**（由 `tools/check_repo.py` 强制校验）；超过必须按职责拆分模块。
- 每个业务源码文件首行必须带 1 行简明简体中文职责说明注释。

## 4. 三条项目红线
1. **全端原生零套壳**：所有非 Web 端必须采用各自平台官方原生 UI 框架与原生音频引擎，严禁套壳 WebView / Electron。
2. **纯净宿主不发插件**：绝不在本仓库内置、预置或发布任何商业音乐平台插件与抓取源码。
3. **非商业合规**：严守 `PolyForm Noncommercial 1.0.0`，不接入任何广告、付费墙或第三方统计追踪 SDK。
