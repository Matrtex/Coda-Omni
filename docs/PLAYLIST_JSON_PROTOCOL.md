# Coda-Omni 全端统一歌单 JSON 协议与适配边界（v1）

本协议定义 Coda-Omni 所有客户端之间离线交换自建歌单的统一版本化 JSON 契约，覆盖事项 #87（Issue #55）与事项 #121。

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

- **歌单对象**：`id`（稳定唯一标识）、`title`（1–100 字符、无控制字符）、`description`（可选）、`coverUrl`（仅允许纯净 `http://` 或 `https://`）、`createdAt` / `updatedAt`（Unix 毫秒时间戳）、`songs`（有序曲目引用数组）。
- **曲目引用对象**：`id` + `sourceId` + `title` 必填；`artists` / `artistText`、`album` / `albumName`、`durationMs`、`coverUrl`、`kind`（`song | cloud | local`）、`data`（仅允许非敏感目录检索扩展字段）可选。

---

## 二、旧格式兼容矩阵

所有支持导入的客户端必须无损兼容以下历史格式，导入后再导出统一升级为 `v1` 信封：

| 来源格式 | 结构特征 | 兼容策略 |
| --- | --- | --- |
| 统一协议 v1 | `schema: "coda-omni.playlist-exchange"`, `schemaVersion: 1`, `kind: "playlist" \| "playlists"`, `playlists: [...]`（亦容错 `playlist: {...}`） | 校验 `schemaVersion === 1`；不识别的 `schema` 或更高版本直接拒绝 |
| 旧版 Windows WPF `playlists.json` | 顶层数组，PascalCase 字段（`Id` / `Name` / `IsCloud` / `Songs` / `SourceId` / `ArtistText` / `AlbumName` / `LocalPath`） | 跳过 `IsCloud: true` 云端只读条目；数值型 `Id` 转字符串；剥离 `LocalPath` / `LocalLrcPath` |
| 旧版 Web `localPlaylists` / `SyncSnapshot` | `{ "localPlaylists": [...] }` 或 `{ "version": 1, "playlists": [...] }` | 提取本地歌单数组，兼容 `artists` 为字符串或数组、`album` 为字符串或对象 |
| 旧版 Android 无信封数组 | 顶层数组 `[ { id, title/name, isCloud, songs/tracks } ]` | 跳过 `isCloud: true`，剥离外部文件里的 `localUri` |
| 单歌单对象 / 单曲对象 / 曲目数组 | `{ title, songs }` 或 `{ id, sourceId, title }` 或 `[{ id, sourceId, title }]` | 单个歌单直接解析；纯歌曲对象或数组自动归入「导入的歌曲」 |

---

## 三、混合来源顺序、去重、冲突合并与坏文件保护

1. **曲目身份与混合来源顺序**：
   - 曲目唯一键 `songKey` 定义为：`kind === "cloud"` 时为 `${sourceId}:cloud:${id}`，其余为 `${sourceId}:${id}`。
   - 来自不同 `sourceId` 的同 `id` 曲目视为不同曲目并**严格保留原有混排顺序**；相同 `songKey` 在歌单内按首次出现位置去重。
2. **冲突合并与幂等性**：
   - 导入合并按歌单顺序执行：优先按非空 `id` 精确匹配已有歌单；未命中时回退按忽略大小写的 `title` 匹配。
   - 命中冲突时**保留本地已有 `id`、`title` 与曲目顺序**，仅将导入歌单中尚未出现的曲目按原序去重追加到末尾；仅当本地 `description` / `coverUrl` 为空且导入值合法时补充。
   - 同一文件内出现重复歌单时按同一规则折叠；对同一份 JSON 重复导入必须幂等（二次导入不产生任何变更）。
3. **坏文件原子保护**：
   - 外部文件严格限制体积上限 **16 MiB**、UTF-8 编码（允许去除前导 BOM）、JSON 嵌套深度 **<= 64**、禁止根对象后尾随垃圾字符。
   - 整份文件采用**原子校验**：只要任意歌单或曲目缺少必填标识/标题或类型非法，整体拒绝导入，不部分写入、不污染现有歌单与持久化文件。
4. **安全与隐私边界（无凭据、无音频、无本机私有路径）**：
   - 导出文件严格白名单输出，绝不包含 Cookie、Authorization、Bearer、Access/Refresh Token、Proxy 凭据、Bridge 代理票据（`ticket=`）、请求头、原始音频二进制/Base64、音频直链（`url` / `audioUrl` / `streamUrl` / `proxiedUrl`）或本机文件系统路径（`localPath` / `localUri` / `localLrcPath`）。
   - 导入外部文件时，对 `coverUrl` 仅保留无凭据参数的 `http://` / `https://` 地址，对 `data` 递归剔除上述敏感键与载荷，外部 `localPath` / `localUri` 一律忽略（仅端内私有持久化存储可保留本机路径引用）。

---

## 四、全端与全部入口盘点及适配边界

| 端 / 模块 | 源码位置 | 歌单管理能力 | 统一 JSON 支持 | 共享协议与适配边界说明 |
| --- | --- | --- | --- | --- |
| **共享核心 (`@coda-omni/core`)** | `core/src/models/playlist-exchange.ts` | 协议基准实现 | 单歌单导出、全部导出、解码、合并、校验 | 全端单一事实基准（Schema v1 + 共用样例 + 跨端往返基准） |
| **Windows 原生桌面（NativeLab / Rust）** | `clients/windows/NativeLab/` | 完整支持（新建/重命名/删除/加曲/删曲/上下移排序/播放） | **单个导出 + 全部导出 + 导入**（原生文件对话框 + 离线 JSON 持久化兼容） | 事项 #121 主交付端；导出剥离本机路径与网络票据；本地持久化兼容旧 `session.json` 与 `playlists.json` |
| **Windows 参考端（WPF / C#）** | `clients/windows/CodaOmni.Windows/` | 支持本地自建歌单与播放 | **单个导出 + 全部导出 + 导入**（`PlaylistExchangeService.cs` + `LibraryPageView` 入口） | 对齐统一 v1 协议并兼容旧 WPF `playlists.json`，纳入 `CodaOmni.Windows.Tests` 回归 |
| **Android 手机端（`:shared` + `:app`）** | `clients/android/shared/` & `clients/android/app/` | 完整支持（新建/重命名/删除/拖拽排序/加曲/删曲/播放） | **单个导出 + 全部导出 + 导入**（系统 SAF 文件选择器 + `AtomicFile` 私有持久化） | 事项 #87 升级为统一 v1 信封，保留旧数组/WPF/Web 导入兼容与私有 `localUri` 隔离 |
| **Web / PWA 端** | `clients/web/` | 完整支持（新建/重命名/删除/排序/加曲/删曲/播放） | **单个导出 + 全部导出 + 导入**（`LibraryPage` 批量导入导出 + `DetailPage` 单歌单导出/重命名/排序） | 直接复用 `@coda-omni/core` 编解码与合并引擎；`SettingsPage` 全量快照同步继续独立运作 |
| **Linux 原生桌面（GTK4 / Python）** | `clients/linux/` | 当前仅含推荐/搜索/我喜欢/本地音频/听歌报告，**暂未提供自建歌单管理 UI** | **共享协议模块已对齐**（`core/playlist_exchange.py` 完整支持单/全量编解码、合并与坏文件保护） | 明确边界：后续 Linux 新增本地歌单页时直接接入 `core/playlist_exchange.py`，当前 UI 仅消费我喜欢与 Bridge 快照 |
| **Wear OS 手表端（`:wear`）** | `clients/android/wear/` | 腕表精简播控与微歌词，**无歌单管理与系统文件选择器 UI** | 共享 `:shared` 模块（`LocalPlaylist` / `PlaylistJson`） | 明确边界：腕表端不承担歌单编辑和文件交换，由手机端（`:app`）或桌面端管理歌单并通过同步/队列协同 |
| **微信小程序（及派生支付宝/抖音端）** | `miniapps/wechat/`（派生 `alipay/`、`douyin/`） | 当前仅含推荐/搜索/播放/我喜欢/历史/听歌报告，**无本地歌单 CRUD UI** | 共享 `Song` 引用与 Bridge `/api/sync` 边界 | 明确边界：小程序受沙盒文件系统限制且当前无自建歌单管理页，仅经 Bridge 快照同步我喜欢/历史，不携带凭据或音频 |
| **安卓快应用（QuickApp）** | `miniapps/quickapp/` | 轻应用播控与我喜欢/历史，**无自建歌单管理 UI** | 共享 `Song` 引用与 Bridge `/api/sync` 边界 | 明确边界：同小程序轻客户端边界，歌单文件交换由完整原生端负责 |
| **鸿蒙元服务（HarmonyOS Atomic）** | `miniapps/harmonyos-atomic/` | 元服务播控 + 2×4 卡片 + 我喜欢/报告，**无自建歌单管理 UI** | 共享 `Song` 引用与 Bridge `/api/sync` 边界 | 明确边界：元服务与桌面卡片专注轻量播放与快照拉取，不承担歌单文件管理 |
| **Bridge 网关（Node / Rust）** | `server/bridge/` & `server/bridge-rs/` | 仅提供 `/api/sync` 全量快照存储与插件代理 | 透传 `SyncSnapshot.playlists`（无凭据、无音频约束一致） | 明确边界：歌单 JSON 导入导出为**纯离线端侧能力**，不经由 Bridge 传输，也不依赖 Bridge 在线 |
