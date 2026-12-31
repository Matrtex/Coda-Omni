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
| AndroidX WebKit 1.12.1 | Apache-2.0 | Android 插件授权使用隔离的浏览器配置文件 |
| `io.github.kyant0:backdrop` 1.0.6 (`Kyant0/AndroidLiquidGlass`) | Apache-2.0 | Android 端顶层共享 Backdrop 实时模糊、物理光学折射、色散、高光与阴影渲染引擎（纯 Kotlin/AGSL，零 native `.so` 依赖、零商业/Apple 版权素材） |
| `io.github.kyant0:capsule` 2.1.3 (`Kyant0/Capsule`) | Apache-2.0 | Android 端 Apple G2 连续曲率胶囊与连续圆角几何形状库（纯 Kotlin，零 native `.so` 依赖） |
| Microsoft.Web.WebView2 SDK | BSD-3-Clause，见下方声明 | Windows 插件授权窗口专用，使用系统已安装的浏览器运行时 |
| Symphonia 及其解码与容器模块 | MPL-2.0 | 未修改的音频解码器，原版源码和对应版本见随包 RUST-NOTICES.txt 中的 crates.io 下载链接 |
| rodio、CPAL、rtrb、ureq | MIT 或 Apache-2.0，按各组件许可分发 | 音频解码、WASAPI 输出、无锁缓冲及本机音频流 |
| webview2-com、quick-xml、encoding_rs | MIT 或 Apache-2.0，encoding_rs 另含 BSD-3-Clause | Windows 原生客户端独立授权窗口、歌词与字符集解析 |
| lofty、rusqlite、SQLite | MIT、Apache-2.0 或公有领域，依组件而定 | 音频标签、曲库索引与全文检索 |
| lzma-rust2、tar、windows、windows-registry、embed-resource、static_vcruntime | Apache-2.0、MIT 或 Zlib，依组件而定 | Windows 原生向导、压缩、注册表与构建资源 |
| Google Fonts 精选海报展示字体（Abril Fatface、Audiowide、Black Ops One、Bungee、Cinzel Decorative、Monoton、Pirata One、Poiret One、Sedgwick Ave Display） | SIL OFL 1.1 | Windows 原生端详情页智能海报艺术字引擎内置展示字体（位于 `clients/windows/NativeLab/assets/fonts/`，见同目录 `OFL-NOTICE.txt`） |
| Google Fonts 开源展示字体集（Abril Fatface、Audiowide、Bungee、Cinzel、Major Mono Display、Metal Mania、Monoton、Orbitron、Sedgwick Ave Display、Syne） | SIL OFL 1.1 | Android 详情页海报级艺术字展示字体（`clients/android/app/src/main/assets/fonts/`） |
| Permanent Marker（Google Fonts） | Apache-2.0 | Android 详情页粗犷海报艺术字展示字体（`clients/android/app/src/main/assets/fonts/permanent_marker.ttf`） |

Windows Full 随附 RUST-NOTICES.txt，按锁定版本列出 Rust 构建依赖、随依赖提供的许可文件和源代码下载地址。第三方组件保留各自许可。Symphonia 原版源码也可从 [项目仓库](https://github.com/pdeljanov/Symphonia) 获取。

## 3. 公开协议与技术思路参考（干净室实现，未复制源码）

| 生态参考 | 在 Coda-Omni 中的协议/思路应用 |
| --- | --- |
| `KRC` / `LRCX` / `YRC` / `AMLL TTML`（参考 Lyricify / Bodian / AMLL 开放格式） | 全端统一的逐字时间轴歌词解析器（`core/src/lyrics/parser.ts` 与 Windows/Android/Linux 原生解析器） |
| `lyswht/lx-music-mobile` | 洛雪自定义音源脚本 `globalThis.lx` 扩展沙盒协议兼容 |
| `chthollyphile/folia-major` / `.codaplugin` Format 1 | 插件能力清单与目录/检索/播放/详情接口契约 |
| `jayfunc/BetterLyrics` / `youshen2/MeloX` | 封面氛围弥散背景、逐字聚焦与中心向两侧逐级虚化歌词动效、胶片颗粒质感与弹性滚动思路 |
| `sparkle-project/Sparkle` | 应用内检查更新、版本清单元数据与原地热更新交互思路 |

## 4. Microsoft.Web.WebView2 SDK 1.0.3124.44

Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * The name of Microsoft Corporation, or the names of its contributors
may not be used to endorse or promote products derived from this
software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

NOTICES AND INFORMATION
Do Not Translate or Localize

This software incorporates material from third parties. Microsoft makes certain
open source code available at https://3rdpartysource.microsoft.com, or you may
send a check or money order for US $5.00, including the product name, the open
source component name, and version number, to:

Source Code Compliance Team
Microsoft Corporation
One Microsoft Way
Redmond, WA 98052
USA

Notwithstanding any other terms, you may reverse engineer this software to the
extent required to debug changes to any libraries licensed under the GNU Lesser
General Public License.

----------------------------------------------------------------

Antlr3.Runtime 3.5.2-rc1 - BSD 3-Clause

[The "BSD license"]
Copyright (c) 2011 The ANTLR Project
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

 1. Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.
 2. Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in the
    documentation and/or other materials provided with the distribution.
 3. Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived from
    this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

---------------------------------------------------------

---------------------------------------------------------

StringTemplate4 4.0.9-rc1 - BSD 3-Clause

[The "BSD license"]
Copyright (c) 2011 The ANTLR Project
All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions
are met:

 1. Redistributions of source code must retain the above copyright
    notice, this list of conditions and the following disclaimer.
 2. Redistributions in binary form must reproduce the above copyright
    notice, this list of conditions and the following disclaimer in the
    documentation and/or other materials provided with the distribution.
 3. Neither the name of the copyright holder nor the names of its
    contributors may be used to endorse or promote products derived from
    this software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE AUTHOR ``AS IS'' AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES
OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED.
IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.

---------------------------------------------------------

## 5. Kyant0 Backdrop & Capsule (Apache License 2.0 NOTICE)

- `io.github.kyant0:backdrop:1.0.6` (`https://github.com/Kyant0/AndroidLiquidGlass`)
- `io.github.kyant0:capsule:2.1.3` (`https://github.com/Kyant0/Capsule`)

Copyright (c) Kyant0. Licensed under the Apache License, Version 2.0 (the "License");
you may not use these libraries except in compliance with the License.
You may obtain a copy of the License at http://www.apache.org/licenses/LICENSE-2.0.
Unless required by applicable law or agreed to in writing, software distributed under the License
is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.

合规说明：经核验 `io.github.neoruaa.glasmio:glasmio-glass:0.1.7` 传递依赖含 Apple CoreGlyphs 版权图标素材的 `glasmio-icons` 且要求 `minSdk=31`/`compileSdk=37`/Kotlin `2.4.21`，故未引入 `glasmio-*` 模块；改由同源上游纯 Apache-2.0 的 `kyant0:backdrop` 与 `kyant0:capsule` 提供底栏、播放胶囊与浮层的实时液态玻璃光学引擎，APK 内零 `glasmio_tapback`、`CoreGlyphs` 或 `sf_pro` 商业版权资产残留。
