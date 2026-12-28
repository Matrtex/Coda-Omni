# 缺陷跟踪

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
