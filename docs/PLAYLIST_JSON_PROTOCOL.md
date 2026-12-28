# Coda-Omni 全端统一歌单 JSON 协议与适配边界（v1）

本协议定义 Coda-Omni 所有客户端之间离线交换自建歌单的统一版本化 JSON 契约，覆盖事项 #87（Issue #55）、事项 #121 与事项 #149（自建歌单自选封面）。

- **Schema 标识**：`coda-omni.playlist-exchange`
- **当前版本**：`schemaVersion = 1`
- **正式 JSON Schema**：`core/schemas/playlist-exchange.v1.schema.json`
- **全端共用测试样例**：`core/fixtures/playlist-exchange/`

---

## 一、统一版本化格式（v1）

导出文件分为两种语义形态（均使用统一顶层信封，确保单/全量解析路径一致）：

1. **单个歌单导出**：`kind = "playlist"`，`playlists` 数组严格包含 1 个歌单对象。
2. **全部歌单导出**：`kind = "playlists"`，`playlists` 数组包含当前全部本地自建歌单（按端内顺序排列）。

```json
{
  "schema": "coda-omni.playlist-exchange",
  "schemaVersion": 1,
  "kind": "playlist",
  "exportedAt": 1735344000000,
  "playlists": [
    {
      "id": "pl-mixed-001",
      "title": "夜航混合歌单",
      "description": "跨来源混合顺序样例",
      "coverUrl": "https://example.invalid/covers/night-flight.jpg",
      "createdAt": 1735340000000,
      "updatedAt": 1735343000000,
      "songs": [
        {
          "id": "1001",
          "sourceId": "source-alpha",
          "title": "同名曲目",
          "artists": [{ "id": "ar-a1", "name": "歌手甲" }],
          "artistText": "歌手甲",
          "album": { "id": "al-a1", "name": "星图" },
          "albumName": "星图",
          "durationMs": 243000,
          "coverUrl": "https://example.invalid/covers/a1.jpg",
          "kind": "song",
          "data": { "mid": "alpha-mid-1001" }
        }
      ]
    }
  ]
}
```

### 字段约定

- **歌单对象**：`id`（稳定唯一标识）、`title`（1–100 字符、无控制字符）、`description`（可选）、`coverUrl`（仅允许纯净 `http://` 或 `https://`）、`coverImage`（可选离线自选封面对象，见第五节）、`createdAt` / `updatedAt`（Unix 毫秒时间戳）、`songs`（有序曲目引用数组）。
- **曲目引用对象**：`id`（字符串，保留 53 位以上及 64 位无符号大整数精度）+ `sourceId` + `title` 必填；`artists` / `artistText`、`album` / `albumName`、`durationMs`、`coverUrl`、`kind`（`song | cloud | local`）、`data`（仅允许非敏感目录检索扩展字段）可选。

---

## 二、旧格式兼容矩阵与严格版本校验

当根对象出现**任意版本标记**（`schema` / `schemaVersion` / `formatVersion` / `protocolVersion`）时，全端统一执行严格校验；仅在无版本标记时进入旧格式兼容分支：

| 来源格式 | 结构特征 | 兼容策略 |
| --- | --- | --- |
| 统一协议 v1 | 根对象含任意版本标记（`schema` / `schemaVersion` / `formatVersion` / `protocolVersion`） | 严格校验 `schema === "coda-omni.playlist-exchange"`、严格整数 `schemaVersion === 1`（拒绝 `1.0` 等浮点字面量）、`kind === "playlist" \| "playlists"`、必填非负整数 `exportedAt` 与 `playlists` 数组（`playlist` 时长度必须为 1）；缺失字段、未知标记或不支持版本直接拒绝 |
| 旧版 `SyncSnapshot` v1 | 根对象含 `version`（且无上述版本标记） | 仅允许严格整数 `version === 1`（拒绝 `1.0`）且具备 `playlists` 数组；其他版本号直接拒绝 |
| 旧版 Windows WPF `playlists.json` | 无版本标记的顶层数组，PascalCase 字段（`Id` / `Name` / `IsCloud` / `Songs` / `SourceId` / `ArtistText` / `AlbumName` / `LocalPath`） | 跳过 `IsCloud: true` 云端只读条目；大整数 `Id` 预保护并保持字符串精度；剥离 `LocalPath` / `LocalLrcPath` |
| 旧版 Web `localPlaylists` | 无版本标记的 `{ "localPlaylists": [...] }` | 提取本地歌单数组，兼容 `artists` 为字符串或数组、`album` 为字符串或对象 |
| 旧版 Android 无信封数组 | 无版本标记的顶层数组 `[ { id, title/name, isCloud, songs/tracks } ]` | 跳过 `isCloud: true`，剥离外部文件里的 `localUri` 与任意扩展敏感字段 |
| 单歌单对象 / 单曲对象 / 曲目数组 | 无版本标记的 `{ title, songs }` 或 `{ id, sourceId, title }` 或 `[{ id, sourceId, title }]` | 单个歌单直接解析；纯歌曲对象或数组自动归入「导入的歌曲」 |

---

## 三、身份标识、冲突合并、坏文件保护与安全边界

1. **曲目身份、大整数精度与混合来源顺序**：
   - 曲目身份由 `kind`（`song | cloud | local`）+ `sourceId` + 字符串 `id`（含超过 JS 53 位精度及 64 位无符号大整数如 `9007199254740993` / `18446744073709551615`）共同组成。
   - `cloud` 与普通 `song` 即使拥有相同的 `(sourceId, id)`，在导入、排序、导出及重启持久化全链路中均独立共存、不碰撞不丢失。
   - 来自不同 `sourceId` 的同 `id` 曲目视为不同曲目并**严格保留原有混排顺序**；相同曲目键在歌单内按首次出现位置去重。
2. **冲突合并与幂等性**：
   - 导入合并按歌单顺序执行：优先按非空 `id` 精确匹配已有歌单；未命中时回退按忽略大小写的 `title` 匹配。
   - 命中冲突时**保留本地已有 `id`、`title` 与曲目顺序**，仅将导入歌单中尚未出现的曲目按原序去重追加到末尾；仅当本地 `description` / `coverUrl` 为空且导入值合法时补充。
   - 同一文件内出现重复歌单时按同一规则折叠；对同一份 JSON 重复导入必须幂等（二次导入不产生任何变更）。
3. **坏文件原子保护与落盘可靠性**：
   - 外部文件严格限制体积上限 **16 MiB**、**严格 UTF-8 编码**（拒绝非法 UTF-8 字节序列，不自动切回 UTF-16，允许去除前导 UTF-8 BOM）、JSON 嵌套深度 **<= 64**、禁止根对象后尾随垃圾字符。
   - 整份文件采用**原子校验**：只要任意歌单或曲目缺少必填标识/标题、类型非法（含浮点/布尔型 ID、非 `song|cloud|local` 的非法 `song.kind`、浮点版本号 `1.0` 或显式 v1 缺少 `exportedAt`）或版本标记不匹配，整体拒绝导入，不部分写入、不污染现有歌单与持久化文件。
   - **原子替换、先落盘后成功与完整回滚**：Windows NativeLab / WPF 的导出文件与本地歌单库均采用「同目录临时文件 + 落盘同步 + 原子替换」，导入与保存须先确认落盘成功再回报成功；NativeLab 落盘失败时连同既有 `Stream` 的 `cover`/`kind`/`data` 与 `unsaved` 状态一并完整回滚；Web 端先同步落盘 `localStorage` 再提示成功，遇配额超限或写失败自动回滚内存并保留原存储。
   - **Android 损坏库安全恢复与重建保活**：Android 检测到 `playlists.json` 损坏时保留原件并暂停写入，入口保持可点击并醒目标示以直达恢复界面，提供「先完整备份至带时间戳文件并校验，再原子恢复空库」的安全恢复路径；SAF 导出载荷暂存应用缓存并通过 `rememberSaveable` 保存轻量令牌，仅在写入并 `flush` 成功后消费删除，失败可保留原件直接重试；导入编辑自动等待初始化完成，确保 Activity 重建后请求不丢。
4. **安全与隐私边界（无凭据、无音频、无本机私有路径、无签名 URL）**：
   - 导出与导入清洗拦截 URL `userinfo`（`user:pass@` / `%40`）、敏感查询/片段参数（`X-Amz-Signature` / `X-Goog-Signature` / `OSSAccessKeyId` / `vkey` / `sig` / `token` / `ticket` / `cookie` / `wsSecret` / `hdnts` 等）、`/api/proxy/` 及路径内签名段。
   - 递归清洗 `data` / `extra` 中的敏感键、Windows/Unix/Android 本机路径（`C:\`、`\\server\`、`/Users/`、`/storage/`、`file://`、`content://`）、JWT、音频直链与载荷，剔除后变空的嵌套对象/数组一并省略，避免空壳残留。

---

## 四、全端与全部入口盘点及适配边界

| 端 / 模块 | 源码位置 | 真实 UI 入口状态 | 统一 JSON 支持层级 | 共享协议与适配边界说明 |
| --- | --- | --- | --- | --- |
| **共享核心 (`@coda-omni/core`)** | `core/src/models/playlist-exchange.ts` | 无独立 UI（基础库） | **协议基准实现** | 全端单一事实基准（Schema v1 + 共用样例 + 跨端往返基准） |
| **Windows 原生桌面（NativeLab / Rust）** | `clients/windows/NativeLab/` | **完整 UI 入口**（侧栏/歌单页：新建、重命名、删除、加曲、删曲、排序、单/全量导入导出） | **真实端内 UI + 原子持久化** | 事项 #121 主交付端；导出与 `session.json` 均原子落盘确认，完整保留 `cloud`+大整数 ID |
| **Windows 参考端（WPF / C#）** | `clients/windows/CodaOmni.Windows/` | **完整 UI 入口**（`LibraryPageView`：自建歌单与单/全量导入导出） | **真实端内 UI + 严格 UTF-8 + 原子持久化** | 对齐统一 v1 协议、严格 UTF-8 读取、先落盘后更新内存，纳入 `CodaOmni.Windows.Tests` 回归 |
| **Android 手机端（`:shared` + `:app`）** | `clients/android/shared/` & `clients/android/app/` | **完整 UI 入口**（`PlaylistEditor`：新建、重命名、删除、拖拽排序、单/全量 SAF 导入导出、损坏库恢复） | **真实端内 UI + `AtomicFile` + Activity 重建保活** | 事项 #87 升级为统一 v1 信封；保留旧格式兼容、损坏库安全备份恢复与私有 `localUri` 隔离 |
| **Web / PWA 端** | `clients/web/` | **完整 UI 入口**（`LibraryPage` 批量导入导出 + `DetailPage` 单歌单导出/重命名/删歌/排序） | **真实端内 UI + 严格 UTF-8** | 直接复用 `@coda-omni/core` 编解码与合并引擎；`SettingsPage` 全量快照同步独立运作 |
| **Linux 原生桌面（GTK4 / Python）** | `clients/linux/` | **暂无自建歌单管理 UI**（当前仅含推荐/搜索/我喜欢/本地音频/听歌报告） | **仅共享协议模块支持**（`core/playlist_exchange.py`） | 明确边界：仅协议层对齐统一 v1，暂未提供 GTK4 自建歌单界面与导入导出按钮，后续新增本地歌单页时直接接入 |
| **Wear OS 手表端（`:wear`）** | `clients/android/wear/` | **无歌单管理与文件选择器 UI** | **仅共享 `:shared` 依赖** | 明确边界：腕表端专注播控与微歌词，由手机端（`:app`）或桌面端管理歌单 |
| **微信/支付宝/抖音小程序** | `miniapps/wechat/`（派生 `alipay/`、`douyin/`） | **无本地歌单 CRUD UI** | **仅共享 `Song` 引用与 `/api/sync` 边界** | 明确边界：受沙盒限制仅同步我喜欢/历史，不携带凭据或音频 |
| **安卓快应用（QuickApp）** | `miniapps/quickapp/` | **无本地歌单 CRUD UI** | **仅共享 `Song` 引用与 `/api/sync` 边界** | 明确边界：轻客户端播控与快照边界，歌单文件交换由完整原生端负责 |
| **鸿蒙元服务（HarmonyOS Atomic）** | `miniapps/harmonyos-atomic/` | **无本地歌单 CRUD UI** | **仅共享 `Song` 引用与 `/api/sync` 边界** | 明确边界：元服务与 2×4 卡片专注轻量播放与快照拉取，不承担歌单文件管理 |
| **Bridge 网关（Node / Rust）** | `server/bridge/` & `server/bridge-rs/` | **无端侧文件入口** | **仅透传快照（离线导出不经过 Bridge）** | 明确边界：歌单 JSON 导入导出为纯离线端侧能力，不经由 Bridge 传输 |

---

## 五、自建歌单自选封面协议与各端覆盖（事项 #149）

1. **可选字段与向后兼容**：
   - 在 `playlist` 对象中增加可选字段 `coverImage: { mimeType, width, height, dataBase64 }`（允许的 `mimeType`：`image/jpeg`、`image/png`、`image/webp`）。
   - 缺少 `coverImage` 的旧 v1 / 旧版 WPF / Web / Android JSON 文件完全兼容，按原默认封面规则渲染。
2. **尺寸、体积、总量与隐私约束**：
   - 端侧选图后统一**解码原始像素 -> 1:1 居中裁剪 -> 缩放到 <= 512×512 -> 重编码为干净 JPEG（<= 128 KiB）**，彻底剥离 EXIF / GPS / XMP / ICC / PNG `tEXt` 元数据；**绝不存储或导出本机图片路径**。
   - 导入与导出均强制校验：单图 `1 <= width, height <= 512`、解码后字节数 **<= 128 KiB**、Base64 严格合法且魔数与真实像素宽高必须与声明完全一致；**合并前执行限资源完整图像解码（含 PNG CRC/zlib 完整扫描行、baseline JPEG Huffman MCU 熵流解码与平台原生像素解码），严格 fail-closed（解码器缺失、返回 `null` 或解码失败一律明确拒绝，不得回退接受仅结构通过的 JPEG/WebP），并严格拒绝含 EXIF/GPS/XMP/IPTC/tEXt/iCCP/APP2 `ICC_PROFILE` 等隐私或色彩配置元数据的图片**；单份 JSON 内所有内嵌封面解码总量 **<= 4 MiB**；额外字段（如夹带 `localPath`）或损坏/截断/超限封面一律**整批明确拒绝并保留原库，绝不静默丢图**。
   - **默认不上传服务器**：自选封面仅随本地持久化与离线歌单 JSON 迁移；Web 端推送 Bridge `/api/sync` 时默认剥离 `coverImage`，其他端 `/api/sync` 仅同步「我喜欢」曲目，均不上传自选封面。
   - 取消选图或选择坏图/非图片时提示错误并**完整保留原封面**；移除封面后立即恢复默认封面并离线持久化。
3. **各端实现覆盖**：
   - **Web / PWA**：`LibraryPage`（新建时选图、1:1 预览、更换、移除）+ `DetailPage`（编辑时自选/更换/恢复默认封面），同步 `NavigationShell` / `LibraryPage` / `DetailPage` / `HomePage` / `CoverFlowPage`，离线 `localStorage` 持久化，`/api/sync` 默认剥离。
   - **Windows NativeLab（Rust）**：`panel.rs` 新建歌单浮层（1:1 预览、自选/更换/移除）+ `pages/library.rs` 详情头（自选/更换/移除）+ WIC 解码重编码（`playlist_cover.rs`），同步侧栏、集合页大卡/小卡、详情头，`session.json` 原子落盘离线持久化。
   - **Windows WPF（C#）**：`SidebarView` 内联新建栏（1:1 预览、自选/更换/移除）+ `LibraryPageView` 详情头（自选/更换/移除）+ WIC 解码重编码（`PlaylistCoverService.cs`），同步侧栏、首页、集合页、详情页、3D 封面流，`playlists.json` 原子落盘离线持久化。
   - **Android 手机端（`:shared` + `:app`）**：`PlaylistEditor` 新建/编辑弹窗与歌单详情头支持 SAF 选图、1:1 方形预览、更换与移除恢复默认；`PlaylistCoverCodec` 解码重编码去元数据；`PlaylistStore` 缓存暂存草稿封面支持 Activity 重建保活与 `playlists.json` 原子离线持久化。
   - **Linux（Python）**：`core/playlist_cover.py` 与 `core/playlist_exchange.py` 完成协议层编解码、魔数/尺寸/总量校验与跨端往返支持（暂无 GTK4 自建歌单管理 UI）。
   - **Wear OS / 小程序 / 快应用 / 鸿蒙元服务**：无本地自建歌单编辑入口，不新增选图 UI，保持既有共享模型与 `/api/sync` 边界。
