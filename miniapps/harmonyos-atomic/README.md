# Coda-Omni 鸿蒙元服务（HarmonyOS Atomic Service）

本目录为 **HarmonyOS NEXT（API 12+）纯原生 ArkTS Stage 模型元服务**（免安装即点即用），包含完整轻应用页面与 2×4 桌面元服务播控卡片，零 `Web` 组件套壳。

## 核心原生能力

- **ArkUI Declarative 界面**：基于 `Tabs`、`List`、`Slider` 与原生 `backdropBlur` 液态毛玻璃渲染，提供推荐、聚合搜索、沉浸式正在播放（同步时间轴歌词与偏移微调）与听歌报告四大板块。
- **`@kit.MediaKit` (`AVPlayer`)**：纯原生系统媒体播放管道，支持顺序/单曲/随机队列与拖动定位。
- **`@kit.NetworkKit` (`http`)**：直连自托管 `Coda-Omni Bridge` 协议网关。
- **`@kit.FormKit` (`FormExtensionAbility`)**：提供桌面 2×4 元服务原生播控卡片（`CodaOmniCard.ets`），支持在桌面直接唤醒播放与切歌。

## 构建与运行

1. 使用 **DevEco Studio 5.0+** 打开 `miniapps/harmonyos-atomic/`。
2. 确认配置签名信息后，点击 Run 运行至 HarmonyOS 模拟器或真机。
3. 启动局域网或开发机的 `Coda-Omni Bridge`（默认 `http://127.0.0.1:4318`），在元服务首页填入地址即可连接。

## 纯净宿主声明

- 不内置、不预置、不分发任何第三方商业音乐平台插件。
- 遵循仓库 `LICENSE`（PolyForm Noncommercial License 1.0.0），严禁用于任何商业用途。
