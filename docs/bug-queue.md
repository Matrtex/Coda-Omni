# 缺陷跟踪

## Windows · 开发版点歌停在 0:00 并提示音频流不可用

**待定位**　0.1.21 开发版更新后，点歌显示「音频流不可用，请重新选择曲目，4 秒后自动切换下一首」，左下显示「官方播放器 ↗」。该提示来自在线曲目播放器的失败状态。失败后进度会归零，左下角仅提供跳转入口。

**离线对照**　旧桥接的整文件路径和新桥接的正常分段路径都能播完合成信号。初始化片损坏时解码器打开失败。后续分片获取失败或时长偏差超限时，桥接返回 502，播放器耗尽前一片后失败。以上均可触发同一提示。真实故障仍缺少分片序号、校验结果与解码阶段的脱敏记录。

## Android · 唱片室取消翻面菜单，右上角显示主音源头像

**修复**　首页移除目录按钮和唱片翻面，保留正面、音源筛选及播放交互。右上角展示首个启用平台的圆形头像，无点击操作。未登录、会话异常或图片不可用时显示默认头像，临时筛选不改变头像。

**验证**　API 35 独立模拟器检查深浅色、滚动和小屏。自制双账号数据覆盖主源切换、临时筛选、登出、会话异常和图片加载失败。

## Android · 音乐平台账号区真实叠卡与 Windows 独立预览

**实现**　Android 在「我的」账号管理位（直接替换原单条身份卡并保留「管理 >」入口与零平台回退）及「音乐平台与账号 → 我的音源 → 已安装」落地 1:1 账号叠卡（`SourceDeckPhysics.kt`、`SourceDeckCard.kt`、`SourceAccountDeck.kt`、`PlatformsScreen.kt`）。复用 EasyTodo `0338a536` `deck.rs` 前三卡顶中锚几何（0/8/15 等比露边、缩放 1 / 0.945 / 0.89、仅前卡内容可见）与可中断解析弹簧（展开 16.5 / 0.92、收起 18.5 / 1.0，反向保留位置速度、静止零刷新）。按视觉标尺 1:1 复刻 63 dp 高 / 10 dp 间距 / 16 dp 连续曲率圆角、通用元数据驱动的非均匀多点弥散柔光色场（左亮、上中低饱和深谷、右上柔光斑、底缘压暗）、沿连续曲率内侧的极细半透明白高光（顶部与四角略亮、底边渐弱）、单色透明图形、细白边圆头像与虚线访客占位、绿心/空心细白圈登录点、白底珊瑚勾与停用态品牌色相压暗+深色圆白减号；常态移除方块字标底、主音源胶囊、三横线与多余列，排序收进标题「排序」编辑态，管理与主音源操作保持可达。零商业平台硬编码或资源入仓，唱片室首页保留非交互主音源头像且不带入 Windows「全部音源」筛选卡。Windows 端另行交付独立本地自包含新版预览 `windows-source-deck-preview-v2.html`（未改动原稿与 `clients/windows/` 正式客户端），同步 1:1 色场、内高光与停用联动，并根治收起态 `#deckCardsLayer` 拦截导航与 `.deck-viewport` 重叠搜索上沿及隐藏卡焦点路径缺陷。

**验证**　`python tools/check_repo.py`（1194 文件）与 Android Gradle（`:shared:testDebugUnitTest`、`:app:testDebugUnitTest` 含 `SourceAccountDeckTest` / `PlatformManagerTest`、`:app:assembleDebug`、`:app:assembleDebugAndroidTest`、`:wear:compileDebugKotlin`）全部通过；隔离 API 35 模拟器（独立 `emulator-5562` / `adb -P 5067`，1080×2340 @ 440dpi，离线无网，未触碰 `5554` / 共享 `adb` / 真实账号）完成 `SourceAccountDeckDeviceTest` + `SectionHeadingTest`（`OK (5 tests)`）及真实 `MainActivity` 5 组匿名样本深浅色全链路录屏实测（`我的` 直接落卡展收/拖滑取消/中途反向/连切 + `音乐平台与账号` 展开/停用复启色彩联动/排序编辑态/首页全部→单平台→全部闭环），实测尺寸比例误差 `<= 1.2%`、5 卡×4 点多点弥散色场均 ΔE76 = `6.54`，逐帧目检无重影透字闪烁裁切错位。Windows v2 在独立无头 Chromium 上完成 5/8 平台 × 深浅色全回归（收起态全导航逐项实悬实点命中零拦截、`搜索` 上沿留白 `8.38px`、隐藏卡零焦点泄漏、展开不穿透、斜移/快进出/Tab/Esc/停用复启与静息 0 rAF 全部通过）。

**限制**　未接真实商业平台账号与线上下载源，演示仅使用虚构元数据与本地程序生成头像/图形；Windows 正式客户端（`clients/windows/`）按范围未改动，浏览器预览结果不等同于 NativeLab 静息 0 Present 实测；本隔离工作树未安装 `node_modules`，未执行 TS/Web 构建（本轮未修改任何 TS/Web 文件）。

## 后续处理 · 2026-12-30

| 条目 | 状态 | 轮次 | 范围与验收 |
| --- | --- | --- | --- |
| Q-20261230-01 | fixed | 3 | 保留独立小封面、底部 15% 渐变、中央播放圆键与顶部返回和更多的轻透玻璃。按最新红框取消信息及加入队列的常驻底、环和阴影，统一专辑页与曲目行同功能图形、黑白反色、点击及按压反馈。 |
| Q-20261230-02 | partial | 1 | Android 设置、听歌报告和平台分区移除装饰编号与占位，已安装标题同起点，保留数量、曲序、名次、日期和功能数字。Wear 已排查，无对应装饰编号。Windows 音乐平台及其余端待办。 |
| Q-20261230-03 | preview-ready | 2 | 已输出独立本地自包含新版预览 `windows-source-deck-preview-v2.html`（根治收起态 `#deckCardsLayer` 拦截导航、`.deck-viewport` 重叠搜索与隐藏卡焦点路径，同步 1:1 多点弥散色场、连续曲率内侧极细白高光、停用态色彩联动与 5/8 平台×深浅色全回归），并同步完成 Android「我的」与「音乐平台与账号」1:1 账号叠卡重做；未改动 Windows 正式客户端，待确认后接入 NativeLab。 |
| Q-20261230-04 | verified-local | 1 | 同源专辑打开即读，播放与页面合并读取，退出取消 QuickJS 等待，空结果及失败不复用。API 35 本地 QuickJS 十曲夹具，冷启/重进/慢页切换至首曲可见分别 1192→1030、453→220、2289→416 ms，含 Compose 测试同步。未接用户账号或实机，真实音源耗时待复测。 |
| Q-20261230-05 | fixed | 3 | 全屏播放不加常驻底板，按暗罩合成底色自动选择黑白图标。参照 Apple 播放中示意调整进度、时间与音质层级，放大实心三键，评论数贴图标，选中用尺寸和语义反馈。追加歌名右侧收藏和更多，保留位置与热区，移除暗底硬边，自动黑白反色，用空心及实心区分收藏状态，验证长标题、切歌、按压取消和菜单。横屏收藏同用黑白空实心，保留位置。 |
| Q-20261230-06 | fixed | 1 | Android 全屏歌词对齐 Windows NativeLab，变高行中心 42%，临界阻尼 10.5，释放后 2.6 秒回归。API 35 占位文本验证换行、反向、取消、暂停与跳转，连续 61 帧逻辑偏移对齐 Rust 运动模型。 |
| Q-20261230-07 | fixed | 1 | 曲目行「…」菜单改用不透明中性分组底、连续圆角和按内容排布的操作行。旧演示漏套 CodaTheme 导致紫底紫字，正式入口本已覆盖配色。按正式深浅主题复测开合、撤销、收藏、歌单、导出回调和曲目轻点播放，不改整行手势或全局主题。 |


## Android · 唱片室翻面菜单的线框图标与底栏实心图标不一致

**修复**　仅翻面菜单改用实心圆角四格、太阳或月牙、滑块、圆角柱和中心留孔的齿轮。沿用原有主题前景色和尺寸，备用弹层保留线框。

**验证**　API 35 独立模拟器深浅色截图中，五个图标的外接框均与原版一致。连续截帧检查正常翻面、快切和反向操作，未见线框闪回或错位。

## Android · 唱片室翻面菜单的五个红色图标过于醒目

**修复**　翻面菜单的五个图标改用底栏未选中图标的主题前景色。右上角关闭键、底栏选中项和备用弹层保留原色。

**验证**　API 35 独立模拟器浅色和深色截图取色分别为 #000000 和 #F5F7FA。连续截帧检查正常翻面、快切和反向操作，未见红色闪回。

## Android · 我的音源「已安装」前多余的 01 编号

**修复**　只在「音乐平台与账号 → 我的音源」省去分组编号和 10 dp 间距。标题沿分组左边距排版，右侧仍按音源数量显示，插件商店和其他分组保留原编号。

**验证**　离线渲染确认 390 dp 页面中标题起点与数量终点各距屏幕边缘 30 dp。定向测试覆盖浅色 10 个音源和深色同包 2 个音源。设备验收待补。

## Android · 自建歌单详情页的「播放全部」按钮过宽

**修复**　标题与曲目数下方改用居中的 48 dp 珊瑚红圆键和白色实心播放图标。保留「播放全部」读屏标签、空歌单禁用、按压回弹和从首曲开始播放的逻辑。在线歌单不变。

**验证**　Release 构建与 7 项定向测试通过，覆盖封面、禁用、播放顺序、小屏和双栏。Robolectric 离线逐帧检查了按住、取消和复位，触区保持 48 dp。设备验收待补。

## Android · 底栏选区切换时透出列表文字、图标提前变色和取消拖动误切页

**复现**　在 `fc5904f8` 让歌名位于底栏下方，往返点击或按住「主页」与「新发现」。移动选区内能读到歌名，跨项连点时图标与底色错开。横拖后发送 `ACTION_CANCEL` 还会进入途经页面。

**修复**　按压透镜曾绕过整栏的滤色与遮罩，直接重采样页面。现在只在过滤后的玻璃上绘制内嵌选区，保留按压拉伸、弹簧和原尺寸。图标与文字按同一弹簧位置着色，点击跨项不点亮中间页。拖动仅在栏内正常松手时提交，取消后回到当前页。

**验证**　Release 构建与 32 项 Android 定向测试通过。API 35 模拟器深浅色连续帧验证了消除二次取景和取消误切页，最终收紧着色时机后另复测浅色往返、连点、反向、取消与拖动松手。最终版深色动画仍待另行复拍。

## #87 与 #121 · 全端统一版本化歌单 JSON 导入导出与协议对齐（Issue #55）

**基线**　基于 `origin/main`（`a0560798`，v0.1.18），在分支 `drydraft/playlist-json-all` 实施（基线提交 `719a5992` 后完成全端安全与可靠性审计加固）。

**范围**　统一所有客户端离线歌单交换协议（`schema: "coda-omni.playlist-exchange"`, `schemaVersion: 1`, `kind: "playlist" | "playlists"`），盘点 Windows（NativeLab Rust / WPF C#）、Android（`:shared` / `:app`）、Web、Linux、Wear OS、微信/支付宝/抖音小程序、安卓快应用、鸿蒙元服务与 Bridge 网关。严格区分真实 UI 入口端（Web / Windows NativeLab / Windows WPF / Android）、仅共享协议支持端（Linux Python）与同步/引用边界端（Wear / 各小程序 / 快应用 / 元服务 / Bridge）。

**已处理**
- 协议与样例：新增版本化 JSON Schema（`core/schemas/playlist-exchange.v1.schema.json`）、全端共用正/负/安全/大整数测试样例（`core/fixtures/playlist-exchange/`，含 `v1-cloud-bigint-edge.json`、`legacy-bigint-and-leaks.json`、`invalid-cases.json`）、协议与全端盘点文档（`docs/PLAYLIST_JSON_PROTOCOL.md`）与跨端双向往返校验脚本（`tools/verify_playlist_exchange.py`）。
- 安全清洗加固（五端统一）：拦截 URL `userinfo`（`user:pass@` / `%40`）、敏感查询/片段参数（`X-Amz-Signature` / `vkey` / `sig` / `token` / `ticket` / `cookie` 等）、`/api/proxy/` 及递归 `data` / `extra` 中的 Windows/Unix/Android 本机路径、签名 URL、JWT 与音频载荷，剔除后变空的嵌套对象/数组一并省略。
- 身份与精度保真（五端统一）：全链路保留 `kind`（`song | cloud | local`）+ `sourceId` + 字符串 `id`（含 >53 位及 64 位无符号大整数如 `9007199254740993` / `18446744073709551615`），同 `(sourceId, id)` 的 `cloud` 与 `song` 在导入、导出及重启持久化中独立共存不碰撞。
- 严格版本与 UTF-8 校验：根对象出现任意版本标记（`schema` / `schemaVersion` / `formatVersion` / `protocolVersion`）时严格校验 `schema`、整数 `schemaVersion === 1`、`kind` 与 `playlists` 数量；无版本标记时兼容旧 WPF/Web/Android/单歌单/单曲格式；WPF 与 Web 启用严格 UTF-8 解码拒绝非法字节序列与自动切回 UTF-16。
- 落盘原子性与损坏恢复：Windows NativeLab（`session.json` + 导出）与 WPF（`playlists.json` + 导出）全部改用同目录临时文件 + 落盘同步 + 原子替换，确认写盘成功后再更新内存状态并回报成功；Android 新增损坏库原件保留 + 带校验时间戳备份恢复（`recoverCorruptStore`），SAF 导出改用缓存暂存 + `rememberSaveable` 轻量令牌，导入编辑自动等待 `initJob` 完成以在 Activity 重建后保活请求。

**验证**　全部通过：仓库门禁 `tools/check_repo.py`（926 文件）；`npm run check`（Core 13/13、Bridge 8/8、Web 13/13 + Vite 构建）；MiniApp 联调 `tools/test_miniapps.mjs`（2/2）；Linux Python 单测（19/19）；Windows NativeLab Rust 增量单测（`media::` 81/81）；Windows WPF C# 回归（936/936）；Android Gradle（`:shared:testDebugUnitTest`、`:app:testDebugUnitTest` 含 `PlaylistStoreTest`、`:wear:compileDebugKotlin` 全通过）；五端真实双向往返校验 `tools/verify_playlist_exchange.py`（含 `cloud`+大整数、递归防泄漏、重命名/删歌/删单、16 MiB 边界与写失败保原件）。

## #149 · 自建歌单自选封面与离线 JSON 迁移

**基线**　在 `drydraft/playlist-json-all` 完成事项 #87/#121 审计加固（`7d99980f`）后独立实施并单独提交。

**范围**　所有支持自建歌单创建与编辑的客户端（Web、Windows NativeLab Rust、Windows WPF C#、Android `:shared`/`:app`）及 Linux 共享协议模块。

**已处理**
- 协议扩展：在 `core/schemas/playlist-exchange.v1.schema.json` 增加可选 `playlist.coverImage`（`mimeType: image/jpeg | image/png | image/webp`、`width/height: 1..512`、`dataBase64`），新增共用迁移样例 `core/fixtures/playlist-exchange/v1-custom-cover.json` 与 4 项坏封面/越限/夹带路径负样例；完全兼容无 `coverImage` 的旧文件。
- 端侧处理与安全保护：各端选图后均解码重编码（1:1 居中裁剪、最大 512×512、单图 <= 128 KiB JPEG），彻底剥离 EXIF/GPS/tEXt 等元数据；绝不保存本机图片路径；单份 JSON 总封面预算 <= 4 MiB；损坏或越限 `coverImage` 严格报错拒绝，绝不静默丢图；取消选图或坏图完整保留原封面；默认不上传服务器（Web `/api/sync` 显式剥离 `coverImage`）。
- 全端 UI 同步：Web（`LibraryPage` 新建预览 + `DetailPage` 更换/恢复默认 + 侧栏/首页/封面流同步）、Windows NativeLab（新建浮层预览 + 详情头更换/移除 + 侧栏/集合页大卡与小卡同步 + `session.json` 原子持久化）、Windows WPF（侧栏新建内联预览 + 详情头更换/移除 + 侧栏/首页/集合页/封面流同步 + `playlists.json` 原子持久化）、Android（`PlaylistEditor` 新建/编辑/详情头选图预览更换移除 + 列表同步 + `PlaylistStore` 草稿封面跨 Activity 重建保活与离线原子持久化）、Linux Python（共享协议编解码与严格校验对齐）。

**验证**　使用程序生成的带敏感 `tEXt` 元数据非方形 PNG 样图、坏字节与 4 MiB 超预算用例，验证去元数据、1:1 居中裁剪、取消/坏图保原图、移除恢复默认、离线重启持久化与五端双向往返。全部门禁与回归通过：`tools/check_repo.py`（933 文件）；`npm run check`（Core 14/14、Bridge 8/8、Web 13/13 + Vite 构建）；MiniApp 联调 `tools/test_miniapps.mjs`（2/2）；Linux Python 单测（20/20）；Windows NativeLab Rust 增量单测（`media::` 82/82、`pages::carousel` 9/9、`sidebar::` 7/7）；Windows WPF C# 回归（958/958）；Android Gradle（`:shared:testDebugUnitTest`、`:app:testDebugUnitTest` 74/74 含 `PlaylistStoreTest` 3/3、`:wear:compileDebugKotlin` 全通过）；五端双向往返校验 `tools/verify_playlist_exchange.py`（核心样例 + TS↔Python + 8 项原生单/全量产物，含 `coverImage` 与 `cloud`+大整数无损往返）。

## 复审阻塞修复 · 落盘完整回滚、封面全量解码与隐私拦截、恢复入口及五端 v1 严格性对齐

**基线**　基于 `0fc4f0e8` 针对代码评审官复审提出的 2 项高危与 4 项中风险阻塞问题逐项修复并补充针对性回归测试。

**已处理**
- **高危 1（NativeLab 落盘失败完整回滚）**：`clients/windows/NativeLab/src/media/playlist_json.rs` 在合并写入前备份既有 `Stream` 的 `(cover, kind, data)` 与 `self.unsaved`，写盘失败或无变更时与歌单/曲目索引表一并完整还原（含 `set_playlist_cover` 的 `prev_unsaved` 还原）；新增 `rollback_restores_existing_stream_meta_and_unsaved_after_write_failure` 实测写失败 -> 解除阻塞后另存新歌单 -> 重启后既有曲目 `cover`/`kind`/`data` 保持原样且 `unsaved == false`。
- **高危 2（五端导入封面限资源全量解码与隐私元数据拦截）**：Core TS（`playlist-cover-decode.ts` / `playlist-cover.ts`）、Web（`playlistCover.ts` + `LibraryPage.tsx` 浏览器 `createImageBitmap` 二次解码）、Linux Python（`playlist_cover.py` 纯 Python + Pillow `LOAD_TRUNCATED_IMAGES=False`）、Windows NativeLab（`playlist_cover_png.rs` 严检 CRC32 + RFC1950/1951 完整扫描行/Adler32 + `playlist_cover.rs` WIC 全像素拷贝）、Windows WPF（`PlaylistCoverService.cs` CRC32 + `ZLibStream` + WIC 全像素拷贝）、Android（`PlaylistCover.kt` CRC32 + `Inflater` 完整扫描行 + `BitmapFactory`/`ImageIO` 全解码）在合并前统一完成限资源全量像素解码并明确拒绝含 EXIF/GPS/XMP/IPTC/tEXt/zTXt/iTXt/COM/ICCP 的图片，坏图整批原子拒绝并保留原库；共用 `invalid-cases.json` 扩展至 33 项（含截断 PNG/JPEG、含 `tEXt` PNG、含 EXIF JPEG）。
- **中风险（Android 损坏直达恢复与 SAF 重试）**：`PlatformsScreen.kt` 在 `store.corrupted` 时保持入口可点击并高亮提示直达恢复界面；`PlaylistStore.kt` / `PlaylistEditor.kt` 新增只读暂存读取 `readPendingExport`，仅在 SAF 输出流写入并 `flush` 成功后删除令牌，写失败保留原件与令牌并提供“重试导出 / 放弃导出”操作；补测 `PlaylistStoreTest` 覆盖损坏入口可用性与写失败重试保留。
- **中风险（Web 同步写盘回滚）**：抽离 `clients/web/src/services/playlistStorage.ts` 并在 `useLibraryStore.ts` 改为先同步持久化 `localStorage` 再提交内存与提示成功，遇到 `QuotaExceededError` 或写失败立即回滚内存并保留原存储；补测 `clients/web/test/playlistExchange.test.ts` 验证配额超限回滚。
- **中风险（WPF 3D 封面流封面刷新）**：`MainViewModel.Library.cs` 在 `RebuildUserPlaylists()` 发出 `UserPlaylists` 属性变更通知，`CoverFlowPageView.xaml.cs` 监听 `UserPlaylists` / `LibraryCoverUrl` 并通过 `RefreshLocalPlaylistCovers()` 刷新已加载卡组 `CoverUrl`、清理陈旧 `data:image/` 材质缓存并重新绑定槽位材质；补测 `PlaylistExchangeTests.VerifyCoverFlowCoverRefresh()` 在真实 WPF STA 上下文验证设图与移图同步。
- **中风险（五端显式 v1 严格性对齐）**：全五端统一要求显式 v1 必须提供非负整数 `exportedAt`、拒绝 `1.0` 等浮点字面量版本号与字段（含 JS 原始文本扫描 `assertStrictIntegerJsonFields`）、严格拒绝非 `song | cloud | local` 或非字符串 `song.kind`，同步扩展 `invalid-cases.json` 6 项协议负例。

**验证**　全部门禁、专项测试与五端往返通过：`tools/check_repo.py`（936 文件）；`npm run check`（Core 14/14、Bridge 8/8、Web 14/14 含配额回滚 + Vite 构建）；`tools/test_miniapps.mjs`（2/2）；Linux Python 单测（20/20）；Windows NativeLab Rust 单测（`media::` + `pages::carousel` + `sidebar::` 共 99/99 含全量回滚与 33 项负例）；Windows WPF C# 回归（972/972 含 CoverFlow STA 封面刷新与 33 项负例）；Android Gradle（`:shared:testDebugUnitTest`、`:app:testDebugUnitTest`、`:wear:compileDebugKotlin` 全通过）；五端双向往返校验 `tools/verify_playlist_exchange.py`（核心样例 + TS↔Python + 8 项原生单/全量产物全通过）。

## 复审收尾加固 · 五端封面解码 fail-closed、ICC 拦截与 Web 新建失败止损

**基线**　基于 `6f1a1b92` 修复复审最后收尾项。

**已处理**
- **五端封面解码严格 fail-closed 与结构有效/像素损坏拦截**：
  - Core TS 新增 `core/src/models/playlist-cover-jpeg.ts` 实现纯 TS 零依赖 baseline JPEG Huffman MCU 熵流完整校验，并在 `playlist-cover-decode.ts` 对无原生像素解码器的 WebP / 非 baseline JPEG 默认 fail-closed 明确拒绝（仅在 Web 浏览器先经过真实像素解码校验链路后放行）。
  - Web `clients/web/src/services/playlistCover.ts` 的 `verifyImportedCoversInBrowser` 在无 `createImageBitmap` 时先回退 `HTMLImageElement` 真实解码，两者皆不可用或解码失败时 fail-closed 明确抛错拒绝；补测 `clients/web/test/playlistExchange.test.ts` 验证缺解码器与解码失败拒绝路径。
  - Linux `clients/linux/src/coda_omni_linux/core/playlist_cover.py` 增加 baseline JPEG Huffman MCU 熵流校验且在缺少 Pillow（`ImportError`）时 fail-closed 抛出 `ValueError`；补测 `test_missing_pillow_fails_closed_without_mutating_existing`。
  - Android `clients/android/shared/src/main/kotlin/dev/codaomni/shared/PlaylistCover.kt` 增加 baseline JPEG Huffman MCU 熵流校验，纯 JVM `ImageIO.read` 返回 `null` 或抛异常时 fail-closed 明确拒绝；补测 `failClosedWhenDecoderReturnsNullOrCorruptPixelBatchPreservesLibrary`。
  - Windows NativeLab（`playlist_cover_jpeg.rs`）与 WPF（`PlaylistCoverJpegValidator.cs`）同步补齐 baseline JPEG Huffman MCU 熵流严格校验（覆盖 libjpeg/WIC 对截断熵流静默容错的缺口）。
  - `core/fixtures/playlist-exchange/invalid-cases.json` 扩展至 37 项，新增结构有效但像素损坏的 `cover-image-jpeg-corrupt-entropy`、`cover-image-webp-corrupt-bitstream` 以及 `cover-image-png-with-iccp-metadata`、`cover-image-jpeg-with-app2-icc-metadata`。
- **Web 新建失败止损与五端 ICC 元数据拦截**：
  - `useLibraryStore.ts` / `AppContext.tsx` 使 `createLocalPlaylist` 在持久化失败时返回 `null`、`addSongToLocalPlaylist` 返回 `boolean`；`TrackList.tsx`、`LibraryPage.tsx` 与 `PlatformAccountsSection.tsx` 在新建/加歌失败时中止后续加歌且不清空草稿或关闭弹窗。
  - Android 及全五端同步拦截 PNG `iCCP` 与 JPEG `APP2 ICC_PROFILE`。

**验证**　全部增量门禁与五端回归通过：`tools/check_repo.py`（939 文件）；`npm run check`（Core 14/14、Bridge 8/8、Web 15/15 + Vite 构建）；`tools/test_miniapps.mjs`（2/2）；Linux Python 单测（21/21）；Windows NativeLab Rust `playlist_json_tests`（7/7 含全部 37 项负例）；Windows WPF C# 回归（976/976 含全部 37 项负例）；Android Gradle（`:shared:testDebugUnitTest` `LocalPlaylistsTest` 9/9 + `:app:testDebugUnitTest` `PlaylistStoreTest`）；跨端往返 `tools/verify_playlist_exchange.py` 全通过。

## 终审最后两项收尾 · 纯 Core 基线 JPEG 同样 fail-closed 与 Web 按歌单原子提交

**基线**　基于 `d6115cf6` 收尾终审提出的最后 2 项问题。

**已处理**
- **高（纯 Core 基线 JPEG 强制完整像素解码器）**：`core/src/models/playlist-cover-jpeg.ts` 与 `core/src/models/playlist-cover.ts` 在缺少完整像素解码器时对基线 JPEG 同样 fail-closed 明确拒绝（不再仅凭熵校验放行）；新增 `PlaylistCoverPixelDecoder` 同步解码器钩子并在缺失、返回 `null`/`undefined`、抛错或尺寸不符时一律拒绝；Web `playlistCover.ts` 统一对导入与 Canvas 重编码产物执行浏览器原生像素解码校验；`core/test/playlist-exchange.test.ts` 补齐缺失/null/抛错/尺寸不符/合法解码全路径单测。
- **中（Web 按歌单原子提交与部分失败回报）**：`useLibraryStore.ts` / `AppContext.tsx` 扩展 `createLocalPlaylist(title, description?, coverImage?, initialSongs?, silent?)` 支持歌单与初始曲目一次原子写盘；`TrackList.tsx` 改为新建歌单与首曲一次原子落库，写失败不残留空歌单；`PlatformAccountsSection.tsx` 通过 `playlistStorage.ts` 的 `syncPlatformPlaylistsAtomic` / `formatPlatformSyncNotice` 先拉取歌单曲目再按歌单单次原子提交，详情拉取失败跳过创建（仅正常返回含空数组时允许创建），首个写盘失败立即中止并精确区分 `saved / detailFailed / writeFailed / untried` 计数回报；`clients/web/test/playlistExchange.test.ts` 补齐按歌单原子提交回滚与平台同步全状态单测。

**验证**　`python tools/check_repo.py`（939 文件）、`npm run check`（Core 15/15、Bridge 8/8、Web 17/17 + Vite 构建）、`node --test tools/test_miniapps.mjs`（2/2）与 `python tools/verify_playlist_exchange.py` 全通过。

## #146 · Windows 停止生成、上传、引用或优先下载 .codadelta，统一改为完整包自动更新

**基线与状态**　基线 `origin/main`（`a0560798`，`v0.1.18`），在 `5601cc1f` 基础上追修补齐正式通道自动检查应用版本、主界面醒目提示与确认弹窗、Bridge 精确 Full 匹配；已在分支 `drydraft/windows-full-update` 完成代码、CI、文档与隔离回归验证，已本地提交待复审，未开 PR、未发布、未部署、未改标签，未触碰历史发行或本机真实安装/用户数据。

**变更范围**
- **构建与发布脚本**：`tools/build_windows.py` 移除 `--previous-manifest` 参数、`previous` 差异生成路径、`.codadelta` 产物及临时差分包构建，仅输出并校验 `*-Windows-x64-Full-Setup.exe` 与 `*-Windows-x64-manifest.json`（保留 `coda-manifest.json` 安装清单与 `/VERIFY` 校验，并支持复用 `CARGO_TARGET_DIR` 增量编译）；同步更新 `tools/build_native_lab.py` 与 `tools/measure_native_lab.py`。
- **CI 流水线**：`.github/workflows/release.yml` 移除 `windows-release` 阶段的多余上版基线下载（`gh api .../releases/latest` + `previous.json`）及 `GH_TOKEN` 依赖，并在 `windows-release` 与 `publish` 阶段均增加零 `*.codadelta` 与预期 Full/manifest 资产门禁；`.github/workflows/build-native-platforms.yml` 同步更新步骤名称并增加零 `.codadelta` 与 Full/manifest 资产断言。
- **Bridge 严格精确匹配**：`server/bridge-rs/src/http/update/assets.rs` 新增 `select_windows_full()` 严格校验三段语义化版本、`tag == v{latest}`、官方 URL、精确文件名 `Coda-Omni-{latest}-Windows-x64-Full-Setup.exe`、非零体积与 64 位 SHA-256 摘要，并显式排除 `.codadelta`；`server/bridge-rs/src/http/update.rs` 在 Windows 检查更新时仅返回通过 `select_windows_full()` 的官方完整包并限定可下载白名单，错包、错版本、缺摘要或非法摘要一律返回空资产与空下载白名单，`POST /api/update/download` 对 `.codadelta` 与未验证包返回 `403`，同时兼容忽略旧版（`0.1.18`）手动检查携带的 `delta=true` 参数。
- **Windows 正式通道自动检查与主界面醒目提示**：`clients/windows/NativeLab/src/online/release.rs`、`engine.rs`、`main.rs`、`network.rs`、`shell.rs`、`panel.rs`、`panel/app_update.rs`、`pages/settings.rs`、`sidebar.rs`、`sidebar/header.rs`、`view/retain.rs` 实现正式通道（`LAB=false`）在 Bridge 就绪后异步限频自动检查应用版本（启动延迟 4 秒、常规 6 小时、失败重试 30 分钟），完全独立于插件目录刷新与热刷新（不依赖已装插件、不共用 `busy` 与任务组）；发现新版本后自动弹出 `Panel::AppUpdate` 确认弹窗，并在主界面侧栏顶部展示可一键唤起确认的「发现新版」徽标、左下角设置图标展示红点角标、设置页「关于与更新」保留完整状态与手动入口；必须经用户明确点击「更新并重启」后才下载完整包、校验 SHA-256 并静默安装重启；取消（「暂不更新」/ `Esc` / 背景点击）不下载、保留主界面徽标/设置页手动入口且同会话（含 Bridge 重连后）不对同一版本重复弹窗；在途检查与下载防并发合并；离线或错包缺摘要时自动检查静默无打扰，手动检查给出明确状态；`LAB=true` 测试通道跳过自动检查与正式安装。同步移除 `CodaOmni.Windows` 遗留 `.codadelta` 引用。
- **安装器异常状态智能修复/重装与客户端日志细化**：`clients/windows/Installer/src/health.rs`、`engine.rs`、`registration.rs`、`paths.rs`、`transaction.rs`、`main.rs`、`wizard.rs` 新增安装健康诊断（`Fresh` / `StaleRegistration` / `Legacy` / `Healthy` / `NeedsRepair` / `RelocateRequired`）：校验 `manifest.files` 全部已登记文件并强制必需核心文件集合（`CodaOmni.exe`/`CodaNativeLab.exe` 与 `coda-bridge.exe`）；安装入口将 HKCU 卸载项缺失字段、类型错误或畸形 `InstallLocation` 降级映射为 `NeedsRepair` / `StaleRegistration`（卸载 `installed_strict()` + `owned()` 维持严格 fail-closed）；提交后 `Batch::finish()` 临时文件清理失败降级为可恢复告警并尽力登记重启删除，不再误报已提交安装/卸载失败；遇到普通文件占位、reparse point（联接点/符号链接）、权限不足或同名目录时严守 reparse 安全边界、映射为 `RelocateRequired` 给出明确提示并解锁向导路径允许重选目录。同步在 `clients/windows/NativeLab/src/online/release.rs` 改用 `fs::symlink_metadata` 区分缺失 `coda-manifest.json`（`NO_MANIFEST`）、reparse/同名目录/非普通文件与权限错误，并写入 `diag_log`。
- **文档与升级说明**：更新 `clients/windows/README.md`、`docs/BUILD.md`、`docs/bridge-api-contract.md`、`docs/ARCHITECTURE.md`、`docs/WINDOWS_MIGRATION.md` 与本文件，明确说明 **`v0.1.18` 首次升级至新版本需在「设置 → 关于与更新」手动点击一次「检查更新」**，升级后即自动启用后台限频检查与主界面醒目提示。

**隔离验证证据**
0. **安装器异常修复/重装、审计边界与回滚**：`clients/windows/Installer/src/tests_repair.rs`、`tests_audit.rs` 与 `wizard/tests.rs` 覆盖非核心已登记文件篡改/缺失与缺少必需核心文件转 `NeedsRepair`、HKCU 卸载项缺失字段/类型错误/畸形 `InstallLocation` 安装降级而卸载 fail-closed、提交后暂存文件被占降级告警不误报失败、原路径为普通文件/Windows 联接点（外层及子目录）/同名目录严守 reparse 安全边界且允许 GUI 重选目录、HKCU 残留+目录不存在/为空/仅含第三方文件重装与拦截、缺失 `coda-manifest.json`/`Uninstall.exe` 与 `ManifestSHA256` 失配修复及回滚、`LocalAppData`/`AppData` 隔离数据保留；`NativeLab` `check_install_manifest_distinguishes_missing_dir_and_reparse` 覆盖缺失清单、普通文件、同名目录与联接点分类。
1. **无人点击自动提示、取消、跨 6 小时复查、防重、防并发与独立性**：`NativeLab` `online::release::tests::auto_check_prompts_without_click_and_cancel_prevents_download_and_repeat`、`open_panel_receiving_newer_version_does_not_reprompt_and_retract_clears_badge` 与 `confirm_downloads_verified_full_and_recovers_on_launch_or_download_failure` 通过真实本机回环 TCP 模拟 Bridge 实测：0 插件状态下（`LAB=false`）Bridge 就绪到点后无需任何点击自动请求 `/api/update/check?platform=windows&currentVersion=0.1.18`（无 `delta` 参数）并弹出 `Panel::AppUpdate`，下载请求计数保持 `0`；插件热刷新不清除 offer 或干扰更新态；点击「暂不更新」后关闭弹窗、不下载、保留主界面「发现新版」与设置页入口；保留旧 offer 跨过 6 小时周期复查时，同版本 `0.1.19` 由 `prompted_version` 独立去重不重复弹窗，远端出现更高版本 `0.1.20` 更新 offer 并仅弹一次（旧面板已开着展示时同步消费新版本待提示，关闭后再 tick 不重弹），远端撤回版本（`up_to_date`）或标签仍在但有效 Full 撤包（`BAD`）时自动清角标/关弹窗，而暂时离线保留旧角标；用户确认后防双击并发，下载中断或启动失败恢复入口并重排 30 分钟退避，清单不匹配（`BAD`）退回「检查更新」并重排 30 分钟退避。
2. **离线无打扰与错包缺摘要**：`NativeLab` `offline_and_bad_asset_auto_check_stay_silent_while_manual_reports_and_dedups` 验证离线及空/缺摘要响应下自动检查零弹窗、零 Toast、零文案污染且受重试限频保护，同时验证在途自动检查与手动检查合并为单次请求、手动检查明确提示错误；`bridge-rs` `update::tests::check_update_picks_exact_official_full_and_rejects_bad_assets` 与 `update::assets::tests::verified_rejects_missing_or_invalid_digest_and_zero_size` 覆盖错版本包前置、非 Full 包、缺摘要、非法摘要、非官方 URL、零体积与 `.codadelta` 全部拒绝。
3. **0.1.18 手动检查与安装回滚**：`bridge-rs` `check_update_query_ignores_legacy_delta_flag` 与 `update_full_only_test.rs` 验证兼容忽略旧版 `delta=true` 且 `POST /api/update/download` 对 `.codadelta` 与未验证包均返回 `HTTP 403`；`Installer` 26 项非 ignored 测试全过（含 `full_upgrade_from_0_1_18_preserves_data_and_rolls_back_on_failure`、`rollback_does_not_overwrite_unrelated_data`、`rollback_restores_files_when_a_late_step_fails`、`corrupt_incomplete_and_unlisted_files_fail_closed`、`tests_migration` 与 `tests_running`），复用既得真实 `Full-Setup.exe` 已验 `/VERIFY` 正反例与零 `.codadelta` 资产。
4. **全仓门禁**：增量复用 `C:\CodaUnified-07ffb9b49a83\target` 跑通 `bridge-rs`、`NativeLab`（含 `LAB=false` 默认模式及 `native-lab` 特性校验）、`Installer`、`core/native`、`core/library` 全量 Rust 测试与 `npm run check`（`check_repo.py`、`typecheck`、`core`/`bridge`/`web` 单测、`vite build`）。

**C 盘空间记录（复用 `C:\CodaUnified-07ffb9b49a83\target`，不重复打包、不清理宿主机数据）**
- 构建与测试前后均核对 C 盘可用空间并随交付报告同步回报，低于 10% 时显式预警且避免额外大写入。

**验证限制**
- 未修改历史 GitHub Release（`v0.1.18` 保留原资产），未开 PR、未发布、未部署、未改标签；未对本机真实 `HKCU` 安装登记或真实用户数据执行实机 `/SILENT /RESTART` 覆盖安装，真实线上 GitHub Release 自动升级与 GitHub Actions `windows-latest` 托管覆盖安装流水线待复审合并与发版后验证。

## Android v0.1.22 预览版社区扩展刷新不可达与 0/10 下载失败诊断（待后续补齐 Android 端兜底与可观测性）

**基线与状态**　基于 `drydraft/android-v0122-ui`（`d5562d87`，对照发版分支 `origin/main` / `v0.1.20` `a5a0faa0` 与 PR #68 `f3de84e8`）；仅只读诊断并保留模拟器现场，未改产品代码，待后续独立排期补齐 Android 漏同步项。

**现象**　在 `CodaOmni_Pixel_API35` 预览版进入「音乐平台与账号」后显示“社区扩展发现网络不可达，正在显示缓存，请重试”，点击「全部下载与更新」全部失败（`已完成 0/10，失败 10`）。

**直接根因（环境层，非代码回归）**
- 预览分支相对 `origin/main`（`v0.1.20`）在 `clients/android/shared` 与 `AndroidManifest.xml` 为 0 改动；应用联网权限正常（`INTERNET` / `ACCESS_NETWORK_STATE` 均 `granted=true`），时钟与 TLS 握手正常（宿主机直连 `api.github.com`、jsDelivr 三节点 `cdn/fastly/gcore.jsdelivr.net` 目录与 `.codaplugin` 包均返回 `HTTP 200`）。
- 现场模拟器彻底断网：`dumpsys wifi` 显示 `AndroidWifi` 被系统永久禁用（`reason=NETWORK_SELECTION_DISABLED_NO_INTERNET_PERMANENT`，冷启动后拒绝自动重连）；`dumpsys telephony.registry` 为 `OUT_OF_SERVICE`；`ip -brief addr` 显示 `eth0`/`wlan0` 均 `DOWN`、路由表为空、`Active default network: none`，模拟器内 `ping` 全部返回 `Network is unreachable`（老板原图右上角亦无 Wi-Fi/蜂窝图标）。

**对照 Windows / Bridge（PR #68 `f3de84e8`）漏同步与待改进项（非本次 0/10 主因）**
- **老缓存反推仓库兜底漏同步**：Bridge `server/bridge-rs/src/http/discovery.rs::read_persisted_community_repos` 在缺少 `discovered-repos.json` 时会从旧 `bootstrap-cache.json` 反推仓库名免依赖 `api.github.com`；Android `CommunityPluginDiscovery.kt::loadPersistedRepos` 仅读 `coda_community_repos_v1` 且未从旧缓存 `coda_community_catalog_cache_v2` 的 URL 反推仓库（现场缓存建于 `2026-12-28 10:54:40` PR #68 合入前，无 `coda_community_repos_v1`）。
- **自定义源目录镜像回退漏同步**：Bridge `bootstrap.rs::fetch_custom_feed_with_fallback` 对自定义源启用多节点 jsDelivr 回退；Android `PluginZipInstaller.fetchHubCatalog()` 仅直连单次请求未回退镜像（社区发现与包下载 `installFromUrl` 已在 PR #68 同步三节点 jsDelivr + Raw 回退）。
- **无网预检与脱敏错误日志缺失**：`DirectHttp.send()` 与 `PackageDownloads.kt` 吞掉底层异常且不输出脱敏日志（导致 `logcat` 零报错、UI 仅显示“失败 10”），亦未通过 `ConnectivityManager` 区分“设备离线/无活跃网络”与“远端源不可达”。

**临时恢复办法（不改代码）**
- 在当前模拟器系统「设置 → 网络和互联网 → 互联网」手动点击连接 `AndroidWifi` 清除 `NETWORK_SELECTION_DISABLED_NO_INTERNET_PERMANENT`（或允许操作时执行 `adb shell cmd wifi connect-network AndroidWifi open`）；若需防国内无代理下再次被 Google 204 探测判无外网，可在后续启动模拟器时指定 `-dns-server 223.5.5.5,114.114.114.114`（必要时加 `-http-proxy http://10.0.2.2:10808`）。
