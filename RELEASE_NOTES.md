## v0.1.22 (2026-12-31)

### 简体中文

- **全端通用 / 核心与 Bridge**
  - 引入分段点播、跨片定位与队列下一首预热机制：在 `@coda-omni/core`、`bridge-rs` 与 Android 本地宿主间统一基于帧的片段时钟、时间线与分段错误契约，加固分段流归属隔离、EOF 校验、Seek 边界刷新、`native-queue-timeout` 有界重试与孤儿流数据回收。
  - 新增通用评论发表与两步验证（2FA）契约：支持已认证插件原地发表歌曲评论，串行化音源会话并在入队前校验账号变更与会话吊销状态（冲突映射为 `409`）；支持平台无关的 2FA 渠道切换与验证码重发。
  - 强化插件宿主与音质对齐：Rust Bridge 对通过 SHA-256 完整性与路径边界校验的原生扩展默认自动启用，加固插件下载重试与镜像回退；全端对齐音质名称、选中态与插件目录，修复喜欢列表分页与恢复时的重复计数。
- **Windows 桌面端**
  - 升级 V2 唱片内页（Record Index）界面：重构「设置」与「音乐平台」页面，支持已安装音源拖拽排优、停用组折叠与插件按需安装，并移除装饰性分区编号与冗余前缀留白。
  - 新增 720p–4K 界面缩放与窗口自适配：支持自动或手动保存 75%–175% 界面缩放与输入坐标重排；优化窗口控制区悬停动效与主色协调，恢复专辑与歌单详情页左图右文经典排版。
  - 升级海报级艺术字与桌面歌词混搭配色：歌手详情页内置 23 套智能海报艺术字与封面主色无缝融底引擎；透明桌面歌词支持深底/浅底双球跨卡自由混搭配色与跟随封面取色；播放大屏支持内联评论查看与原地发表，修复暂停态首次进入播放大屏未触发歌词加载、音质切换失败阶段上报、陈旧播放时长残留与分段流失败误回退，自动消隐更新横幅并修复悬浮提示裁切。
- **Android 移动端（含 Wear OS）**
  - 推出「唱片室」极简主页：保留音源筛选与右上角主音源用户头像，去除旧版冗余翻面/扇形菜单，将原有功能统一收口至「我的」与设置入口，同时支持切换编辑画廊与六格快选。
  - 重构「我的」账号区与「我的音源 / 插件商店」：账号区落地主音源置顶的可中断弹簧叠卡，展开底部新增低存在感收起入口并保持视口焦点锚定；「音乐平台与账号」分离「我的音源」与「插件商店」，「我的音源」改为常驻展开并支持拖拽排优，同时通用修复平台小图标纯白方块渲染异常与「全部音源」聚合搜索按主音源/音源优先级稳定重排。
  - 完善详情页、全屏歌词与播放内核：歌手详情页内置 23 套艺术字与封面主色融底，新增自建歌单全屏详情页（支持 1:1 自定义封面）与播放大屏内联发评；全屏歌词底栏升级 4 颗独立液态玻璃圆钮、消除音质/音频输出玻璃浮层底部黑角裁切并彻底剥离 `<00:21.975>` 等原始内联时间戳泄漏；加固 Media3 / MediaCodec 分段播放、播放中 Seek 旧输出静音隔离、连续 Range 续传校验与热切换会话隔离。
  - Wear OS 手表端尚未正式上线与专项优化，仅随共享模块与版本参考构建。
- **Linux 桌面端**
  - 当前尚未进入专项优化阶段；本次修复 `coda_omni_linux` 缺少 `__main__.py` 启动入口的问题，补充 `.deb` 打包结构校验，并随版本同步构建。
- **Web / 小程序**
  - 当前尚未进入专项优化阶段；仅随版本同步构建与版本对齐。

#### 下个版本规划与说明

- **音源现状说明**：目前**网易云音乐**与**酷狗音乐**已稳定可用；**QQ 音乐**已支持歌单同步（开发者目前暂未持有 QQ 音乐 VIP 账号，尚未完成会员播放实测）；部分其他音源当前仍存在无法播放的情况。
- **下版本重点方向**：下一版本将重点攻关**音乐播放核心逻辑稳定性**与**全音源真实可用性验证**（涵盖 QQ 音乐 VIP 及其他生态音源，确保每个音源都能真实稳定播放，而不只是停留在列表中），同时持续打磨双端 UI 交互细节。
- **升级与反馈呼吁**：建议大家发现新版本后及时更新以获得最新修复与体验，使用中遇到任何播放或界面问题，欢迎随时提交 GitHub Issue 反馈。

- **安装与升级**
  - Windows x64 请运行 `Coda-Omni-0.1.22-Windows-x64-Full-Setup.exe`。v0.1.19 及以上也可确认应用内更新提示后覆盖升级。
  - 手机和平板请用 `Coda-Omni-0.1.22-Android.apk`（沿用正式签名，可覆盖同签名旧版）；`Coda-Omni-0.1.22-WearOS.apk` 仅作为手表端参考构建包附带。
  - Linux 参考包为 `Coda-Omni-0.1.22-Linux-amd64.deb`。下载后可用 `SHA256SUMS.txt` 核对文件摘要。

### English

- **Cross-platform / Core & Bridge**
  - Introduced segmented on-demand streaming, cross-segment seeking, and next-track queue prefetch: unified frame-based fragment clock, timeline, and segment error contracts across `@coda-omni/core`, `bridge-rs`, and the Android local host, hardening stream ownership isolation, EOF verification, seek bound refresh, bounded retry on `native-queue-timeout`, and orphan data reclamation.
  - Added generic comment posting and two-factor authentication (2FA) contracts: authenticated plugins can post comments inline with serialized source sessions and pre-dispatch revocation/account-change checks (`409` on conflict); added platform-agnostic 2FA channel switching and verification code resend.
  - Hardened plugin hosts and audio quality alignment: Rust Bridge automatically enables native extensions that pass SHA-256 integrity and path-boundary verification, with stronger download retry/mirror fallback; aligned quality labels and selected states with plugin catalogs across clients and fixed duplicate favorite counts on restore/pagination.
- **Windows Desktop**
  - Upgraded to the V2 Record Index UI for Settings and Music Platforms, supporting drag-to-reorder source priority, collapsible disabled groups, on-demand plugin installation, and cleaner headings without decorative section numbers.
  - Added automatic and saved 75%–175% interface scaling for 720p–4K displays with reflowed layout and input hit-testing; refined window control hover contours and restored the classic side-by-side album/playlist detail layout.
  - Introduced 23 poster-grade artist wordmarks with cover-mood backdrop blending, paired dual-orb cross-card color mixing for transparent desktop lyrics (plus cover-following colors), and inline comment posting on the playback stage; fixed automatic lyric loading when entering the playback stage while paused, quality-switch failure stage reporting, stale pre-playback duration, segmented-failure fallback guards, auto-dismissing update banners, and tooltip clipping.
- **Android Mobile & Wear OS**
  - Introduced the minimalist Record Room home screen: retains the source filter and top-right primary-source user avatar while removing the legacy redundant flip/radial menu and consolidating those entries into the Me tab and Settings, alongside switchable editorial and quick-grid layouts.
  - Redesigned the Me tab account section with a spring-physics stacked source deck (including a subtle bottom collapse control with viewport anchoring) and separated My Sources (always expanded, drag-to-reorder) from the Plugin Store; fixed solid-white square rendering for platform small icons and enforced primary-source and source-order priority ranking for aggregate search across all sources.
  - Added 23 poster artist wordmarks with cover-mood blending, full-screen custom playlist detail pages (1:1 custom covers), inline comment posting, 4 staggered liquid-glass round controls in the full-screen lyrics footer, bottom black-corner clipping fixes on the quality and audio-output glass overlays, and stripping of raw inline `<00:21.975>` timestamps; hardened Media3/MediaCodec segmented playback, while-playing seek output quiescing, contiguous range resume verification, and hot-switch session isolation.
  - Wear OS is not yet officially launched or optimized for watches; built only as a reference artifact alongside the shared module.
- **Linux Desktop**
  - Not yet in a dedicated optimization phase; fixed the missing `__main__.py` entry point for `coda_omni_linux`, added `.deb` packaging verification, and built alongside the release.
- **Web / Miniapps**
  - Not yet in a dedicated optimization phase; built and version-aligned alongside the release.

#### Next Release Plan & Notes

- **Current Audio Source Status**: **NetEase Cloud Music** and **Kugou Music** are currently stable and ready for daily use; **QQ Music** supports playlist synchronization (the developer does not currently hold a QQ Music VIP account, so VIP playback has not yet been live-tested); several other audio sources still cannot play tracks reliably.
- **Focus for the Next Release**: The next release will focus on **core audio playback stability** and **real-world playability verification across all audio sources** (including QQ Music VIP and other ecosystem sources, ensuring every source plays reliably rather than merely appearing in lists), alongside continued UI/UX polish on Windows and Android.
- **Upgrade & Feedback**: Please update promptly when a new release is available for the latest fixes and improvements. If you encounter any playback or UI issues, please open a GitHub Issue.

- **Install and upgrade**
  - Run `Coda-Omni-0.1.22-Windows-x64-Full-Setup.exe` on Windows x64. Version 0.1.19 and later also support confirmed in-app updates.
  - Use `Coda-Omni-0.1.22-Android.apk` for phones and tablets (supports in-place upgrades from builds signed with the same release key); `Coda-Omni-0.1.22-WearOS.apk` is included only as a reference build artifact.
  - The Linux reference package is `Coda-Omni-0.1.22-Linux-amd64.deb`. Check downloaded files against `SHA256SUMS.txt`.

---

## v0.1.21 (2026-12-29)

### 简体中文

- **插件宿主与 Bridge**
  - 仅 Rust Bridge 支持原生扩展。首次从本机配置的 HTTPS 目录安装时，校验目录与包的发布来源、插件 ID、包和原生库摘要后可自动授权。重装或更新只续授同源且仍有效的旧授权。换源、来源不明或已撤权时需重新确认。本地 ZIP、普通 URL 和开发目录不会自动获得或继承授权。
  - 刷新目录时，已安装插件有新版或低于最低版本会触发检查。只有摘要有效、版本严格更高的包才会自动安装。Rust Bridge 逐段比较数字，缺位补零，忽略 v/V 前缀和预发布、构建后缀。
  - Rust Bridge 在更新和卸载之前记录恢复信息，确认旧进程退出后才切换目录。Node Bridge 和 Android 本地宿主在写表和激活成功后才删除备份，失败时尝试恢复旧版。重启后继续恢复需要完整日志、可读且有效的注册表和可用存储。原有社区镜像回退只处理支持的下载地址，不覆盖 GitHub Releases。
  - Rust Bridge 可预热和复用已授权的原生扩展进程，减少播放等待。取消请求或停用插件时回收进程，并加强动态库加载、进程通信和音频探测检查。修复无头像账号刷新资料时可能中断播放的问题。
  - Windows、Android 手机与平板、Linux 和 Web 优先标明试听，再显示音源返回的实际音质（`actualQuality`）。
- **Windows 桌面端**
  - 正式版与隔离试用版共用 NativeLab 源码。切歌时显示「解析中」，舞台和音乐平台页使用一致的音质名称。播放解析超时调整为 65 秒，避免在 Bridge 返回错误之前断开。音频缓存改为原子写入，自动清理缺少有效元数据的缓存文件。
  - 原生扩展被拦截时会显示原因。重新授权请在「音乐平台」的「更多」菜单选择「启用原生扩展」。完整性校验失败时先重装插件。侧栏和音乐平台页显示插件更新进度，失败后可重试。
- **Android 移动端（含 Wear OS）**
  - 手机和平板在前台检查本地插件更新，校验下载摘要并限制 ZIP 解压规模。恢复受阻时暂时隔离本地插件，可刷新重试。连接远程 Bridge 时遵循服务端更新策略。本地通用包不加载原生扩展，无法保证依赖原生扩展的整曲播放。播放页优先标明试听和实际音质。
  - Wear OS 随共享模块和版本更新构建，没有单独的界面改动。
- **Linux 桌面端**
  - 同步试听和实际音质显示。刷新 Bridge 或目录时，音乐平台页同步插件更新状态，失败后可手动重试。
- **Web / 小程序**
  - Web 正在播放页保留实际音质、试听和失败状态。Web、微信、支付宝、抖音、快应用和鸿蒙元服务均可查看插件更新提示并重试。其余功能随版本构建。
- **安装与升级**
  - Windows x64 请运行 `Coda-Omni-0.1.21-Windows-x64-Full-Setup.exe`。v0.1.19 及以上也可确认应用内更新提示后覆盖升级。
  - 手机和平板请用 `Coda-Omni-0.1.21-Android.apk`，手表请用 `Coda-Omni-0.1.21-WearOS.apk`。两者均沿用正式签名，可覆盖同签名旧版。
  - Linux 参考包为 `Coda-Omni-0.1.21-Linux-amd64.deb`。下载后可用 `SHA256SUMS.txt` 核对文件摘要。

### English

- **Plugin hosts and Bridge**
  - Only Rust Bridge runs native extensions. For a first install from a configured HTTPS catalog, it verifies the publisher, plugin ID, package and native library digests before granting approval. Reinstalls and upgrades retain only valid approvals from the same source. A changed or unknown source or revoked permission requires confirmation. Local ZIPs, direct URLs and development folders receive no automatic or inherited approval.
  - A catalog refresh checks installed plugins for new releases and minimum versions. Automatic installation requires a verified digest and a strictly higher version. Rust Bridge compares numeric segments, pads missing segments with zeros and ignores a leading v/V, prerelease suffixes and build metadata.
  - Rust Bridge records recovery information before updates and removal and waits for worker exit before switching directories. Node Bridge and the Android local host keep backups until registry writes and activation succeed. Recovery after restart requires an intact journal, a valid and readable registry, and working storage. Existing community mirror fallback excludes GitHub Releases.
  - Rust Bridge can prewarm and reuse approved native workers to reduce playback delays. It stops workers on cancellation or disablement and adds checks for library loading, IPC and audio probing. Refreshing a profile without an avatar no longer interrupts playback.
  - Windows, Android phones and tablets, Linux and Web show preview status first, then actual quality (`actualQuality`).
- **Windows Desktop**
  - The official and isolated test builds share NativeLab source code. The player shows a resolving label during track changes and uses consistent quality labels. The 65-second timeout gives Bridge time to return errors. Cache writes are atomic and files without valid metadata are discarded.
  - The platforms page explains blocked extensions. To grant approval again, choose **Enable native extension** under **More**. Reinstall the plugin first if integrity checks failed. The sidebar and platforms page show update progress and offer a retry on failure.
- **Android Mobile & Wear OS**
  - Phones and tablets check local plugins in the foreground, verify digests and limit ZIP extraction. Refresh to retry if recovery isolates local plugins. Remote Bridge connections follow server update policy. Generic local packages cannot load native extensions, so full playback that depends on them is not guaranteed. Playback shows preview status and actual quality.
  - Wear OS ships with the updated shared module and no separate UI changes.
- **Linux Desktop**
  - Updated preview and quality labels. Refreshing Bridge or the catalog updates the status on the platforms page. Failed updates can be retried.
- **Web / Miniapps**
  - Web playback retains actual quality, preview and error states. Web, WeChat, Alipay, Douyin, Quick App and HarmonyOS Atomic Service display update notices and offer retries. Other features are unchanged.
- **Install and upgrade**
  - Run `Coda-Omni-0.1.21-Windows-x64-Full-Setup.exe` on Windows x64. Version 0.1.19 and later also support confirmed in-app updates.
  - Use `Coda-Omni-0.1.21-Android.apk` for phones and tablets or `Coda-Omni-0.1.21-WearOS.apk` for watches. Both support in-place upgrades from builds signed with the same release key.
  - The Linux reference package is `Coda-Omni-0.1.21-Linux-amd64.deb`. Check downloaded files against `SHA256SUMS.txt`.

---

## v0.1.20 (2026-12-28)

### 简体中文

- **全端通用 / 核心与 Bridge（#68）** 完善通用无损原生契约与安全加固：音频 Blob 存储支持 512 MiB 单文件与 1 GiB 全局 `staging + ready` 配额及确定性孤儿回收，插件目录 `variants` 强制严格 64 位十六进制 SHA-256 匹配并在不匹配时安全回退纯 JS 包，两步 2FA 登录严格校验 `ok == true` 杜绝脏会话落库，`native-addon` 启用三元组磁盘包哈希实时核验与失配自动撤销，并放宽动态音质探测超时；同步增强插件更新与网络韧性，支持多源国内 CDN 加速镜像回退、禁止对含 query / userinfo / fragment 的 URL 派生镜像、`is_overseas_host` 补齐 `jsdelivr.net` 与尾点域名归一化、代际单飞自动刷新系统代理、代理前公网 DNS 预检与受控 loopback 直连。已约定安全边界：① 外部原生扩展模块须经用户显式授权且随插件包哈希变更自动失效重置；② 代理与插件更新请求坚持公网 DNS 预检与内网/回环地址 fail-closed 拦截，持续严守主仓库零商业平台硬编码红线。
- **Windows 桌面端（#68）** 升级左侧鱼眼透明桌面歌词：新增 3 套精调配色预设一键切换（暖金护眼 / 纯净月白 / 清透青金）、8 档迟滞自适应紧凑柔晕、切行阻尼弹性放大、外缘 `0.42×` 离线缓存失焦柔化、普通逐行 LRC `sung_cursor` 覆盖扫过兜底与 `D2DERR_RECREATE_TARGET` 渲染重建重试（保持静息零重绘与低 GPU 占用）；优化通用邮箱 / 密码 / 2FA 登录弹窗，按插件通用元数据按需收起 `+86` 区号框（保留国内手机号区号登录并在输入 `@` 时自动切换），新增 `native-addon` 未授权前置拦截提示；新增插件源本地地址拦截引导；优化歌手详情页头图 9 段 S-curve 缓动垂直渐变与浅色模式局部标题暗雾，消除底部过渡割裂感。
- **Android 移动端（含 Wear OS）（#68）** 补齐插件更新多源 CDN 镜像回退、拒绝 `file://` 与缺失或畸形 SHA-256、缓存读取统一校验、30x 逐跳重定向校验以及点分与十六进制 IPv4-mapped IPv6 地址拦截；界面 UI 本版无独立改动，留待下一版本统一调整。
- **Linux 桌面端（#68）** 暂未专项优化；本版仅同步 SSRF 异常脱敏引导文案。
- **Web / 小程序（#68）** 暂未专项优化；本版仅同步 Node Bridge 安全校验与 Web SSRF 异常脱敏引导文案。
- **安装与升级** Android 手机请下载 `Coda-Omni-0.1.20-Android.apk`（固定发布签名，支持原位覆盖升级），Wear OS 请下载 `Coda-Omni-0.1.20-WearOS.apk`；Windows 首次安装或手动升级请下载 `Coda-Omni-0.1.20-Windows-x64-Full-Setup.exe`（`v0.1.19` 已支持自动更新提示与原目录覆盖升级，也可直接运行完整安装包）；Linux 请下载 `Coda-Omni-0.1.20-Linux-amd64.deb`。

### English

- **Cross-platform / Core & Bridge (#68)** Hardened generic lossless native contracts and security: raised audio blob limits to 512 MiB single / 1 GiB total (`staging + ready`) with deterministic orphan reclamation, enforced strict 64-hex SHA-256 `variants` matching with safe pure-JS fallback, required explicit `ok == true` for two-step 2FA login, added live on-disk triple-hash verification and automatic revocation on mismatch for `native-addon`, and relaxed dynamic quality probing timeouts; strengthened plugin updates and networking with multi-mirror CDN fallback, blocking mirror derivation for URLs with query/userinfo/fragment, adding `jsdelivr.net` and trailing-dot normalization to `is_overseas_host`, generation-coalesced system proxy auto-refresh, pre-proxy DNS validation and controlled loopback direct routing. Security boundaries: (1) external native addons require explicit user approval and automatically reset when package hashes change; (2) proxy and plugin update requests enforce public DNS preflight with fail-closed loopback/private-address guards while keeping zero built-in commercial platform code.
- **Windows Desktop (#68)** Polished left-fisheye transparent desktop lyrics with 3 switchable color presets, 8-step hysteresis adaptive compact shadow halo, damped spring line-change scale pop, `0.42×` cached outer-row soft blur, plain-LRC `sung_cursor` sweep fallback and `D2DERR_RECREATE_TARGET` recovery (preserving zero-redraw idle); improved the generic password/2FA sign-in dialog to hide `+86` on demand for email/account plugins (while preserving phone+country-code login and auto-hiding when `@` is typed) and surface an upfront notice when `native-addon` approval is required; added local plugin-source guardrails; smoothed artist hero bottom transitions with a 9-stop S-curve gradient and localized light-mode header scrim.
- **Android Mobile & Wear OS (#68)** Added multi-mirror CDN plugin update fallback, rejected `file://` and missing/malformed SHA-256 digests, unified cached artifact verification, enforced per-hop 30x redirect checks and blocked dotted/hex IPv4-mapped IPv6 addresses; no standalone UI changes in this release (scheduled for the next release).
- **Linux Desktop (#68)** No dedicated feature work in this release; synced sanitized SSRF guidance messages.
- **Web / Miniapps (#68)** No dedicated feature work in this release; synced Node Bridge security checks and sanitized Web SSRF guidance messages.
- **Install and upgrade** For Android phones download `Coda-Omni-0.1.20-Android.apk` (persistent release signature for in-place upgrades) and for Wear OS download `Coda-Omni-0.1.20-WearOS.apk`; for Windows download `Coda-Omni-0.1.20-Windows-x64-Full-Setup.exe` (`v0.1.19` users receive in-app update prompts, or run the full installer directly); for Linux download `Coda-Omni-0.1.20-Linux-amd64.deb`.

---

## v0.1.19 (2026-12-28)

### 简体中文

- **Windows 全量自动更新与智能修复安装器（#60）** 取消 `.codadelta` 增量包，Windows 统一通过官方完整离线安装包（`Full-Setup.exe`）与清单 SHA-256 严格校验完成升级；正式通道在 Bridge 就绪后按周期异步限频自动检查新版本（独立于插件刷新、离线无打扰），发现精确匹配且摘要有效的官方完整包后主动弹出更新确认弹窗，并在侧栏顶部与设置入口展示「发现新版」提醒，经用户确认后方下载、校验并静默重启安装，点击「暂不更新」同版本不重复弹窗；离线安装器新增安装健康度检测，可自动识别残留注册表项、损坏清单或缺失卸载器并切换为修复/重装模式，严格守护第三方目录与符号链接边界并支持失败完整回滚。
- **跨端离线自建歌单 JSON v1 与 1:1 自定义封面（#61）** 全端（Windows、Android、Linux、Web 与共享核心）统一版本化离线自建歌单 JSON v1 导入导出协议，加固字段清洗、云端与大整数 ID 兼容、原子落盘及异常恢复；支持为离线自建歌单设置 1:1 自定义图片封面，导入导出时强制全像素解码校验、剥离 EXIF/ICC 元数据并随 JSON 完整迁移，失败时自动回滚保护既有数据。
- **Windows 左侧鱼眼透明桌面歌词与自动深浅色抗锯齿修复（#62）** 透明桌面歌词新增「左侧鱼眼弹性模式」，支持无底板全高贴左边缘停靠、按窗口高度动态调整可见行数、快捷键切换样式与字号调整，并补齐 CJK 扩展区（含 Extension I）字宽分段；统一经典与鱼眼双模式的背景亮度自适应深浅色选色逻辑，优化无描边平滑抗锯齿显示效果。
- **Android 抽屉导航与返回栈修复（#63）** 从侧边抽屉进入个人子页与设置页时保持来源底部标签页激活状态，返回时准确还原原标签页与返回栈，重构个人子页宿主并补齐导航回归测试。
- **全端歌词解析与对齐逻辑优化（#64）** 在 `@coda-omni/core`、Windows NativeLab 与 Android 三端统一校准歌词时间偏移、单调递增时序约束，以及 TTML / QRC / KRC 边界用例与双轨翻译/罗马音对齐表现。
- **零内置平台代码通用插件原生契约（#65）** 保持主仓库零内置商业平台代码与接口域名，新增通用宿主契约 `coda.native`（隔离动态库 Worker 与二进制交接）与 `coda.media`（音频 Blob 通道、回环流播放与通用不可用音质档位提示），并完成 Windows Rust Bridge 与 Android 端契约及加解密能力对齐。
- **Windows 实机新截图与全端对称 README 更新（#66、#67）** 刷新 Windows Rust 原生实机截图（含深浅主题主页、播放歌词舞台、鱼眼桌面歌词、自定义歌单封面与音乐平台页），按平台对称分区重构 README 展示结构并同步平台状态说明。
- **安装与升级** Android 手机请下载 `Coda-Omni-0.1.19-Android.apk`（固定发布签名，支持原位覆盖升级），Wear OS 请下载 `Coda-Omni-0.1.19-WearOS.apk`；Windows 首次安装或手动升级请下载 `Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe`（支持原目录覆盖升级与智能异常修复；`v0.1.18` 及更早版本首次升级需在「设置 → 关于与更新」手动点击一次「检查更新」或直接运行完整安装包，升级至 `v0.1.19` 后自动启用后续版本主动更新提示）；Linux 请下载 `Coda-Omni-0.1.19-Linux-amd64.deb`。

### English

- **Windows full-package auto-updates and smart repair installer (#60)** Retired `.codadelta` delta packages and standardized Windows upgrades on verified official `Full-Setup.exe` installers with strict manifest and SHA-256 matching; the release channel now performs rate-limited background update checks once Bridge is ready (independent of plugin refreshes and silent offline), displays an opt-in confirmation prompt plus sidebar/settings badges when a verified full build is available, downloads and installs only after explicit user confirmation, and avoids re-prompting for dismissed versions; the offline installer adds health checks to auto-detect stale registry entries, broken manifests or missing uninstallers and switch into repair/reinstall mode with third-party directory/symlink guards and full rollback.
- **Cross-platform offline playlist JSON v1 and 1:1 custom covers (#61)** Unified versioned offline playlist JSON v1 import/export across Windows, Android, Linux, Web and `@coda-omni/core` with hardened sanitization, cloud/BigInt ID handling, atomic writes and recovery; added 1:1 custom offline playlist covers with fail-closed full pixel decoding, EXIF/ICC metadata stripping, portable JSON migration and rollback protection.
- **Windows left fisheye transparent desktop lyrics and unified auto-contrast AA (#62)** Added a left-edge elastic fisheye mode for transparent desktop lyrics featuring frameless flush-left docking, dynamic height-based row scaling, style/size shortcuts and CJK Extension I width handling; unified background-luminance auto-contrast selection and outline-free smooth anti-aliasing across both classic and fisheye modes.
- **Android drawer navigation and back-stack fixes (#63)** Preserved the active source bottom tab when opening drawer pages and restored it cleanly on back navigation, refactoring the profile subpage host with dedicated navigation tests.
- **Cross-platform lyric parsing and alignment polish (#64)** Aligned lyric offset handling, monotonic timing enforcement and TTML/QRC/KRC edge cases across `@coda-omni/core`, Windows NativeLab and Android.
- **Zero-builtin generic plugin native contracts `coda.native` and `coda.media` (#65)** While preserving zero built-in commercial platform code, introduced generic host contracts `coda.native` (isolated native library worker and binary handoff) and `coda.media` (audio blob channel, loopback streaming and generic disabled-tier metadata) with contract and crypto parity across Windows Rust Bridge and Android.
- **Refreshed Windows screenshots and balanced cross-platform README (#66, #67)** Updated README with fresh native Rust Windows screenshots (light/dark home, lyrics stage, fisheye desktop lyrics, custom playlist covers and music platforms) and a balanced multi-platform showcase layout.
- **Install and upgrade** For Android phones download `Coda-Omni-0.1.19-Android.apk` (signed with the persistent release key for in-place upgrades) and for Wear OS download `Coda-Omni-0.1.19-WearOS.apk`; for Windows download `Coda-Omni-0.1.19-Windows-x64-Full-Setup.exe` (full offline installer with in-place upgrade and smart repair; upgrading from `v0.1.18` or earlier requires one manual check in Settings or running the full installer directly, after which automatic update prompts are enabled); for Linux download `Coda-Omni-0.1.19-Linux-amd64.deb`.

---

## v0.1.18 (2026-12-28)

### 简体中文

- **Android 端全面对齐 Windows 原生体验** 完成插件与账号管理、播放解析、资料库与歌单、搜索发现、歌词评论与液态玻璃导航六批次对齐：新增洛雪脚本导入管理、多源账号隔离与前台插件更新检查；对齐插件音频解析、严格单源、安全音质切换与连续播放；支持同源分页浏览歌手/专辑/歌单详情、统一喜欢排序、离线歌单导入导出，并按音源声明云端红心写入能力；逐源呈现首页推荐与聚合搜索结果，稳定搜索联想、无限唱片墙与横屏选曲，首页横滑货架延伸至安全区边缘；对齐逐字与离线歌词，精简播放大屏并支持按来源分页评论；升级液态玻璃悬浮播放胶囊、全宽贴底导航与左上紧凑操作菜单，统一深浅色面板与队列对比度，完善折叠屏折痕避让与自适应多窗口布局，并补齐媒体缓存、加载反馈、省电与离线诊断能力。
- **Windows 播放、音质与稳定性修复** 修复失焦帧等待误判窗口挂起问题，按托盘与系统模态循环的真实消息进度更新看门狗；手动切歌自动起播并保留过渡期及解码名额耗尽时的最后一次播放意图；随机播放「上一首」优先回溯实际播放历史并支持当前队列可逆回退；绑定播放实例的音质、试听状态与缓存恢复，修复暂停重选、缓存命中与迟到回执导致的音质或动态菜单异常，并在大屏与底栏清晰标注试听状态；统一托盘与播放页音质名称显示，不再暴露原始档位键。
- **Windows 洛雪脚本、歌词与托盘体验** 接入洛雪脚本导入管理、隔离沙盒注册与音质回退；舞台歌词对齐左缘并按真实时间独立渲染伴唱，合并逐字歌词片头与普通轨署名并保留首句同步；透明桌面歌词支持整句双语译文、按字后背景亮度自适应选色、扫光跟至末字并移除扩散黑影；托盘菜单复用液态玻璃面板突出播控并消除透字；统一歌单输入框样式并保留托盘主题切换动画与输入状态；红心收藏按云端写入结果反馈且避开舞台歌词区域。
- **Windows 独立授权窗口安全 UI 与离线安装器** 独立插件授权窗口补齐液态玻璃域名来源警示卡片、实时主题同步、DPI 缩放最小尺寸布局与 `Esc`/`Tab` 键盘导航，继续严格遵循零脚本注入、零网页 Cookie 读取的隔离边界；区分独立官网播放器入口与受控应用授权回调，校验并恢复插件会话，手动授权窗口独立保留密码安全提醒；离线安装器支持系统重定向快捷方式目录、兼容重复登记卸载器的旧清单，并在运行中重装时按文件变更协调播放器安全退出与原地重试。
- **已知兼容性说明** Apple Music 外部插件的整曲播放与音质兼容修复计划安排在 `v0.1.18` 之后的下个版本；本版本中相关曲目仍可能仅返回试听片段。
- **安装与升级** Android 手机请下载 `Coda-Omni-0.1.18-Android.apk`（固定发布签名，支持原位覆盖升级），Wear OS 请下载 `Coda-Omni-0.1.18-WearOS.apk`；Windows 首次安装或手动升级请下载 `Coda-Omni-0.1.18-Windows-x64-Full-Setup.exe`（支持原目录升级与差量热更新）；Linux 请下载 `Coda-Omni-0.1.18-Linux-amd64.deb`。

### English

- **Android parity with Windows native experience** Landed six alignment batches covering plugins/accounts, audio resolution, library/playlists, search/discovery, lyrics/comments and liquid glass navigation: added LX script management, multi-source account isolation and foreground plugin update checks; aligned plugin audio resolution, strict single-source playback, safe quality switching and continuous playback; added same-source paginated artist/album/playlist details, unified favorites sorting, offline playlist exchange and per-source cloud like capability flags; streamed per-source home recommendations and search results with stabilized suggestions, infinite album wall, landscape selection and safe-edge home shelves; aligned verbatim and offline lyrics, simplified Now Playing and added per-source paginated comments; refined the liquid glass floating mini-player capsule, full-width bottom navigation dock, compact top-left action menu, themed panel/queue contrast, foldable hinge-aware adaptive windows, media cache, power saving and diagnostics.
- **Windows playback, quality and stability fixes** Fixed false hung-window detection during unfocused frame waits and aligned watchdog tracking with real tray/modal message loops; manual track stepping now auto-plays and preserves the latest playback intent across transitions and decoder-slot exhaustion; shuffle Previous retraces actual playback history first with reversible queue fallback; bound playback instance quality, preview state and cache restoration to prevent quality/menu loss on paused reselect, cache hits or late receipts, with explicit preview indicators on the stage and mini bar; unified quality display names across the tray and playback stage.
- **Windows LX scripts, lyrics and tray polish** Added LX script import/management, sandbox registration and quality fallback; aligned stage lyrics to the left edge with independent real-time backing vocals and merged verbatim intro credits with plain-track credits; upgraded transparent desktop lyrics with full-line translations, per-glyph background-luminance contrast adaptation, full end-of-word sweep and cleaner outlines; rebuilt the tray menu on the liquid glass panel with prominent playback controls; unified playlist input styling while preserving tray theme animations and input state; aligned heart feedback with actual cloud-write results while keeping stage lyrics unobstructed.
- **Windows safe auth window UI and offline installer** Added a liquid glass origin-warning card, live theme sync, DPI-aware minimum sizing/layout and `Esc`/`Tab` keyboard navigation to the isolated plugin authorization window while preserving strict no-script-injection and no-cookie-capture boundaries; separated standalone official web-player links from controlled app authorization callbacks with session verification/restoration and password warnings on manual auth; updated the offline installer for redirected shortcut folders, legacy duplicate uninstaller manifests and file-diff-aware graceful exit/retry during in-use reinstalls.
- **Known compatibility note** Full-track playback and audio quality compatibility fixes for the Apple Music external plugin are planned for the next release after `v0.1.18`; playback in this release may still return preview clips only.
- **Install and upgrade** For Android phones download `Coda-Omni-0.1.18-Android.apk` (signed with the persistent release key for in-place upgrades) and for Wear OS download `Coda-Omni-0.1.18-WearOS.apk`; for Windows download `Coda-Omni-0.1.18-Windows-x64-Full-Setup.exe` (supports in-place upgrades and delta updates); for Linux download `Coda-Omni-0.1.18-Linux-amd64.deb`.

---

## v0.1.17 (2026-12-26)

### 简体中文

- **Windows 桌面端迁移至 Rust 原生架构（#51）** 正式 Windows x64 Full 构建切换至 Rust、Win32、Direct2D、DirectWrite、D3D11 与 DirectComposition；主程序静态链接 Rust 音频引擎（Symphonia 解码、WASAPI 输出）与 SQLite 曲库，独立进程运行 `bridge-rs` QuickJS 插件沙盒；保留 WPF 源码用于对照和独立 `CodaNativeLab.exe` 试用构建。
- **移除 Apple 客户端（#51）** 删除 iOS、iPadOS、macOS 与 watchOS 客户端源码、截图和构建工作流，支持平台调整为 Windows x64 与 Android（含 Wear OS），并同步更新 README、架构与构建文档、CI。
- **旧版资料迁移与本地曲库（#51）** 首次启动读取旧 WPF 设置、曲库、收藏、自建歌单与播放记录并保留旧文件；支持 BOM JSON、含未合并 WAL 的 SQLite 快照、同名歌单后缀、失败重试与迁移状态隔离；按来源恢复旧版收藏，阻止空会话覆盖已有资料；在线收藏和歌单只保存来源与元数据，播放时重新获取票据。
- **本地播放与音频引擎（#51）** 支持本地文件、拖放/目录导入及 Bridge 票据 Range 音频流；格式、设备或流不兼容时回退系统播放器；修复设备失效后的恢复并降低实时回调开销，通过预读与瞬时重试保持音频连续；已播非试听在线音轨支持磁盘 LRU 缓存（默认 512 MB，可选 256 MB/1 GB/2 GB，可关闭和清空，缓存损坏时回退在线流）。
- **歌词与桌面歌词（#51）** 本机解析逐字、翻译、罗马音与普通歌词；播放舞台支持逐字进度、长句折行、拖动偏移、聚焦景深与纯 LRC 空闲状态；迁移悬浮桌面歌词、锁定穿透、悬停解锁按钮、多屏 DPI 换算与锚点拖动。
- **播放控制与评论（#51）** 迁移播放舞台、封面流、队列、播放模式、音量、评论与搜索建议；在线曲目解析或输出失败后自动跳过下一首，手动上一首/下一首会取消倒计时立即起播；手动切换音质失败时保留原流与暂停状态，修复音频连续性与播放模式键合并。
- **托盘、登录与系统集成（#51）** 整合托盘菜单、单实例唤起与桌面歌词开关；修复插件登录窗圆角与置顶唤回、网页授权、QQ 本机快捷登录、登录首帧、浅色 Toast 透字以及歌名/歌手/专辑链接热点。
- **平台中心与插件管理（#51）** 音乐平台页重构为主音源、优先级排序和紧凑分组界面；按插件目录加载平台图标；支持扫码登录渠道切换、二维码刷新/复制与独立凭据输入；兼容 JPEG 微信二维码并修复登录提示；支持插件更新检查与手动更新反馈。
- **分平台音质与严格单源播放（#51）** 每个平台单独设置播放音质，默认按当前账号最高可用档位，按账号权限跳过不可用档位；默认严格按单源播放并透传不可播原因；补全同源专辑回退与统一音质触发区，移除不可播时的登录/授权催促提示。
- **在线资料库、搜索与收藏（#51）** 迁移在线资料库、搜索、专辑/歌手/歌单详情、推荐与云同步；聚合搜索支持单平台筛选、搜索排序/建议/热搜带与单曲矩阵；喜欢列表支持统一排序、`likedAt` 时间归一化、增量分页与分页模拟；补齐歌手/舞台链接、云喜欢、人气、HD 歌手 Hero、Apple Music 试听流 Range 与封面升级、音频类型归一化。
- **Rust Bridge 安全与接口契约（#51）** `bridge-rs` 增加桌面会话校验、短期音频票据、多声源/账号会话隔离、代理票据与目录锁、分页和播放票据校验；无令牌回环模式校验 Host 并拒绝非预期 Origin，补充 DNS 解析后 SSRF/DNS Rebinding 防护与 Cookie 罐隔离；修复 QuickJS 并发唤醒丢失，统一细粒度 API 与接口契约文档，对网关日志脱敏。
- **诊断与缓存（#51）** 设置页新增音频缓存管理与离线诊断导出，可生成脱敏的 `CodaOmni-Diagnostics-*.txt`（包含本地网关日志，不上传）；音频缓存、封面缓存与列表状态支持自愈，修复封面持久化、侧栏封面保留与冷启动喜欢数量。
- **原生视觉与动效（#51）** 复用正式版品牌图标、矢量路径、材质与光学着色器；补齐连续曲率圆角、明暗液态玻璃、边缘柔焦、银盐颗粒、封面流倒影翻转与 120/60 Hz 分档动画；播放舞台进度条改为自适应实心圆点与轻阴影，修复封面流对称、最大化工区、右缘模糊条带、头像、跑马灯与右键菜单光标锚定等问题。
- **性能与稳定性（#51）** 落地单遍 chrome、静态图层/模糊复用、低功耗离屏缓存、节能玻璃、无闪烁原地缩放、冷启动分片懒加载、封面加载提速与缓存自愈、滚动 GPU A+B+C 优化、缓存景深歌词、快速封面流淡入与 D3D11 硬件剖析；消除滚动文本裁剪、PushLayer 瓶颈、鼠标帧尖峰、UI 线程 WinHTTP 取消卡死与 QuickJS 唤醒丢失等挂起问题。
- **Rust 离线安装器（#51）** 使用紧凑原生向导统一安装、更新和卸载；安装前校验载荷与文件摘要，升级/卸载前检测文件占用（共用 12 秒等待预算）并在可捕获错误时回滚；保留用户资料、已修改文件与无关文件，回收匹配官方摘要的旧卸载器；支持静默参数 `/SILENT /RESTART /DIR`、`/UNINSTALL /SILENT`、`/VERIFY`、`/BASE` 及基于上版清单的差量升级。
- **Windows 构建与验证（#51）** 正式构建切换到 Rust 离线 Full 入口并保留 NativeLab 独立 Full 包，构建阶段逐档核验品牌图标与解包/增量重建；CI 覆盖旧版 WPF 升级、重复安装、新装、卸载和资料保留；修复 Windows 构建脚本在 cp1252 环境下的 `UnicodeEncodeError`；验证包含 Windows 正式/NativeLab 各 284 项测试、WARP 32 项、安装器 17 项、Rust Bridge 47 项与共享音频引擎 18 项。
- **其他修复（#51）** 修复封面加载管线卡顿、封面流缺图、专辑墙重复、同源专辑回退、搜索加载条、右键菜单锁屏、侧栏封面丢失、日志脱敏、纯 LRC 舞台空闲、回环 Host 403 与 API 文档同步等问题；同步对齐模拟喜欢分页测试。

### English

- **Windows desktop migration to native Rust (#51)** The official Windows x64 Full build now uses Rust, Win32, Direct2D, DirectWrite, D3D11 and DirectComposition; the app statically links the Rust audio engine (Symphonia decoding, WASAPI output) and SQLite library, runs the `bridge-rs` QuickJS plugin sandbox in a separate process, and retains the WPF source for reference plus the isolated `CodaNativeLab.exe` trial build.
- **Apple clients removed (#51)** Removed the iOS, iPadOS, macOS and watchOS client source, screenshots and build workflows, narrowed supported platforms to Windows x64 and Android (including Wear OS), and updated the README, architecture/build docs and CI.
- **Legacy data migration and local library (#51)** On first launch the app reads legacy WPF settings, library, favorites, user playlists and play history while keeping old files; it supports BOM JSON, SQLite snapshots containing unmerged WAL records, duplicate playlist suffixes, retry after interruption and isolated migration state; favorites are restored by source and an empty session cannot overwrite existing data; online favorites and playlists store source and metadata while playback retrieves fresh tickets.
- **Local playback and audio engine (#51)** Supports local files, drag-and-drop/folder import and Bridge-ticketed Range audio streams; falls back to the system player for incompatible formats, devices or streams; fixes recovery after device failure and lowers realtime callback overhead, with read-ahead and short retries for audio continuity; non-preview online tracks played once are cached on disk with LRU eviction (512 MB default, 256 MB/1 GB/2 GB, can be disabled or cleared, falls back to streaming if corrupt).
- **Lyrics and desktop lyrics (#51)** Parses word-by-word, translation, romanization and plain lyrics locally; the playback stage supports word progress, long-line wrapping, drag offset, focused depth of field and idle behavior for plain LRC; migrated floating desktop lyrics, click-through lock mode, hover unlock button, multi-monitor DPI conversion and anchor dragging.
- **Playback controls and comments (#51)** Migrated the playback stage, cover flow, queue, play modes, volume, comments and search suggestions; failed online resolution or output automatically skips to the next track, while manual previous/next cancels the countdown and starts immediately; a failed manual quality switch keeps the current stream and pause state; fixed audio continuity and merged stage play-mode keys.
- **Tray, sign-in and system integration (#51)** Integrated the tray menu, single-instance restore and desktop lyric toggle; fixed plugin sign-in window rounded corners and restore-to-front, web authorization, QQ local quick sign-in, sign-in first paint, light-theme toast transparency and song/artist/album link hotspots.
- **Platform center and plugin management (#51)** Redesigned the Music Platforms page around main sources, priority sorting and compact grouped UI; platform icons load from the plugin catalog; supports QR sign-in channel switching, QR refresh/copy and separate credentials input; supports JPEG WeChat QR codes, fixes sign-in prompts, and adds plugin update checks with manual update feedback.
- **Per-platform audio quality and strict single-source playback (#51)** Each platform has its own playback quality setting, defaulting to the highest tier available to the current account and skipping unavailable tiers by permission; strict single-source playback exposes structured unplayable reasons; added same-source album fallback, unified quality trigger and removed login/authorization nag prompts for unplayable tracks.
- **Online library, search and favorites (#51)** Migrated the online library, search, album/artist/playlist details, recommendations and cloud sync; aggregated search supports single-platform filtering, search sorting/suggestions/hot-search strip and track matrix; favorites support unified sorting, `likedAt` timestamp normalization, incremental paging and pagination simulation; added artist/stage links, cloud likes, popularity, HD artist hero, Apple Music preview Range and cover upgrades, and audio content-type normalization.
- **Rust Bridge security and contracts (#51)** `bridge-rs` adds desktop session validation, short-lived audio tickets, multi-source/account session isolation, proxy tickets and catalog locks, and pagination/playback-ticket validation; tokenless loopback mode validates Host and rejects unexpected Origin, adds post-DNS SSRF/DNS-rebinding protection and cookie-jar isolation; fixed QuickJS concurrent wakeup loss, standardized fine-grained APIs and the API contract docs, and sanitizes gateway logs.
- **Diagnostics and caching (#51)** Settings now include audio cache management and offline diagnostics export producing a redacted `CodaOmni-Diagnostics-*.txt` report (including local gateway logs, never uploaded); audio cache, cover cache and list state self-heal, and cover persistence, sidebar cover retention and cold-start favorite count are fixed.
- **Native visuals and motion (#51)** Reused the official brand icons, vector paths, materials and optical shaders; added continuous-curvature corners, light/dark liquid glass, edge bokeh, silver-halide grain, cover-flow reflection/flip and 120/60 Hz tiered animation; the playback stage progress bar is now an adaptive solid dot with a light shadow, with fixes for cover-flow symmetry, maximized work area, right-edge blur strips, avatars, marquee alignment and cursor-anchored context menus.
- **Performance and stability (#51)** Landed single-pass chrome, static-layer/blur reuse, low-power offscreen caching, eco glass, flicker-free in-place scaling, sliced/lazy cold startup, faster cover loading and cache self-heal, scroll GPU A+B+C optimization, cached depth-of-field lyrics, fast cover-flow fade and D3D11 hardware profiling; eliminated scroll text clipping, PushLayer bottlenecks, mouse frametime spikes, UI-thread WinHTTP cancel hangs and QuickJS wakeup loss.
- **Rust offline installer (#51)** Uses a compact native wizard for install, update and uninstall; verifies payload and file hashes before install, checks file-in-use before upgrade/uninstall (shared 12-second wait budget) and rolls back on catchable errors; preserves user data, modified files and unrelated files, and removes matching legacy uninstallers; supports silent `/SILENT /RESTART /DIR`, `/UNINSTALL /SILENT`, `/VERIFY`, `/BASE` and manifest-based delta upgrades.
- **Windows build and verification (#51)** Switched the official build entry to Rust offline Full while keeping the separate NativeLab Full package; build-time checks cover brand icons, full extraction and delta rebuild; CI covers upgrading from legacy WPF, repeat install, fresh install, uninstall and data retention; fixed `UnicodeEncodeError` in Windows build scripts under cp1252; verification passed 284 Windows official and NativeLab tests each, 32 WARP tests, 17 installer tests, 47 Rust Bridge tests and 18 shared audio engine tests.
- **Other fixes (#51)** Fixed cover loading pipeline stalls, missing cover-flow images, repeated album-wall entries, same-source album fallback, search loading bar, context-menu lock-screen issue, lost sidebar covers, log sanitization, plain-LRC stage idle, loopback Host 403 and API doc sync; aligned simulated favorites pagination tests.

---

## v0.1.16 (2026-12-25)

### 简体中文

- **账号资料库隔离（#49）** 切换音源账号或退出登录后会清空对应平台的资料库缓存，不同账号的「我喜欢」、歌单与歌手收藏不再串号。
- **喜欢、歌单与歌手增量分页（#49）** 网易云、QQ 音乐与酷狗的喜欢歌曲、歌单详情和歌手作品改为按页增量加载，支持千首级歌单与喜欢列表，并修复非整页对齐时的漏项与提前结束问题。
- **严格歌手路由（#49）** 歌曲、专辑与歌手页统一使用精确歌手 ID 跳转，避免同名歌手或缺少数字 ID 时进入错误页面。
- **加载动画与视觉体验（#49）** 统一各端加载动画；Windows 封面流与专辑墙跟随浅色/深色主题切换配色；搜索流式结果稳定追加且不再跳动。
- **封面兼容与占位修复（#49）** 支持源文件包含空 APP1 Exif 段的 JPEG 封面，并修复歌手头像缺失时的占位显示。

### English

- **Account library isolation (#49)** Switching platform accounts or signing out clears that platform's library cache, so likes, playlists and followed artists no longer mix across accounts.
- **Incremental paging for likes, playlists and artists (#49)** NetEase Cloud Music, QQ Music and Kugou now load liked songs, playlist tracks and artist works page by page, supporting thousand-track collections and fixing missed items or early stops when pagination is not page-aligned.
- **Strict artist routing (#49)** Songs, albums and artist pages route with exact artist IDs, avoiding wrong pages for duplicate names or missing numeric IDs.
- **Loading animation and visual polish (#49)** Unified loading animation across clients; Windows cover flow and album wall now follow light/dark themes; streaming search results append steadily without jumping.
- **Cover compatibility and placeholder fixes (#49)** JPEG covers containing an empty APP1 Exif segment are now supported, and missing artist avatars show a proper placeholder.

---

## v0.1.15 (2026-12-24)

### 简体中文

- **Windows 和 Android 切歌（#47）** 点歌后优先请求播放地址。如果上一首还在加载，连续点按会合并为最后一次选择，播放器会取消旧歌的请求，减少等待。
- **Windows 播放队列** 在长歌单里切歌时复用队列。打开播放页时按需查询音质，短时间内重复打开可复用当前歌曲的音质列表。
- **Android 播放页** 封面压缩和歌词解析改在后台进行。打开评论面板后才加载评论和总数，减少切歌时同时发起的请求。
- 本次优化随客户端更新提供。Android 手机请下载 `Coda-Omni-0.1.15-Android.apk`。Windows 首次安装请下载 `Coda-Omni-0.1.15-Windows-x64-Full-Setup.exe`，手动升级前请先从托盘退出播放器。

### English

- **Track switching on Windows and Android (#47)** The player requests the playback URL first. If the previous track is still loading, rapid taps are combined into one selection and the player cancels requests for skipped tracks.
- **Windows queue** The player reuses the queue when you move through a long playlist. Opening Now Playing requests quality options on demand and can reuse the current track’s recent results.
- **Android Now Playing** Cover compression and lyric parsing run in the background. Comments and their count load when you open the comments panel, reducing network requests during playback changes.
- Update the app to get these changes. For Android phones, download `Coda-Omni-0.1.15-Android.apk`. For a first Windows installation, download `Coda-Omni-0.1.15-Windows-x64-Full-Setup.exe`. Quit the player from the tray before a manual upgrade.

---

## v0.1.14 (2026-12-24)

### 简体中文

- **Windows 插件更新（#43、#45）** 启动时检查已安装的插件，窗口可见时约每 30 分钟检查一次。侧栏显示可更新数量，悬停可查看版本差异，点击进入「音乐平台」选择更新。最小化或收入托盘后暂停定时检查，恢复窗口后按需补查。插件只在你确认后安装。
- **Windows 静默托盘（#44）** 选择关闭到托盘后，播放器会静默隐藏，不再弹出 Windows 通知。仍可通过托盘图标恢复窗口。
- **音质选择（#41）** Windows、Linux、Web 和 Android 客户端优先展示插件为当前歌曲提供的音质档位。没有单曲数据时，使用同一音源声明的档位。两者都没有时隐藏切换菜单。
- **Windows 收藏与歌单（#42）** 「我喜欢」可从已登录且支持资料库的平台补充收藏，保留已有收藏并按来源和曲目去重。云歌单加载不完整时显示进度，重新打开或播放时可重试。
- **搜索体验（#40）** Windows 搜索页跟随主题切换，空搜索框获得焦点时才显示热搜。Android 提高了搜索栏的文字对比度。
- Windows 首次安装请下载 `Coda-Omni-0.1.14-Windows-x64-Full-Setup.exe`。手动升级前请先从托盘退出播放器。

### English

- **Plugin updates on Windows (#43, #45)** The app checks installed plugins at startup and about every 30 minutes while the window is visible. Hover over the sidebar count to compare versions, or click it to review and install updates in Music Platforms. Checks pause while minimized or in the tray and resume when due. Installation requires your confirmation.
- **Quiet tray on Windows (#44)** Closing to the tray hides the player without a Windows notification. Click the tray icon to restore the window.
- **Audio quality (#41)** Windows, Linux, Web and Android clients use the quality options the plugin reports for the current track. If unavailable, the menu uses options declared by the same source. The menu stays hidden when neither provides options.
- **Favorites and playlists on Windows (#42)** Import favorites from signed-in platforms that support libraries. Existing favorites are preserved and duplicates are matched by source and track ID. Incomplete cloud playlists show progress and can retry when reopened or played.
- **Search (#40)** Windows search follows the current theme and shows trending queries only when the empty search field has focus. Android search text is easier to read over album art.
- For a first Windows installation, download `Coda-Omni-0.1.14-Windows-x64-Full-Setup.exe`. Quit the player from the tray before a manual upgrade.

---

## v0.1.13 (2026-12-24)

### 简体中文

- **平台能力档案驱动动态音质与严格单源播放（#37）**：在 `@coda-omni/core`、Node / Rust Bridge、Android 本地插件引擎全面引入 `SourceProfile` 与 `/api/playback/qualities` 协议；默认严格按原平台播放，禁用静默跨源替换为翻唱或 UGC 音频并透传结构化不可播原因；Windows / Web / Android 全端接入平台动态音质选择器与防抖单飞切音质（同 URL 自动短路无缝续播），并加固 `core/native` 音频解码线程释放与并发安全。
- **全端原生 QRC 逐字歌词解析与邻域双轨对齐（#37）**：`core`、Android、Windows、Linux 及五大原生小程序/快应用/元服务同步支持 QRC 逐字歌词解析；修复 YRC 括号保留、LRC 空时间戳截断、KRC 前导文本与纯音乐识别，并升级两阶段邻域约束双轨翻译/罗马音对齐算法。
- **Windows 端零画质损失内存与显存专项优化（#37）**：治理封面缓存分层与按需解码尺寸、完善音频流与页面控件生命周期回收、重构共享右键菜单与专辑墙离屏卡片回收池，大幅降低运行时 Private Commit、Working Set 与 GPU VRAM 占用。
- **Android 图标视觉居中与 Windows / Android 无限唱片墙（#37）**：修正 Android 全端播放三角形图标视觉重心；Windows 与 Android 搜索浏览态统一升级为 1:1 纯直角零缝隙黄金比例错行无限唱片墙（静止纯封面、桌面端悬停浮现信息胶囊），新增严格真实专辑过滤与封面去重（`AlbumWallFilter`），并为 Windows 搜索热词带新增边缘羽化渐隐与滚轮/拖拽横向滑动。
- **Windows 离线安装**：首次安装请下载 `Coda-Omni-0.1.13-Windows-x64-Full-Setup.exe`，本地无损播放可离线使用。

### English

- **Platform Capability Profiles, Dynamic Quality Picker & Strict Single-Source Playback (#37)**: Introduced `SourceProfile` and `/api/playback/qualities` across `@coda-omni/core`, Node/Rust Bridges, and the Android local plugin engine. Enforced strict single-source playback by default to prevent silent cross-source fallback to covers or UGC audio while surfacing structured unavailable reasons; added platform-driven dynamic quality pickers and debounced single-flight quality switching (with same-URL short-circuit resume) across Windows, Web, and Android, and hardened `core/native` audio decoder cleanup and concurrency safety.
- **Cross-Platform Native QRC Word-by-Word Lyrics & Neighborhood Dual-Track Alignment (#37)**: Added native QRC karaoke lyric parsing across `core`, Android, Windows, Linux, and all five native miniapp/quickapp/atomic targets; fixed YRC bracket preservation, empty-timestamp LRC truncation, KRC leading text, and instrumental detection, and upgraded dual-track translation/romanization alignment to a two-stage neighborhood-constrained algorithm.
- **Windows Zero-Visual-Loss Memory & VRAM Optimization (#37)**: Added tiered artwork caching and decode-size caps, tightened audio stream and page lifecycle cleanup, shared context menus, and introduced an offscreen album-wall tile recycling pool to dramatically reduce Private Commit, Working Set, and GPU VRAM usage.
- **Android Optical Play Icon Centering & Infinite Album Wall (#37)**: Optically centered Android play triangle icons across all playback controls; upgraded Windows and Android search browsing to a 1:1 sharp-corner zero-gap golden-ratio staggered pure-cover infinite album wall (pure artwork at rest with desktop hover caption pills), added strict real-album filtering and cover deduplication (`AlbumWallFilter`), and added edge fade plus wheel/drag horizontal scrolling to the Windows hot-keywords strip.
- **Windows Offline Installation**: For a new installation, download `Coda-Omni-0.1.13-Windows-x64-Full-Setup.exe`. Local lossless playback works offline.

---

## v0.1.12 (2026-12-23)

### 简体中文

- **Windows Apple Music 风格独立搜索中心与 120fps 无限二维专辑墙（#35）**：侧栏顶部新增独立「搜索」导航（支持 `Ctrl+K` 快速聚焦），右侧工作区通顶通边呈现纯直角不规则矩形拼接无限专辑墙；支持上下左右与斜向自由拖拽、惯性滑行及顺应手势方向的自动缓慢漂移巡航（悬停挑专辑时平滑缓停，移出或静置自动恢复，最小化/切页零后台耗电），配合顶部悬浮居中胶囊搜索栏、「全部声源 / 你的资料库」分段切换与零延迟本地检索。
- **Windows 视觉纯净度与大屏切歌稳定化（#35）**：全端移除微光圆斑背景并保留克制纯银盐胶片微颗粒底纹；重构播放大屏散景为离线预烘焙双图交叉淡入并在切歌时保留上一张主封面，彻底消除透明窗口切歌脏区灰块闪现。
- **Windows 播放列表抽屉真磨砂与虚拟化重构（#35）**：改用回收虚拟化列表大幅降低展开延迟，保持外层实时高斯磨砂容器世界坐标静止不拖影，仅平滑滑入内层内容。
- **Windows 离线安装**：首次安装请下载 `Coda-Omni-0.1.12-Windows-x64-Full-Setup.exe`，本地无损播放可离线使用。

### English

- **Windows Apple Music-Style Search Hub & 120fps Infinite 2D Album Wall (#35)**: Added a dedicated "Search" navigation item at the top of the sidebar (`Ctrl+K` quick focus) paired with a full-bleed infinite sharp-edged irregular-tile album wall. Supports free 2D dragging (panning in any direction including diagonals), inertial glide, and gesture-aligned slow auto-drift cruising (smoothly decelerates on hover to inspect an album, resumes on exit or idle, and uses zero background power when minimized or on other pages), along with a floating centered capsule search bar, "All Sources / Your Library" segmented toggle, and zero-latency local search.
- **Windows Visual Purity & Now Playing Track-Switch Stability (#35)**: Removed glowing background bokeh blobs across all platforms while retaining subtle pure silver-halide film grain texture; rebuilt the Now Playing backdrop bokeh as offline pre-baked dual-image crossfade and retained the previous main artwork during track changes, completely eliminating dirty-region gray block flashes on transparent windows.
- **Windows Playlist Drawer True Frost & Virtualization Refactor (#35)**: Switched to a recycled virtualized list to sharply reduce open latency, keeping the outer live Gaussian-frosted container stationary in world coordinates without smearing while smoothly sliding in the inner content.
- **Windows Offline Installation**: For a new installation, download `Coda-Omni-0.1.12-Windows-x64-Full-Setup.exe`. Local lossless playback works offline.

---

## v0.1.11 (2026-12-23)

### 简体中文

- **Windows 歌词与浮层渲染（#33）**：重构逐字软边亮度与聚焦行景深渲染，消除切字与切行闪烁，修复高频渲染下的滚动饥饿与偶发卡死；冻结侧栏声源与音质浮层弹性展开期间的背景重算，消除闪屏。
- **跨源播放提速与音源校验（#33）**：Rust 桥接与 Android 直连引擎并发化跨源检索、精简音质降级并增加解析缓存，大幅缩短切歌等待；加强原唱匹配并新增音频流物理体积校验，自动拦截仅含短语音提示或未申报试听的音频流。
- **Android 播放大屏体验升级（#33）**：升级视口比例黄金焦带、等字号 GPU 缩放、水波级联弹簧与触控即清光学景深歌词动效；同步纯银盐胶片微颗粒背景；播放大屏默认保持常亮；竖屏歌词模式底部播控区改为手动「收起播控」按钮；音频输出浮层收窄为紧凑悬浮卡片。
- **Windows 离线安装**：首次安装请下载 `Coda-Omni-0.1.11-Windows-x64-Full-Setup.exe`，本地无损播放可离线使用。

### English

- **Windows Lyrics & Overlay Rendering (#33)**: Rebuilt per-character soft-edge luminance and focused-line depth-of-field rendering to eliminate word and line flicker, and fixed scroll starvation and occasional stalls under high-frequency rendering. Frozen background recomputation while the sidebar source and quality popovers spring open to prevent screen flashing.
- **Cross-Source Playback Speed & Stream Validation (#33)**: Parallelized cross-source lookups, streamlined quality fallback, and added resolution caching in the Rust bridge and Android direct engine to cut track-switching wait times. Strengthened original-vocal matching and added physical stream-size validation to filter out short voice prompts or undeclared preview clips.
- **Android Now Playing Upgrade (#33)**: Upgraded lyrics motion with a viewport-proportional golden focus band, constant-size GPU scaling, ripple cascade springs, and touch-to-clear optical depth of field. Added the pure silver-halide film grain canvas, enabled keep-screen-on by default, replaced auto-collapse with a manual hide-controls button in portrait lyrics mode, and narrowed the audio output sheet into a compact floating card.
- **Windows Offline Installation**: For a new installation, download `Coda-Omni-0.1.11-Windows-x64-Full-Setup.exe`. Local lossless playback works offline.

---

## v0.1.10 (2026-12-23)

### 简体中文

- **Android 首页**　切换音乐平台时，按钮展开和滚动对齐同步完成。连续点按其他平台时，动画从当前位置继续，减少切换结束时的跳动。
- **插件授权**　Windows、Android 手机与平板 和 Web 可以打开外部插件提供的授权页。插件运营方需先配置服务并发布兼容版本。授权范围由服务提供方决定。
- **登录验证**　每次授权请求仅在五分钟内有效，回调只能使用一次。取消、超时或验证失败时，应用不会保存本次登录结果。
- **Windows 离线安装**　首次安装请下载 `Coda-Omni-0.1.10-Windows-x64-Full-Setup.exe`。本地播放可离线使用。可选的网页授权需要联网和系统中的 Microsoft Edge WebView2 Runtime。

### English

- **Android Home**　Source buttons expand and scroll into position together. Tapping another source mid-animation resumes from the current position to avoid a final jump.
- **Plugin authorization**　Windows, Android phones and tablets and the web app can open an authorization page provided by an external plugin. The operator must configure the service and publish a compatible plugin. The provider determines the permissions available.
- **Sign-in checks**　Each request expires after five minutes and accepts one callback. The app discards the new sign-in result on cancellation, timeout or failed validation.
- **Windows offline installation**　For a new installation, download `Coda-Omni-0.1.10-Windows-x64-Full-Setup.exe`. Local playback works offline. Optional web authorization requires internet access and the Microsoft Edge WebView2 Runtime on your system.

---

## v0.1.9 (2026-12-23)

### 简体中文

- **Windows 离线完整版**　下载 `Coda-Omni-0.1.9-Windows-x64-Full-Setup.exe` 即可安装，已包含桌面运行时。Rust 安装向导支持原目录升级，卸载器不再保留完整安装包。手动升级前请退出托盘中的播放器。文件清单供后续增量更新使用。
- **首页和搜索**　本地曲库先显示，推荐和搜索按平台逐批补齐。切换平台会取消旧请求，刷新失败时保留同平台的旧推荐。歌单侧栏优先请求摘要，减少对收藏曲目的预读。
- **播放和曲库**　Windows 增加 Rust 解码、WASAPI 输出、标准 LRC 解析和 SQLite 本地索引。格式或设备不兼容时可回退到系统播放器。重新导入文件夹可发现新文件。
- **资源占用**　桥接服务启动后主动通知客户端。封面合并重复下载，插件按需启用并限制响应缓存。切歌时取消旧请求，展开评论时再加载内容。
- **播放界面**　减少 Windows 播放进度引发的布局更新，改善 Android 迷你播放器展开与收起时的流畅度。

### English

- **Windows offline installer**　Download `Coda-Omni-0.1.9-Windows-x64-Full-Setup.exe`. The package includes the desktop runtime, a Rust installation wizard and a small standalone uninstaller. Quit the tray app before upgrading manually. The file manifest enables future incremental updates.
- **Home and search**　Local music appears first. Recommendations and search results arrive one source at a time. Switching sources cancels outdated requests. A failed refresh preserves the previous recommendations for that source. Playlist summaries reduce the need to preload favorite tracks.
- **Playback and library**　Windows gains Rust audio decoding, WASAPI output, standard LRC parsing and a SQLite library index. The system player remains available for incompatible formats or devices. Reimport a folder to discover new files.
- **Resource usage**　The bridge signals when it is ready, shares cover downloads, starts plugins on demand and limits cached responses. Track changes cancel stale requests. Comments load when opened.
- **Player UI**　Fewer progress updates trigger Windows layout work. The Android mini player expands and collapses more smoothly.

---

## v0.1.8 (2026-12-23)

### 简体中文
- **Apple Music 音源全局置顶（#23）**：全局提升 Apple Music 音源优先级至首位，全端跨源搜索与推荐排序自动同步。
- **Rust Bridge 沙盒 OOM 崩溃修复（#23）**：修复响应体同步解码导致的 OOM 崩溃，彻底解决 Apple Music 与汽水音乐偶发离线/空推荐问题；同步提升全端推荐超时与 Windows 单声源空态提示。
- **聚合搜索「方案 A」平台识别微角标（#23）**：全端聚合搜索上线平台识别微角标（歌手肖像右下角 图标角标 + 轻副标，单曲与专辑同步微角标，单平台筛选时自动隐藏）。
- **Windows 侧栏液态玻璃选择器与胶片颗粒画布（#23）**：重构侧栏「音乐声源」为 Apple 极简液态玻璃下拉选择器，修复实时 GPU 折射首帧问题并升级纯银盐胶片颗粒画布。
- **Android 胶囊弹性动效与全端锁屏切歌稳定性（#23）**：回归 Android 悬浮播放胶囊水珠弹性展开/收起物理动效，并修复 Android（含 vivo OriginOS 5–7 / HyperOS / ColorOS）锁屏媒体会话注册及后台切歌稳定性。

### English
- **Apple Music Priority Boost (#23)**: Globally elevated Apple Music to top source priority across cross-source search and recommendation ranking on all platforms.
- **Rust Bridge Sandbox OOM Fix (#23)**: Fixed synchronous response-body decoding OOM crashes that caused intermittent offline/empty recommendations for Apple Music and Soda Music; raised recommendation timeouts across clients and added Windows single-source empty-state hints.
- **Unified Search "Plan A" Platform Micro-Badges (#23)**: Rolled out platform micro-badges in aggregated search across all clients (corner badge + subtle subtitle on artist portraits, matching micro-badges on tracks and albums, auto-hidden when filtered to a single platform).
- **Windows Sidebar Liquid-Glass Picker & Film Grain Canvas (#23)**: Rebuilt the sidebar "Music Source" selector as a minimalist Apple liquid-glass dropdown, fixed first-frame live GPU refraction, and introduced a pure silver-halide film grain canvas.
- **Android Droplet Pill Spring Physics & Lock-Screen Stability (#23)**: Restored Android floating mini-player droplet spring expand/collapse physics and fixed lock-screen media session registration and background track-switching stability on Android (including vivo OriginOS 5–7 / HyperOS / ColorOS).

---

## v0.1.7 (2026-12-23)

### 简体中文
- **「我的」个人主页极简重构（#21）**：Android 移动端移除臃肿技术信息卡片，将平台与设置收敛至右上角液态玻璃图标球，主屏清爽聚焦账号身份条、`我喜欢的 / 最近播放 / 本地音乐` 三宫格与「我的歌单」。
- **设置与平台二级页重绘（#21）**：重绘「设置与关于」及「音乐平台与账号」二级跳转页，消除双顶栏叠层，升级为清爽的 OriginOS 7 分组列表布局；更新操作改为全宽主按钮 + 居中次级浏览器链接，彻底杜绝窄屏竖排挤压。
- **纯净专注歌词模式（#21）**：切入歌词自动收起底部大块播控台与悬浮角标为 44dp 微光细丝底条（80%+ 屏幕专注歌词），轻点右下角 `^` 或上滑可随时唤醒完整播控并在 4.2 秒无操作后自动隐退。
- **恒定高度 SDF 胶囊与收起闪烁修复（#21）**：重写悬浮播放胶囊为恒定 58dp 高度单 SDF 实景折射形变（彻底消除展开高度跳变），并修复正在播放页与全屏评论页下滑收起时闪回顶部重播收起动画的闪烁 Bug。

### English
- **Minimalist Profile Hub Redesign (#21)**: Streamlined the Android mobile "Me" hub by removing bulky technical info cards, consolidating platforms and settings into top-right liquid-glass icon buttons, and focusing the main screen on the account bar, the `Favorites / Recent / Local` 3-tile grid, and "My Playlists".
- **Settings & Platforms Subpage Refresh (#21)**: Redesigned the Settings & About and Music Platforms & Accounts subpages, removing stacked double headers in favor of clean OriginOS 7 grouped lists, and updating actions to a full-width primary button plus centered secondary browser link to prevent narrow-screen wrapping.
- **Focused Pure Lyrics Mode (#21)**: Switching to lyrics automatically collapses the bottom deck and floating badges into a 44dp glowing hairline bar (80%+ screen space for lyrics); tap the bottom-right `^` or swipe up to restore full controls, which auto-hide after 4.2s of idle time.
- **Fixed-Height SDF Mini Player & Dismiss Flicker Fix (#21)**: Rewrote the floating mini player with a constant 58dp height single-SDF live refraction morph (eliminating expand height jumps) and fixed the flicker bug where dismissing Now Playing or full-screen comments snapped back to the top before replaying the collapse animation.

---

## v0.1.6 (2026-12-23)

### 简体中文
- **黏性水珠可折叠悬浮播放胶囊（#19）**：Android 悬浮播放胶囊升级为 OriginOS 7 AGSL Metaball 黏性水珠展开/收起形态（收起态 58dp 旋转黑胶液滴球，左侧点击透传，支持轻点与左右滑展开/收起）。
- **交互式音频输出浮层（#19）**：Android 正在播放页音频输出胶囊升级为可交互液态玻璃浮层，实时监听 `AudioDeviceCallback` 设备拔插，支持应用内媒体音量滑块、系统原生输出切换器与蓝牙快捷跳转。
- **横屏 3D 播放列表封面流（#19）**：新增 Android 横屏正在播放 3D 播放列表封面流（Cover Flow）舞台：通宽从屏幕最左右边缘出发无缝环绕铺满、90° 垂直玻璃镜面反射底板、默认收起进度条与播控栏（轻点自底部浮现、闲置 4.2 秒自动收起），同步支持横屏左右分栏歌词。
- **评论头部重构与全移动端多尺寸适配（#19）**：重构歌曲评论双行响应式头部彻底修复窄屏/大字号下 `999+` 竖排折行，并全量加固 Android 端窄屏多尺寸自适应布局。

### English
- **Viscous Droplet Collapsible Mini Player (#19)**: Upgraded the Android floating mini player with an OriginOS 7 AGSL Metaball viscous-droplet expand/collapse transition (58dp spinning vinyl droplet when collapsed with left-side touch pass-through, supporting tap and horizontal swipe).
- **Interactive Audio Output Sheet (#19)**: Upgraded the Android Now Playing audio output pill into an interactive liquid-glass sheet listening to `AudioDeviceCallback` hot-plug events, with an in-app media volume slider, native output switcher, and Bluetooth shortcut.
- **Landscape 3D Playlist Cover Flow Stage (#19)**: Added a full-bleed edge-to-edge 3D Cover Flow playlist stage for Android landscape Now Playing featuring a 90° vertical glass mirror deck, auto-hiding progress/transport controls (tap to reveal, auto-hide after 4.2s idle), and side-by-side landscape lyrics.
- **Comments Header Refactor & Multi-Size Adaptive Layout (#19)**: Refactored the song comments header into a responsive two-row layout to eliminate `999+` vertical wrapping on narrow screens / large font scales, and hardened multi-size narrow-screen adaptive layouts on Android.

---

## v0.1.5 (2026-12-23)

### 简体中文
- **Android & Wear OS 永久发布签名（#17）**：Release CI 正式接入永久 4096 位发布签名证书（并经 `apksigner` 验签），从此版本起所有后续版本支持原位覆盖升级零数据丢失（从旧临时签名版升级需先卸载旧版一次）。
- **Android 应用内直下安装更新（#17）**：新增 `AppUpdateInstaller` + `FileProvider` + 未知来源安装引导，支持带实时进度条的应用内下载并拉起系统安装器（保留浏览器回退按钮，并修复设置页标题显示当前真实版本号）。
- **歌单分组视觉清理与锁屏媒体通知强化（#17）**：移除歌单分组标签多余蓝色回退方标并修复 `PlatformLogoIcon` 小尺寸字号溢出；升级 `CodaPlaybackService` 媒体通知通道为 `IMPORTANCE_DEFAULT`（静音公开 + `FLAG_ONGOING_EVENT`）并补齐高清封面热刷新与曲目时长元数据，改善 OriginOS 等国产系统锁屏与控制中心识别。

### English
- **Permanent Release Signing for Android & Wear OS (#17)**: Wired a permanent 4096-bit release signing keystore into Release CI (verified with `apksigner`). Starting with this release, future upgrades install cleanly in place without data loss (users upgrading from an older ephemeral-signed build need to uninstall it once).
- **Android In-App APK Updater (#17)**: Added `AppUpdateInstaller`, `FileProvider`, and unknown-sources install permission guidance for in-app downloads with real-time progress and automatic system installer handoff (retaining a browser fallback button and fixing the Settings header to show the real installed version).
- **Playlist Tab Visual Cleanup & Lockscreen Media Notification (#17)**: Removed redundant blue fallback square badges on playlist group tabs and fixed `PlatformLogoIcon` font overflow at small sizes; upgraded the `CodaPlaybackService` media notification channel to `IMPORTANCE_DEFAULT` (silent, public, `FLAG_ONGOING_EVENT`) with hot-refreshed HD artwork and duration metadata for better lockscreen and control-center recognition on OriginOS and other Chinese Android ROMs.

---

## v0.1.4 (2026-12-23)

### 简体中文
- **Android 端「我的」页重构与大歌单性能修复（#14）**：
  - **歌单优先与平台管理重构**：优化「我的」页信息层级，突出用户歌单入口并重构音乐平台管理体验。
  - **修复网易云大歌单 QuickJS OOM 与 `null` 按钮文字**：消除大歌单解析时的 QuickJS 内存溢出问题，并修复异常 `null` 按钮文案显示。
  - **端上并发与搜索流畅度优化**：提升端上请求并发调度与搜索交互响应流畅度。
- **Windows 3D Cover Flow 光学统一与插件自动发现新鲜度升级（#15）**：
  - **3D Cover Flow 方案 A 统一 90° 镜面玻璃台面光学**：统一底边地平面与轻俯视机位，实现零断缝 1:1 柔化倒影与接触暗影。
  - **Rust / Node Bridge 不可变提交 SHA 插件发现**：自动发现锁定最新提交 SHA 以构造不可变 jsDelivr `@<sha>` 地址，目录缓存缩短至 10 分钟，并支持严格语义化防降级与 SHA-256 校验失败自动回退 GitHub Raw。

### English
- **Android Profile Playlist-First Refactor & Large Playlist Perf Fix (#14)**:
  - **Playlist-First Profile & Platform Management**: Reorganized the Android Profile screen to prioritize user playlists and streamline music platform management.
  - **QuickJS OOM & `null` Button Label Fix**: Fixed QuickJS out-of-memory crashes when loading large NetEase playlists and resolved `null` button text issues.
  - **On-Device Concurrency & Search Smoothness**: Improved client-side concurrency handling and search responsiveness.
- **Windows 3D Cover Flow Optics & Plugin Discovery Freshness (#15)**:
  - **Unified 90° Glass Floor Optics (Option A)**: Unified the Cover Flow ground plane and subtle top-down camera angle with seamless 1:1 softened reflections and contact shadows.
  - **Immutable Commit SHA Plugin Discovery (Rust / Node Bridge)**: Pinned plugin auto-discovery to the latest commit SHA for immutable jsDelivr `@<sha>` URLs, shortened catalog cache TTL to 10 minutes, enforced strict semver anti-downgrade, and added automatic fallback to GitHub Raw on SHA-256 mismatch.

---

## v0.1.3 (2026-12-23)

### 简体中文
- **文档精简（#10）**：精简 `README.md` 文案，移除冗余图片说明，阅读更聚焦。
- **Windows 端交互与视觉稳定性修复（#11）**：
  - **歌词稳态防闪烁与 Apple 灰配色**：修复逐字/逐行歌词刷新闪烁，未播放行统一调整为柔和 Apple 灰配色。
  - **自动隐藏悬浮细胶囊滚动条**：优化滚动条为轻盈自动隐藏悬浮细胶囊样式，不遮挡内容且保持视觉纯净。
  - **音量胶囊收起防穿透与错峰去重影**：修复音量滑块收起时的鼠标穿透问题，并错峰处理过渡动画以消除重影。
  - **已登录空歌单侧栏重同步提示**：当账号已登录但歌单为空时，侧栏提供清晰的重同步提示入口。
- **Rust Bridge 稳定性增强（#11）**：保留真实用户资料字段，并补充 `host-denied` 告警日志便于排查插件网络拦截。
- **流式并发搜索、严格原唱跨源匹配与切歌音量同步（#13）**：
  - **NDJSON 流式渐进搜索与单源缓存秒切**：Rust Bridge 新增 `POST /api/aggregate/search/stream`（Chunked NDJSON）与 QuickJS `Promise.all` 单次并发聚合，配合按单源分桶的 120s 共享缓存及 Windows 客户端结果缓存与旧请求自动取消，多平台搜索首屏毫秒级出图、切平台零卡顿。
  - **严格原唱跨源音频与评论匹配**：新增原唱歌手/标题一致性评分机制，自动拒绝翻唱、标注原唱、伴奏、Live/DJ 及错歌手候选结果，优先采用正版音乐平台原唱源并回传实际命中来源信息。
  - **切歌音量强制重同步**：修复 WPF `MediaPlayer` 在切换新曲目后音量重置或与当前滑块不同步的问题，在 `PlayUri` 与 `MediaOpened` 阶段强制重同步当前音量与静音状态。

### English
- **Documentation Streamlining (#10)**: Streamlined `README.md` copy and removed verbose image captions.
- **Windows UI & Interaction Fixes (#11)**:
  - **Flicker-Free Lyrics & Apple Gray Palette**: Stabilized lyrics rendering to eliminate flicker and aligned inactive lines with soft Apple gray styling.
  - **Auto-Hiding Floating Pill Scrollbar**: Refined scrollbars into slim, auto-hiding floating capsules.
  - **Volume Pill Collapse Fix**: Prevented pointer click-through when collapsing the volume capsule and staggered transitions to eliminate ghosting.
  - **Logged-In Empty Playlist Sidebar Prompt**: Added a clear resync prompt in the sidebar when a logged-in account has no playlists loaded.
- **Rust Bridge Reliability (#11)**: Preserved real user profile fields and added `host-denied` warning logs for plugin host-policy diagnostics.
- **Streaming Search, Strict Original-Artist Cross-Matching & Volume Resync (#13)**:
  - **NDJSON Progressive Search & Instant Platform Switching**: Added `POST /api/aggregate/search/stream` (chunked NDJSON) with QuickJS `Promise.all` bundled search, per-source 120s shared cache in Rust Bridge, and client-side bucket caching + stale-request cancellation on Windows.
  - **Strict Original-Artist Audio & Comments Matching**: Added candidate scoring that rejects covers, karaoke/accompaniment, Live/DJ edits, and mismatched artists while prioritizing verified original sources.
  - **Track-Change Volume Resync**: Fixed WPF `MediaPlayer` volume drift on new tracks by forcing volume/mute resync on both `PlayUri` and `MediaOpened`.

---

## Coda-Omni 0.1.2

### 简体中文
- **纯插件零内置架构与去中心化社区扩展自动发现**：
  - **主仓库彻底清零商业平台内置代码、接口域名与静态图标**：开箱即作为纯净本地无损音乐播放器运行；所有音乐平台插件均由用户通过去中心化开放社区协议（`topic:coda-omni-plugin`）按需下载或手动导入 `.codaplugin` / `.qplug` / 洛雪 `globalThis.lx` 脚本，经首次确认与 SHA-256 校验后在本机隔离沙盒运行，支持一键启停与卸载。
  - **安全依赖升级**：升级 Rust `zip` 至 `9.10`（拦截符号链接与路径穿越）与 `rsa` 至 `0.10`，解决上游安全告警并补充完整密码学/ZIP 回归单测。
- **全端 OriginOS 7 物理液态玻璃统一与 Apple SF Symbols 圆润实心图标体系**：
  - **Windows / Android 全端光学基准统一**：深浅双模式统一运行物理折射与微色散着色器（轻透空间模糊 + 紧凑外缘倒角折射 + 1px/1dp 45° 斜角边缘光 + 点触/悬停弥散光），彻底消除浅色模式黑边、深色模式 360° 白边与顶边宽糊带；全站侧栏水滴、抽屉操作胶囊、热搜/筛选标签、设置按钮、封面流控制与右键菜单全部对齐底部悬浮播放胶囊参数。
  - **移动端（Android）全面重构**：底部导航极简重构为 **`3 + 1`（主页 · 新发现 · 我的 + 独立搜索球）**，新增 1:1 桌面级「新发现」、通顶沉浸式歌手详情头图（零底缝渐隐 + 统一液态玻璃浮球）、全应用 Apple SF Symbols 圆润实心矢量图标，以及横/纵向滚动位置持久化、叠加层保活导航与详情页 LRU 缓存（返回零重刷、封面首帧零闪屏）；修复 Android QuickJS 异步 `coda.net.fetch` 等待与插件解压 `fd.sync()` 落盘。
- **Windows 旗舰桌面端 Apple Music 级交互精修与全链路性能优化**：
  - **悬浮播放胶囊与进度/音量重塑**：升级 5 键 Apple 播控、封面悬停 4.5% 微放大渐显对角展开箭头、底部净空纯净磨砂进度聚焦、点击展开式内嵌磨砂音量药丸与边缘严丝合缝零露尾滑块。
  - **全屏歌词与桌面歌词体验升级**：修复 YRC / TTML / LRC 逐字进度实时同步解析、升级 60fps 物理惯性/左键拖拽滚动（保留连续光学景深虚化）、桌面歌词支持位置缓存持久化与紧凑自适应宽度；Cover Flow 翻转歌单、播放列表抽屉与正在播放队列全面新增 60fps「正在播放」三柱声波动效。
  - **3D Cover Flow 零卡顿 & 全链路提速降耗**：3D 封面流改用稳定槽位复用 + 冻结成对倒影材质缓存 + 后台邻居预热并移除 3× `VisualBrush` 重绘；Rust Bridge 新增多源软超时、`MediaResponseCache` TTL 缓存与 `JoinSet` 并行详情回退；窗口最大化后全幅响应展开并平衡歌手页 Hero 构图比例；同步刷新全套 Windows 与 Android 15 深浅双色实机展示图。

### English
- **Pure-Plugin Zero-Builtin Architecture & Decentralized Community Auto-Discovery**:
  - **Zero Built-In Commercial Adapters or Assets**: The host app runs out of the box as a clean local lossless player; users optionally discover community `.codaplugin` / `.qplug` / LX `globalThis.lx` packages via open `topic:coda-omni-plugin` feeds or manual import, verified with first-run consent and SHA-256 inside isolated local sandboxes with one-click toggle/uninstall.
  - **Security Dependency Upgrades**: Upgraded Rust `zip` to `9.10` (with symlink & path-traversal rejection) and `rsa` to `0.10`, resolving Dependabot alerts with full unit test coverage.
- **Unified OriginOS 7 Physical Liquid Glass & Apple SF Symbols Solid Iconography Across Platforms**:
  - **Single Cross-Platform Optical Standard**: Both light and dark themes run unified physical bevel refraction, subtle RGB dispersion, and 1px/1dp 45° directional rim lighting across Windows and Android (AGSL), eliminating light-mode dark outlines and dark-mode 360° white rings across all pills, drawers, chips, dialogs, and context menus.
  - **Android Mobile Overhaul**: Streamlined bottom navigation to **`3 + 1` (Home · Discover · Profile + Search Orb)**, added desktop-parity Discover and full-bleed Artist Hero views, unified solid rounded SF Symbols icons, and introduced horizontal/vertical scroll persistence, overlay route keep-alive, and LRU detail/artwork caching (zero reload on back navigation), alongside Android QuickJS async fetch & ZIP `fd.sync()` fixes.
- **Windows Flagship UX Polish & End-to-End Performance Optimization**:
  - **Apple Music-Style Floating Player Bar & Lyrics**: Upgraded 5-button Apple transport controls, 4.5% cover hover zoom with expand glyph, frosted bottom-clearance progress scrubbing, click-to-expand inline volume pill, accurate YRC/TTML/LRC word-sync timing, 60fps inertial drag-scrolling lyrics preserving depth-of-field blur, persistent compact desktop lyrics, and 3-bar now-playing wave indicators in Cover Flow tracklists and Play Queues.
  - **Zero-Hitch 3D Cover Flow, Widescreen Responsive Grids & Bridge Caching**: Rewrote 3D Cover Flow with stable slot recycling and frozen paired reflection caches, added responsive widescreen column scaling and balanced Artist Hero framing, and introduced soft per-source timeouts, TTL response caching, and parallel `JoinSet` detail fallback in Rust Bridge.

---

## Coda-Omni 0.1.1

### 简体中文
- **内置七大合规音乐平台与全链路账号鉴权升级（B 站统一置底）**：
  - **新增「酷我音乐 (`kuwo`)」与「汽水音乐 (`qishui`)」原生内置适配器**：开箱即可浏览酷我飙升/热歌榜、酷我精选歌单、汽水热歌榜与歌单详情、全曲库单曲/歌手/专辑/歌单检索、官方公开音频流、同步/逐字（YRC）歌词及汽水听友热评；全端同步新增干净室 微颗粒酷我与汽水官方风格图标。
  - **酷狗音乐支持官方扫码登录**：接入酷狗 Web 签名官方二维码登录协议（`v2/qrcode` 与 `v2/get_userinfo_qrcode`），支持高清二维码实时渲染、轮询待扫/已扫/确认状态与头像昵称保存。
  - **Apple Music 升级官方 AMP API 与 Apple 官方页面登录**：直连官方 `amp-api.music.apple.com` 呈现 Apple Music 官方推荐歌单、榜单与专辑墙；新增 **「Apple 官方登录」** 流程（调用系统浏览器直达 `https://music.apple.com/cn/login`，零 WebView 套壳、零 DRM 破解），支持一键复制提取命令并实时校验 `media-user-token`，登录后同步个人 iCloud 资料库歌单、已收藏曲目、个人专属推荐与官方同步歌词（TTML）。
  - **全端平台顺序统一**：网易云音乐 → QQ 音乐 → 酷狗音乐 → 酷我音乐 → 汽水音乐 → Apple Music → 哔哩哔哩音乐（B 站调整至最末位）。
- **Apple Music 级视觉体验、全端微颗粒纯色图标与搜索交互精修**：
  - **浅色悬浮播放条对齐 Apple Music Web 均匀霜雾磨砂与黄金占比**：重写浅色液态玻璃着色器，彻底消除顶部白边与内描边，悬浮播放条精确遵循主工作区 `0.618` 黄金比例（`540px–720px × 52px`）。
  - **全平台应用 Logo 与全应用内小图标升级**：涵盖核心导航、播控、顶栏、托盘菜单、卡片播放钮与正在播放舞台的所有图标全面升级为 纯色实心剪影 + 细微银盐颗粒质感。
  - **Apple Music 风格单源全局搜索与「新发现」解耦**：保留侧栏唯一搜索框（`Ctrl+K` 直达、`×` 一键清空），移除右侧重复搜索框；主动检索关键词（如搜索歌手）时自动隐藏无关随机热词带，回到「新发现」随机探索态自动恢复。
  - **右上角窗口控制簇静息微点与悬停展开动画**：静息态仅保留与窗口圆角同心的三枚呼吸微点，鼠标悬停 120fps 弹性展开统一液态玻璃控制胶囊。
  - **底层稳定性修复**：修复 `IosSquircleBorder` 布局循环导致浅色播放列表抽屉与新发现页偶发布局失效的问题，并修复离线刷新热词误清空缓存列表的问题。

### English
- **7 Built-In Compliant Music Platforms & Upgraded Official Auth Flows (Bilibili Moved Last)**:
  - **New Native Adapters for Kuwo Music (`kuwo`) & Qishui / Soda Music (`qishui`)**: Out-of-the-box access to Kuwo Top/Rising Charts, curated playlists, full search, official public streams & synced lyrics, plus Qishui trending charts, playlist details, full catalog search, ByteDance VOD public streams, word-timed YRC lyrics, and listener comments — complete with clean-room film-grain platform icons across all platforms.
  - **Kugou Music Official QR Code Login**: Added signed Kugou Web QR login (`v2/qrcode` & `v2/get_userinfo_qrcode`) with live QR rendering, status polling, and profile/session persistence.
  - **Apple Music Official AMP API & Official Apple Login Page**: Upgraded Apple Music to live `amp-api.music.apple.com` charts, playlists, and albums; added an **Apple Official Login** flow launching `https://music.apple.com/cn/login` directly in the system browser (zero WebView wrappers, zero DRM circumvention) with live `media-user-token` validation to sync personal iCloud Library playlists, saved songs, recommendations, and official TTML synced lyrics.
  - **Unified Platform Order Across All Clients**: NetEase Cloud Music → QQ Music → Kugou → Kuwo → Qishui → Apple Music → Bilibili Music (placed last).
- **Apple Music Web Frosted Glass Bar, All-App Film-Grain Solid Icons & Search UX Polish**:
  - **Zero-Rim Uniform Light Frosted Player Bar & Golden Ratio Proportions**: Rebuilt light glass shader to eliminate the top white rim, matching Apple Music Web's smooth neutral frost at golden-ratio `0.618` width (`540px–720px × 52px`).
  - **All-Platform Solid-Fill + Subtle Film-Grain Iconography**: Upgraded both brand/launcher icons and all in-app UI glyphs across Windows, Web, Android, Linux, and Mini-Apps.
  - **Single-Source Global Search & Discover Decoupling**: Kept the sole sidebar search input (`Ctrl+K` shortcut, inline clear), renamed the discovery nav to Explore (`新发现`), and automatically hides unrelated hot-search chips during active keyword searches.
  - **Hover-Reveal Top-Right Window Controls & Core Layout Stability**: Concentric whisper dots expand smoothly at 120fps into a unified glass pill on hover; resolved WPF `IosSquircleBorder` arrange-cycle layout bug and offline hot-keyword cache wipe.

---

## Coda-Omni 0.1.0

### 简体中文
- **全平台视觉与交互深度统一（Android / Wear OS / Windows / Linux / Web / 小程序）**：
  - **统一深浅双套液态玻璃单一光学基准**：全应用所有液态玻璃组件（悬浮播放胶囊、歌单/精选卡片播放按钮、居中 3 秒轻提示、右侧播放列表抽屉、音质弹性切换浮层、系统托盘菜单与进度水珠）共享唯一深色烟熏黑曜石与浅色 双区折光参数，零黑边、零独立参数漂移；全端焕新「破界飞跃双音」连续曲率应用图标。
  - **动态背景亮度检测与自适应对比度组件 (`AdaptiveContrast`)**：默认在深色/彩色光幕下保持纯净白字；当专辑封面或浅色界面背景偏白时自动微调前景文字、评论列表、输入框、待播队列与未登录引导按钮至高对比墨色体系，杜绝白底白字。
  - **Apple Music 风格进度同步歌词变色与景深聚焦**：Windows、Web 与 Android 全端支持逐字（YRC / KRC / TTML）与标准 LRC 行内柔焦流光推进变色、对称向外高斯景深模糊、手动滚轮 38% 黄金区阅读聚焦与 3.2 秒自动回弹。
  - **开箱即用内置多平台合规适配与 Rust 轻量桥接引擎 (`server/bridge-rs/`)**：内置网易云音乐、QQ 音乐、哔哩哔哩音乐、酷狗音乐、Apple 音乐发现五大合规公开适配器与本地离线无损播放；新增 QQ 音乐官方 QQ 互联 OAuth2 + 微信开放平台双通道扫码登录、网易云/QQ/B 站真实头像与个人专属每日推荐歌单同步；完整保留 `.codaplugin` / `.qplug` / 洛雪 `globalThis.lx` 高级扩展沙盒。
  - **全新高频交互与随机发现体验**：单行水平轮播货架（支持滚轮横滑、纵向防误触锁与右侧柔焦渐隐引导）、全页带 `>` 区块标题（含我的歌单、推荐歌单、为你精选、为你挑选、热门唱片、单曲、歌手、专辑与歌手主页分区）均可一键进入完整集合浏览页、按平台动态随机拉取热门音乐搜索词与随机探索推荐（支持一键「↻ 换一批」与横向渐隐滚动）、卡片独立液态玻璃播放按钮与三柱律动声波、音质胶囊正下方 6 档弹性下拉切换、真实评论总数角标与同心圆角「热门/最新」排序、顶部下拉抓手随鼠标缩放收起、播放模式四态动态图标、鼠标悬停音量条滚轮微调音量。
  - **Windows 旗舰专属增强**：纯原生 WPF 硬件加速 3D `Cover Flow 封面流`（镜像倒影地板、方向键/滚轮翻阅与点击翻转曲目卡）、对标主流体验的原生液态玻璃系统托盘右键菜单（播控、音量滚轮、模式切换、桌面歌词与鼠标穿透锁定）、无底框纯透明液态水波进度桌面歌词、全站零 Win32 蓝框悬停与深浅圆角玻璃右键菜单、120fps GPU 离屏缓存大屏展开动效与全链路切歌并发防串扰保护。

### English
- **Cross-Platform Flagship Visual & Interaction Unification (Android & Wear OS, Windows, Linux, Web/PWA, Mini-Apps)**:
  - **Single-Spec Light & Dark Liquid Glass Architecture**: Unified optical glass parameters across floating player pill, card play buttons, 3s centered toasts, queue drawer, elastic quality dropdown, tray menu, and crystal progress droplet, paired with the refreshed continuous-curvature app icon set.
  - **Dynamic Background Luminance & Adaptive Contrast Component (`AdaptiveContrast`)**: Defaults to crisp white foreground over dark/colorful stage backdrops and automatically calibrates typography, comments, inputs, queue items, and sidebar auth cards to high-contrast ink whenever the backdrop luminance becomes bright.
  - **Apple Music-Style Progress-Synced Karaoke Lyrics**: Smooth multi-line feathered sweep coloring for both word-timed (YRC/KRC/TTML) and standard LRC lyrics across Windows, Web, and Android, alongside symmetric depth-of-field blur and scroll-to-focus browsing.
  - **Out-of-the-Box Compliant Multi-Platform Adapters & Rust Lightweight Bridge (`server/bridge-rs/`)**: Built-in public/guest adapters for NetEase Cloud Music, QQ Music (with upgraded dual-channel QQ OAuth2 + WeChat QR login), Bilibili Music, Kugou Music, and Apple Music Discovery, plus local lossless playback and optional `.codaplugin` / `.qplug` / `globalThis.lx` extension sandbox.
  - **Refined Controls, 3D Cover Flow & Randomized Discovery**: Pure native WPF hardware-accelerated 3D Cover Flow with mirror reflections & flip tracklists, horizontal fading shelves with anti-hijack scroll guard, clickable `>` full collection views (songs, artists, albums, playlists), randomized live music hot-search & discovery feed with one-click shuffle, elastic 6-tier quality switcher, compact real comment count badges, 4-state dynamic play-mode icons, drag-down Now Playing dismiss, hover mouse-wheel volume adjustment, theme-aware Liquid Glass context menus & hover states (zero Win32 blue highlights), Windows native Liquid Glass tray menu, borderless liquid-wave desktop lyrics, and race-free track switching.

---

## Coda-Omni 0.0.1

### 简体中文
- **首个全平台原生零套壳音乐播放器宿主里程碑正式发布**：
  - 严格采用干净室独立实现与 **PolyForm Noncommercial License 1.0.0** 非商业许可协议，零内置第三方商业音乐平台插件或版权音源，仅作为标准化开源宿主运行。
  - **共享核心与跨端桥接网关 (`core/`、`server/bridge/`)**：完整实现 `.codaplugin`（格式 1）ZIP 安装包校验（SHA-256）、Node.js VM 安全沙盒、洛雪 `globalThis.lx` 兼容运行时、`Range` 断点流代理及 `/api/sync` 跨端快照同步网关。
  - **Web / PWA 工作台 (`clients/web/`)**：React 19 + Vite + MIT WebGL2 液态玻璃材质、实时专辑封面四色呼吸流光提取、YRC / LRC / AMLL TTML 逐字渐变歌词、3D Cover Flow 封面流、24 小时听歌节奏分布与 PNG 分享卡片导出。
  - **Windows / Linux 桌面原生端**：Windows 采用 .NET 10 WPF + DWM Acrylic/Mica 与独立桌面悬浮歌词窗（支持系统媒体键）；Linux 采用 Python + GTK4 + Libadwaita + GStreamer + MPRIS2 D-Bus。
  - **Android & Wear OS 原生端 (`clients/android/`)**：Kotlin + Jetpack Compose + Media3 `ExoPlayer` 多模块工程，全面兼容手机、平板与独立 Wear OS 腕表端直连歌词播放。
  - **全平台小程序与原生轻应用 (`miniapps/`)**：微信小程序原生主源码配合自动化派生工具一键同步生成支付宝与抖音小程序（各 25 个源文件），覆盖快应用（QuickApp `.ux`）与鸿蒙元服务（HarmonyOS NEXT ArkTS Stage + 桌面万能卡片）。
- **全端高清图标体系与双色实机视觉规范**：
  - 新增 `tools/make_icon.py` 与 `tools/frame_screenshots.py`，统一生成并配置全端高精 Squircle 应用图标与多架构 `.exe` / `.apk` 自动发版产线。

### English
- **Initial Cross-Platform Native Release (Zero-WebView Clean-Room Architecture)**:
  - Released under **PolyForm Noncommercial License 1.0.0** as a pure music player host without any built-in commercial streaming services or copyrighted media sources.
  - **Shared Core & Plugin Bridge**: Standardized `.codaplugin` (format 1) VM sandbox, `globalThis.lx` script compatibility layer, HTTP `Range` stream proxy, and `/api/sync` state synchronization.
  - **Native Desktop, Mobile, Watch & Mini-Apps**: Pure native implementations spanning Web/PWA (React 19 + WebGL2 Liquid Glass), Windows (.NET 10 WPF), Linux (GTK4 + GStreamer), Android & Wear OS (Kotlin + Jetpack Compose + Media3), WeChat/Alipay/Douyin Mini-Programs, Android QuickApp, and HarmonyOS Atomic Services.
