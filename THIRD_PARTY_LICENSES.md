# 第三方开源组件、生态协议与干净室声明

## 1. 干净室独立实现说明
Coda-Omni 的核心音乐业务源码、算法、插件运行时、极简矢量图标与工程脚本均为从零独立编写（Clean-room Implementation），**未复制或直接移植**任何受 AGPL / GPL 约束的第三方项目源代码或商业受保护素材。

本项目严格遵循合规原则（不破解 VIP 付费锁、不绕过 DRM 加密保护），在公开协议、开放社区数据与生态互操作层面充分吸收成熟开源社区方案。

## 2. 直接使用的开源依赖与开放社区数据源

| 名称 | 许可证 | 用途与出处 |
| --- | --- | --- |
| `amll-dev/amll-ttml-db` | Community Open DB | 运行时按曲目 ID 优先获取高精度 AMLL TTML 逐字/双语/罗马音歌词（经由 `cdn.jsdelivr.net` 运行时按需下载） |
| `LRCLIB` (`lrclib.net`) | MIT / Open API | 社区开放同步 LRC 歌词回退数据源 |
| `bilalgursen/liquid-glass`（经 `leishifu666/LeiBox` 收录） | MIT | 原生 Web 端 WebGL2 物理光学折射液态玻璃 React 组件引擎（位于 `clients/web/src/vendor/liquid-glass/`，完整保留原 [LICENSE](clients/web/src/vendor/liquid-glass/LICENSE)） |
| `lucide-icons/lucide` (`lucide-react`) | ISC | 极简清晰界面矢量图标体系与 Web 图标组件 |
| `@ui-sdk/core` / `@ui-sdk/react` | MIT | 液态玻璃组件无障碍交互原语（Button / SegmentedControl / Slider / Switch / Toast） |
| `tailwindcss` / `@tailwindcss/vite` | MIT | Web 端样式原子类与主题构建支持 |
| `react` / `react-dom` | MIT | 原生 Web 端组件渲染框架 |
| `vite` / `@vitejs/plugin-react` | MIT | Web 端构建与开发服务器 |
| `typescript` | Apache-2.0 | 静态类型检查与编译 |
| Symphonia 及其解码与容器模块 | MPL-2.0 | 未修改的音频解码器，原版源码和对应版本见随包 RUST-NOTICES.txt 中的 crates.io 下载链接 |
| rodio、CPAL、rtrb、ureq | MIT 或 Apache-2.0，按各组件许可分发 | 音频解码、WASAPI 输出、无锁缓冲及本机音频流 |
| lofty、rusqlite、SQLite | MIT、Apache-2.0 或公有领域，依组件而定 | 音频标签、曲库索引与全文检索 |
| lzma-rust2、tar、windows、windows-registry、embed-resource、static_vcruntime | Apache-2.0、MIT 或 Zlib，依组件而定 | Windows 原生向导、压缩、注册表与构建资源 |

Windows Full 随附 RUST-NOTICES.txt，按锁定版本列出 Rust 构建依赖、随依赖提供的许可文件和源代码下载地址。第三方组件保留各自许可。Symphonia 原版源码也可从 [项目仓库](https://github.com/pdeljanov/Symphonia) 获取。

## 3. 公开协议与技术思路参考（干净室实现，未复制源码）

| 生态参考 | 在 Coda-Omni 中的协议/思路应用 |
| --- | --- |
| `KRC` / `LRCX` / `YRC` / `AMLL TTML`（参考 Lyricify / Bodian / AMLL 开放格式） | 全端统一的逐字时间轴歌词解析器（`core/src/lyrics/parser.ts` 与 Windows/Apple/Android/Linux 原生解析器） |
| `lyswht/lx-music-mobile` | 洛雪自定义音源脚本 `globalThis.lx` 扩展沙盒协议兼容 |
| `chthollyphile/folia-major` / `.codaplugin` Format 1 | 插件能力清单与目录/检索/播放/详情接口契约 |
| `jayfunc/BetterLyrics` / `youshen2/MeloX` | 封面氛围弥散背景、逐字聚焦与中心向两侧逐级虚化歌词动效、胶片颗粒质感与 iOS 弹性滚动思路 |
| `sparkle-project/Sparkle` | 应用内检查更新、版本清单元数据与原地热更新交互思路 |
