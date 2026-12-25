# Coda-Omni `bridge-rs` 跨平台细粒度 API 契约

本规范定义 `server/bridge-rs` 面向 **Windows（NativeLab）、Android、Apple（iOS / iPadOS / macOS）、Linux、Web 与小程序** 全客户端统一暴露的细粒度 HTTP 契约，避免各原生客户端重复编写平台特判逻辑。

## 架构职责边界

| 层级 | 职责 | 严禁越界行为 |
| --- | --- | --- |
| **外部音源插件** (`.codaplugin` / `.qplug` / LX) | 原生上游鉴权、请求签名、原始列表/详情/音轨拉取、声明平台能力与音质 Profile | 不承担跨平台聚合排序、客户端缩略图策略或跨端错误码翻译 |
| **`bridge-rs` 网关** (`server/bridge-rs`) | 跨平台字段归一化、安全 CDN 缩略图重写与缓存代理、详情 `meta` 补齐、统一评论与计数契约、结构化不可播原因、全量排序与单调分页、会话代次隔离 | 严禁内置任何商业平台业务代码或破解付费 DRM |
| **各端原生客户端** (`clients/*`、`apple/`、`miniapps/`) | 纯原生 UI / 音频引擎消费本契约 JSON，按控件 DIP 尺寸选择合适的 `?size=` 档位，本地持久化与渲染 | 严禁按平台 ID 硬编码 CDN 拼接或错误文案特判 |

`/api/health` 提供能力探测标志：`"imageResize": true`、`"trackComments": true`、`"sortedFavorites": true`、`"strictSourcePlayback": true`、`"strictSourceDetail": true`。

---

## 1. 统一封面与缩略图代理：`GET /api/proxy/image`

### 请求参数

| 参数 | 必填 | 说明 |
| --- | --- | --- |
| `url` | 与 `ticket` 二选一 | 目标外部图片地址（允许 `http://`、`https://`、协议相对 `//` 及 `{size}` / `{w}` / `{h}` 占位符） |
| `size` | 否 | 目标边长像素，自动钳位至 **`64..=1200`**。省略时保持原图（仅展开 `{size}`→`400`、`{w}/{h}`→`600`） |
| `referer` | 否 | 合法外部防盗链 Referer |
| `ticket` | 与 `url` 二选一 | 内部代理票据（带自定义上游请求头） |

### 安全 CDN 重写规则与防破图保障

1. **签名 URL 保护**：若 URL 查询参数包含 `sign` / `sig` / `signature` / `token` / `auth_key` / `auth` / `expires` / `expire` / `wssecret` / `wstime` / `hdntl` / `policy` / `key-pair-id` / `x-oss-signature` / `q-signature` / `x-amz-signature` / `vkey` 等鉴权字段，绝不修改路径或查询串，直接透传原地址。
2. **已知 CDN 安全重写（无签名时）**：
   - `*.music.126.net`：设置或替换 `?param={size}y{size}`。
   - `*.kugou.com` / `*.kgimg.com` 及 `/stdmusic/{n}/`、`/softhead/{n}/`：重写至安全尺寸档（`<=150 → 150`，`<=240 → 240`，`>240 → 400`）。
   - `*.mzstatic.com`：替换末尾 `/{w}x{h}{suffix}.{ext}` 为 `/{size}x{size}{suffix}.{ext}`。
   - `*.gtimg.cn` / `y.qq.com`：替换 `T002R{n}x{n}M000` / `T001R{n}x{n}M000` 至安全档（`<=150 → 150`，`<=300 → 300`，`<=500 → 500`，`>500 → 800`）。
   - `*.hdslb.com/bfs/...`（无查询参数）：附加或替换 `@{size}w_{size}h_1c.{ext}`。
   - **未知 CDN**：原样透传。
3. **404 自动回退**：若重写后的缩略图地址上游返回 `400` / `404`，自动透明回退抓取原始 `url`，确保零破图。
4. **缓存隔离**：内存并发合并缓存键包含 `(rewritten_url, referer, clamped_size)`，不同尺寸互不污染；客户端磁盘缓存（如 `artwork-cache`）亦应按尺寸隔离，并允许小图复用已就绪的大图。

---

## 2. 标准化分页详情 `meta`：`POST /api/detail/page`

### 请求体

```json
{
  "sourceId": "string",
  "kind": "playlist | artist_songs | artist_albums | album",
  "id": "string",
  "name": "optional string",
  "artist": "optional string",
  "offset": 0,
  "limit": 50,
  "refresh": false
}
```

### 响应契约（HTTP 200）

```json
{
  "sourceId": "netease",
  "kind": "artist_songs",
  "id": "6452",
  "items": [ /* 已补齐 sourceId/sourceName 且归一化 coverUrl 的曲目或专辑 */ ],
  "total": 120,
  "offset": 0,
  "limit": 50,
  "nextOffset": 50,
  "hasMore": true,
  "meta": {
    "name": "歌手/专辑/歌单名",
    "coverUrl": "https://... 或 /api/proxy/image?url=...&referer=...",
    "description": "统一简介文本",
    "bio": "与 description 同步的简介别名",
    "trackCount": 120,
    "total": 120
  }
}
```

### 统一归一化规则

- 自动从顶层及嵌套 `meta` / `artist` / `playlist` / `album` / `info` 对象抽取封面（兼容 `avatarUrl` / `coverUrl` / `coverImgUrl` / `artworkUrl` / `artwork.url` / `picUrl` / `imgUrl` / `pic` / `logo` / `face` / `sizable_avatar` / `sizable_cover`）与简介（`briefDesc` / `description` / `bio` / `intro` / `desc` / `summary` / `profile`）。
- 协议相对路径 `//` 统一补全为 `https://`，`{size}` 展开为 `400`，`{w}` / `{h}` 展开为 `600`；存在 `coverReferer` / `avatarReferer` 时自动包裹为 `/api/proxy/image?url=...&referer=...`。
- `artist_songs` / `artist_albums` 首页若缺失 `coverUrl` 或 `description`，自动在 2.5s 预算内调用同源 `getArtistDetail` 补齐；`album` / `playlist` 无独立封面时回退至首曲封面。
- 严格单源路由，绝不静默跨平台替代。

---

## 3. 标准化单曲评论与轻量评论总数：`GET /api/tracks/{source}/{id}/comments`

同时兼容历史 `POST /api/comments`（新增可选 `"countOnly": true` 与响应 `"supported"` 字段）。

### 请求参数（`GET /api/tracks/{source}/{id}/comments`）

| 参数 | 默认值 | 说明 |
| --- | --- | --- |
| `limit` | `20` | 单页条数，钳位 `0..=100`；轻量取数可传 `limit=1` |
| `offset` | `0` | 分页偏移 |
| `sort` | `hot` | `hot`（最热）或 `latest`（最新） |
| `countOnly` | `false` | 传 `1` / `true` 时仅取评论总数：内部以 `limit=1` 查询并缓存 60s，响应返回 `items: []` |
| `title` / `artist` / `album` | 空 | 可选曲目元信息，仅在 `allowCrossSourceFallback=1` 且 `countOnly=0` 时参与跨源评论匹配 |
| `allowCrossSourceFallback` | `false` | 仅在非 `countOnly` 且显式为 `1`/`true` 时启用跨源匹配 |

### 响应契约（始终 HTTP 200，绝不因 0 评论或平台无评论接口报错）

```json
{
  "sourceId": "netease",
  "trackId": "186016",
  "items": [],
  "total": 48210,
  "hasMore": true,
  "supported": true,
  "countOnly": true
}
```

- 平台未安装、已禁用或未实现 `coda.comments@1` / `comments@1`：`200 OK`，`{ "items": [], "total": 0, "hasMore": false, "supported": false, "countOnly": ... }`。
- 平台支持评论但该曲 0 评论或上游瞬时失败：`200 OK`，`{ "items": [], "total": 0, "hasMore": false, "supported": true, "countOnly": ... }`。
- 评论条目内用户头像自动完成 `//` / `{size}` 归一化及防盗链代理改写。

---

## 4. 标准化音频解析与不可播结构化契约：`POST /api/playback/resolve`

### 请求体

```json
{
  "song": { "sourceId": "qq", "id": "001...", "title": "...", "durationMs": 240000 },
  "quality": "lossless",
  "allowCrossSourceFallback": false,
  "allowQualityDowngrade": true,
  "preferHighestAvailable": true
}
```

### 响应状态码与 Schema

| HTTP 状态码 | `status` | 含义与字段 |
| --- | --- | --- |
| `200 OK` | `"playable"` | 可完整播放；包含 `audio`（含 `proxiedUrl` 票据地址）、`sourceId`、`sourceName`、`availableQualities` |
| `200 OK` | `"trial_only"` | 仅返回试听片段；除 `audio` 外附带 `"reason": "trial_only"` 与 `"message"` |
| `404 Not Found` | `"unavailable"` | 曲目不可播；保证返回统一结构化 JSON（即使开启跨源回退仍无果，亦保留原平台准确 `reason`） |
| `409 Conflict` | — | 账号授权代次在解析期间变更，返回 `{"error": "..."}`，客户端应重新解析 |

### `404` 不可播 JSON Schema

```json
{
  "status": "unavailable",
  "reason": "vip_required",
  "error": "QQ 音乐 该曲目需要平台会员或购买数字专辑，暂无法播放",
  "message": "QQ 音乐 该曲目需要平台会员或购买数字专辑，暂无法播放",
  "sourceId": "qq",
  "sourceName": "QQ 音乐",
  "availableQualities": []
}
```

### 规范 `reason` 枚举

- `vip_required`：会员、数字专辑或付费限制
- `copyright_restricted`：版权受限或已下架
- `region_locked`：地区 / 海外版权限制
- `drm_protected`：FairPlay / Widevine 等平台 DRM 加密保护
- `login_required`：需要登录平台账号
- `quality_unsupported`：当前曲目不支持显式请求的音质档位
- `network_error`：上游请求超时或网络异常
- `source_not_installed`：对应音源插件未安装或未启用
- `unavailable`：上游空流、失效 404/410 或其他不可播状态

---

## 5. 跨平台「我喜欢的音乐」排序与单调分页契约

- **跨平台聚合**：`GET /api/favorites/liked-songs?sort=...&offset=0&limit=50&refresh=false&sources=a,b`
- **单平台分页**：`GET /api/sources/{id}/liked-songs?sort=...&offset=0&limit=50&refresh=false`

### `sort` 参数枚举（大小写与下划线别名兼容）

| 值 | 别名 | 排序与平局打破规则 |
| --- | --- | --- |
| `addedDesc`（默认） | — | 有 `likedAt` 按收藏时间降序；无 `likedAt` 排在有时间戳之后，按各平台内部序位跨平台交错；同键按 `group_order → sourceId → orig_pos → trackId` 打破平局 |
| `addedAsc` | `added_asc` | 有 `likedAt` 升序在前；无 `likedAt` 置后且各平台按逆序位交错 |
| `titleAsc` | `title_asc` | 全局按归一化歌名升序，平局依次按 `artist → group_order → sourceId → orig_pos` |
| `artistAsc` | `artist_asc` | 全局按归一化歌手名升序，平局依次按 `title → group_order → sourceId → orig_pos` |
| `platform` | `platformDefault` / `platform_default` | 严格按平台顺序分组，保留各平台原生顺序 |

### 边界一致性保障

- **时间戳归一化**：支持 Unix 毫秒（12–13 位）、Unix 秒（9–10 位）、数字字符串及 ISO-8601（含时区偏移与小数秒），统一写入 `likedAt`（Unix 毫秒）；`0`、非法日期及专辑发行时间不误判为收藏时间。
- **文本归一化与空值**：折叠全角 ASCII（`Ａ`→`a`）与全角空格（`\u3000`），Unicode 小写化；空标题、空歌手与 `"未知歌手"` / `"Unknown"` 统一排在有值项之后，不污染字母区或 CJK 区。
- **单调分页**：全量列表按会话代次在内存缓存 180s 后一次性排好序再按 `[offset, offset + limit)` 切片，保证多页拼接零重复、零漏项、零逆序插入；`sources` 参数自动去重并保留指定顺序，`offset >= total` 返回空数组。
