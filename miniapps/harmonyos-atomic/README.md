# Coda-Omni 鸿蒙元服务（HarmonyOS Atomic Service）

本分支支持 [Windows 和 Android](../../README.md#支持平台)。此目录保留鸿蒙元服务参考工程，联调时请查阅 [Bridge API 契约](../../docs/bridge-api-contract.md)。

本目录为 **HarmonyOS NEXT（API 12+）纯原生 ArkTS Stage 模型元服务**（免安装即点即用），包含完整轻应用页面与 2×4 桌面元服务播控卡片，零 `Web` 组件套壳。

## 核心原生能力

- **ArkUI Declarative 界面**：基于 `Tabs`、`List`、`Slider` 与原生 `backdropBlur` 液态毛玻璃渲染，提供推荐、聚合搜索、沉浸式正在播放（同步时间轴歌词与偏移微调）与听歌报告四大板块。
- **`@kit.MediaKit` (`AVPlayer`)**：纯原生系统媒体播放管道，支持顺序/单曲/随机队列与拖动定位。
- **`@kit.NetworkKit` (`http`)**：直连自托管 `Coda-Omni Bridge` 协议网关。
- **`@kit.FormKit` (`FormExtensionAbility`)**：提供桌面 2×4 元服务原生播控卡片（`CodaOmniCard.ets`），支持在桌面直接唤醒播放与切歌。

## 构建与运行

1. 使用 **DevEco Studio 5.0+** 打开 `miniapps/harmonyos-atomic/`。
2. 确认配置签名信息后，点击 Run 运行至 HarmonyOS 模拟器或真机。
3. 启动设备可访问的 `Coda-Omni Bridge`（`http://127.0.0.1:4318` 仅适用于同机调试），在元服务首页填入地址即可连接。

## 合规与非商业许可声明

- 连接本地或自托管 `Coda-Omni Bridge` 使用多平台公开/用户授权音源，严禁破解商业平台 VIP 付费锁或绕过 DRM 加密保护。
- 遵循仓库 `LICENSE`（PolyForm Noncommercial License 1.0.0），严禁用于任何商业用途。
