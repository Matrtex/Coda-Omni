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
