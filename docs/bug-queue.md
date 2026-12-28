# 缺陷跟踪

## #87 与 #121 · 全端统一版本化歌单 JSON 导入导出与协议对齐（Issue #55）

**基线**　基于 `origin/main`（`a0560798`，v0.1.18），在分支 `drydraft/playlist-json-all` 实施。

**范围**　统一所有客户端离线歌单交换协议（`schema: "coda-omni.playlist-exchange"`, `schemaVersion: 1`, `kind: "playlist" | "playlists"`），盘点 Windows（NativeLab Rust / WPF C#）、Android（`:shared` / `:app`）、Web、Linux、Wear OS、微信/支付宝/抖音小程序、安卓快应用、鸿蒙元服务与 Bridge 网关。所有具备歌单管理能力的端补齐单个与全部歌单 JSON 导入导出，其余端在 `docs/PLAYLIST_JSON_PROTOCOL.md` 明确共享协议适配边界。

**已处理**　新增版本化 JSON Schema（`core/schemas/playlist-exchange.v1.schema.json`）、全端共用正/负测试样例（`core/fixtures/playlist-exchange/`）、协议与全端盘点文档（`docs/PLAYLIST_JSON_PROTOCOL.md`）与跨端双向往返校验脚本（`tools/verify_playlist_exchange.py`）。在 `@coda-omni/core`（`playlist-sanitize.ts` / `playlist-exchange.ts`）、Web（`useLibraryStore.ts` / `AppContext.tsx` / `playlistFile.ts` / `LibraryPage.tsx` / `DetailPage.tsx` / `TrackList.tsx`）、Windows NativeLab（`playlist_codec.rs` / `playlist_json.rs` / `picker.rs` / `collection.rs` / `library.rs` / `dialogs.rs` / `profile.rs` / `queue.rs` / `prefs.rs`）、Windows WPF（`PlaylistExchangeService.cs` / `MainViewModel.PlaylistExchange.cs` / `LocalLibraryService.cs` / `LibraryPageView`）、Android（`LocalPlaylists.kt` / `PlaylistEditor.kt`）及 Linux 共享协议模块（`playlist_exchange.py`）落地统一 v1 编解码。兼容旧 WPF `playlists.json`、Web `localPlaylists` / `SyncSnapshot`、Android 无信封数组及单歌单/单曲格式；保持跨来源混排顺序与 `songKey` 去重、按 `id` 优先且忽略大小写标题兜底的幂等冲突合并、16 MiB / 深度 64 / 整份原子校验的坏文件保护，并彻底剥离凭据、代理票据、音频载荷与本机路径。

**验证**　全部通过：仓库门禁 `tools/check_repo.py`（921 文件）；`npm run check`（Core 12/12、Bridge 8/8、Web 12/12 + Vite 构建）；MiniApp 联调 `tools/test_miniapps.mjs`（2/2）；Linux Python 单测（18/18）；Windows NativeLab Rust 增量单测（`media::` + `pages::carousel` 89/89，含 `playlist_json_tests` 4/4）；Windows WPF C# 回归（886/886）；Android Gradle（`:shared:testDebugUnitTest` 71/71、`:app:testDebugUnitTest` 通过、`:wear:compileDebugKotlin` 通过）；五端真实双向往返校验 `tools/verify_playlist_exchange.py`（`Seed → Rust NativeLab → Windows WPF → Android Kotlin → Rust NativeLab ↔ Core/Web TS ↔ Linux Python`，校验 8 份原生单/全量导出产物，零凭据/音频/本机路径泄漏）。
