# Coda-Omni `bridge-rs` 全量跨平台 HTTP API 契约

本规范完整覆盖 `server/bridge-rs/src/http/mod.rs` 注册的 **57 个独立路径、63 个 HTTP 端点**，面向 **Windows（NativeLab）、Android、Linux、Web 与小程序** 全客户端统一定义请求、响应、缓存、鉴权与安全边界。

## 架构职责边界

| 层级 | 职责 | 严禁越界行为 |
| --- | --- | --- |
| **外部音源插件** (`.codaplugin` / `.qplug` / LX) | 原生上游鉴权、请求签名、原始列表/详情/音轨拉取、声明平台能力与音质 Profile | 不承担跨平台聚合排序、客户端缩略图策略或跨端错误码翻译 |
| **`bridge-rs` 网关** (`server/bridge-rs`) | 跨平台字段归一化、安全 CDN 缩略图重写与缓存代理、详情 `meta` 补齐、统一评论与计数契约、结构化不可播原因、全量排序与单调分页、会话代次隔离、SSRF 与 CORS/令牌安全防护 | 严禁内置任何商业平台业务代码或破解付费 DRM |
| **各端原生客户端** (`clients/*`、`miniapps/`) | 纯原生 UI / 音频引擎消费本契约 JSON，按控件 DIP 尺寸选择合适的 `?size=` 档位，本地持久化与渲染 | 严禁按平台 ID 硬编码 CDN 拼接或错误文案特判 |

---

## 0. 全局协议、安全模式与公共约定

### 0.1 运行模式与鉴权/CORS 边界

| 模式 | 触发方式 | 鉴权要求 | CORS / Origin 策略 |
| --- | --- | --- | --- |
| **桌面严格模式** | 启动前设置 `CODA_DESKTOP_SESSION`（64 位小写十六进制；进程读取后立即从环境变量清除），且仅允许绑定 `127.0.0.1` | 全端点须携带 `X-Coda-Session`；唯一例外为持有有效 32 位十六进制票据的 `GET/HEAD /api/proxy/audio?ticket=<32hex>` | 拒绝任何 `Origin` 请求头与非 `127.0.0.1` 的 `Host` 头；绝不输出任何 `Access-Control-Allow-*` 头 |
| **独立/远程服务模式** | 未设置 `CODA_DESKTOP_SESSION`；若绑定非回环地址（非 `127.0.0.1` / `localhost` / `::1`），**必须**配置 `CODA_BRIDGE_TOKEN`（长度 >= 16）否则拒绝启动 | 配置 `CODA_BRIDGE_TOKEN` 后，除 `OPTIONS` 预检与有效 `GET/HEAD /api/proxy/audio?ticket=<32hex>` 外，须携带 `Authorization: Bearer <token>` 或 `X-Coda-Session: <token>`；未配置令牌的本机回环模式强制校验 `Host` 请求头存在且为 `localhost` / `127.0.0.1` / `[::1]`（含可选端口），缺失或非法 `Host` 一律返回 `403 Forbidden` 以防 DNS Rebinding | 严禁通配 `*`；仅放行回环来源（`http(s)://localhost[:port]`、`127.0.0.1`、`[::1]`）、原生应用协议（`codaomni://`、`capacitor://`、`app://`）及 `CODA_CORS_ORIGINS` 显式白名单，并精确回显 `Origin` + `Vary: Origin`；未授权第三方网页 `Origin` 直接返回 `403 Forbidden` |

### 0.2 全局安全与通用约定

1. **SSRF 统一防护**：`GET /api/proxy/image`、`GET /api/proxy/audio`、`POST /api/playback/resolve`（音频流探测）、`POST /api/plugins/install-url` 与 `GET /api/plugin-repos/fetch` 统一校验安全外部地址，严格拦截非 `http/https`、IPv4 环回/私网/链路本地/CGNAT（`100.64.0.0/10`）/`0.0.0.0/8`/多播/保留段、IPv6 环回/未指定/链路本地（`fe80::/10`）/ULA（`fc00::/7`）/IPv4 映射地址（`[::ffff:127.0.0.1]`）以及 `localhost` / `*.localhost` / `*.local` / `*.internal`，同时不误杀以 `fc`/`fd` 开头的合法公网域名；底层 HTTP 客户端同时启用 DNS 解析后置 IP 校验（阻断公网域名指向内网/回环与 DNS Rebinding，放行显式代理主机）与逐跳重定向校验策略，阻断 3xx 跳转至内网/元数据地址。
2. **本地目录安装开关**：`POST /api/plugins/install-dir` 默认返回 `403 Forbidden`，仅在显式设置 `CODA_ALLOW_DEV_INSTALL_DIR=1` 时开放。
3. **布尔查询参数归一化**：`refresh`、`summary`、`countOnly`、`allowCrossSourceFallback` 统一接受 `1`/`0`、`true`/`false`、`yes`/`no`、`on`/`off`（大小写不敏感）。
4. **会话代次隔离（`409 Conflict`）**：所有携带账号态的媒体/喜爱/详情/播放接口在请求前快照 `Scope`；若请求在途发生登录/切号/登出/插件变更，拒绝写入缓存并返回 `409 Conflict`（`{"error": "..."}`）。
5. **通用错误信封**：非 `2xx` 错误统一返回 JSON，包含 `"error"`（人类可读说明）；结构化接口（如 `POST /api/playback/resolve`、`GET /api/proxy/*`）额外返回机器可读 `"code"` / `"reason"` 与 `"message"`。请求体大小上限为 `25 MiB`。

---

## 1. 健康探测与引导发现（5 端点）

| Method | Path | 参数（Query / Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` | `/api/health` | 无 | `200` 完整 28 字段健康与能力探测 JSON：`ok`、`name`、`engine`（`"rust-quickjs"`）、`version`、特性标志（`pluginOnlyMode`、`pluginHubV1`、`alwaysProxyAudio`、`catalogDetail`、`recommendShelves`、`recommendStream`、`commentTotals`、`hotSearch`、`networkProxy`、`nativeAuthV2`、`playlistGrouping`、`strictSourcePlayback`、`pagedLibrary`、`sortedFavorites`、`strictSourceDetail`、`platformProfiles`、`imageResize`、`trackComments`、`cloudFavoriteWrite`）、运行计数（`builtinPlatformCount: 0`、`pluginCount`、`residentPluginCount`、`sourceCount`、`lxSourceCount`） |
| `GET` | `/api/bootstrap` | Query: `refresh?: bool` | `200` `{ configured, stale, discoveryMode, discoveryTopic, repoUrl, catalogName, disclaimerAccepted, connectedCount, availablePlatforms[], pluginUpdateStatus, error? }`（离线时尽量回退缓存并标记 `stale: true`；在线刷新发现已安装插件存在更高版本或低于 `minVersion` 时自动派发去重后台强制更新） |
| `POST` | `/api/bootstrap/config` | Body: `{ repoUrl?: string, reset?: bool }` | `200` 更新后的目录结构；`400` URL/深链非法；`502` 拉取目录失败；`500` 写盘失败 |
| `POST` | `/api/bootstrap/disclaimer` | Body: `{ accepted?: bool=true }` | `200` `{ ok, disclaimerAccepted }`；`500` 写盘失败 |
| `POST` | `/api/bootstrap/connect` | Body: `{ ids: string[], repoUrl?, force?, acceptDisclaimer? }` | `200` `{ ok, stale, installed[], failed[], connectedCount }`；`502` 拉目录失败 |

---

## 2. 音源、资料库与跨平台「我喜欢的音乐」（7 端点）

| Method | Path | 参数（Path / Query / Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` | `/api/sources` | 无 | `200` `{ sources: ActiveSourceSummary[] }`（按 `order` 排序的启用态音源） |
| `PATCH` | `/api/platforms/{id}/toggle` | Path: `id`；Body: `{ enabled: bool }` | `200` `{ ok, id, pluginId, enabled }`；`404` 未找到；`400` 切换失败 |
| `POST` | `/api/sources/{id}/invoke` | Path: `id`；Body: `{ capability, method, args?: Value[] }` | `200` `{ result }`；`400` 调用失败 |
| `GET` | `/api/sources/{id}/library` | Path: `id`；Query: `summary?: bool=false` | `200` `summary=true` 返 `{ sourceId, playlists, playlistGroups }`；否则返完整资料库（含 `likedSongs`/`albums`/`artists`/`recentSongs`）；`404` 源未启用；`409` 切号；`502` 拉取失败 |
| `GET` | `/api/sources/{id}/liked-songs` | Path: `id`；Query: `offset?=0`, `limit?=50(1..=200)`, `refresh?: bool`, `sort?` | `200` 分页曲目（带 `sort` 时全量内存排序并含 `sort`/`sorted: true`；原生首页空列表不写 180s 缓存）；`404`/`409`/`502` |
| `GET` | `/api/favorites/liked-songs` | Query: `offset?=0`, `limit?=50(1..=200)`, `refresh?: bool`, `sort?="addedDesc"`, `sources?` | `200` `{ items, total, offset, limit, nextOffset, hasMore, sort, sorted: true, sources[], failedSources[] }`；`409` 任一源在途切号/登出；`502` 全部失败 |
| `POST` | `/api/library/like` | Body: `{ sourceId?, song: Value, liked: bool }` | `200` 成功返 `{ ok: true, liked, supported: true }` 并立即清除对应音源 `liked:` 与 `fav_sorted:` 缓存；未登录或插件未实现 `library@1.setLiked` 返 `{ ok: false, supported: false, message, reason? }`；插件显式拒绝返 `{ ok: false, supported: true, liked, message }`；`400` 缺 `sourceId`；`409` 切号 |

### 2.1 喜欢列表排序与单调分页细则

- **`sort` 枚举（大小写不敏感，兼容驼峰与下划线别名）**：
  - `addedDesc`（默认）：有 `likedAt` 按收藏时间降序；无 `likedAt` 置后按各平台序位跨平台交错；平局依次按 `group_order → sourceId → orig_pos → trackId`。
  - `addedAsc` / `added_asc`：有 `likedAt` 升序在前；无 `likedAt` 置后逆序交错。
  - `titleAsc` / `title_asc`：全局归一化歌名升序，空值置末位。
  - `artistAsc` / `artist_asc`：全局归一化歌手名升序，空值及 `"未知歌手"` / `"Unknown"` 置末位。
  - `platform` / `platformDefault` / `platform_default`：严格按平台顺序分组并保留平台原生顺序。
- **时间戳与文本归一化**：支持 Unix 毫秒（12–13 位）、Unix 秒（9–10 位）、数字字符串与 ISO-8601，统一写入 `likedAt`（Unix 毫秒）；全角 ASCII 与全角空格折叠并 Unicode 小写化。
- **会话隔离与单调分页**：跨平台与单平台排序缓存均绑定聚合 `Scope`（TTL `180s`），任一参与平台登录态变化立即撤销缓存并返回 `409 Conflict`；`sources` 自动去重并保留指定顺序。

---

## 3. 搜索、推荐与标准化详情（7 端点）

| Method | Path | 参数（Query / Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` | `/api/search/hot` | Query: `sourceId?="aggregate"` | `200` `{ sourceId, keywords[] }`（最多 24 条，180s 作用域缓存）；`409` 切号 |
| `POST` | `/api/aggregate/search` | Body: `{ keyword, type?="songs"\|"albums"\|"artists"\|"playlists", sourceIds?: string[], limit?=20(1..=100), offset?=0 }` | `200` `{ results: [{ sourceId, sourceName, items[], total, hasMore, error? }] }`（空 `keyword` 立即返回空结果；独立单源缓存键 `search_src:`，120s TTL，不受流式缓存覆盖） |
| `POST` | `/api/aggregate/search/stream` | Body: `{ keyword, sourceIds?: string[], songLimit?=25(1..=30), artistLimit?=14(1..=20), albumLimit?=15(1..=25), offset?=0 }` | `200` `application/x-ndjson`（`Cache-Control: no-cache`），每行 `{ sourceId, sourceName, order, songs[], artists[], albums[], cached, elapsedMs }`；使用独立缓存前缀 `search_stream_src:`；客户端断连时立即中止所有在途后台插件任务 |
| `GET` | `/api/recommend` | Query: `pluginId?: string` | `200` `{ tracks[], playlists[], albums[] }`（10s 总预算并发聚合） |
| `GET` | `/api/recommend/stream` | Query: `pluginId?: string` | `200` `application/x-ndjson`（`Cache-Control: no-store`），每行 `{ sourceId, failed, tracks[], playlists[], albums[] }` |
| `POST` | `/api/detail` | Body: `{ sourceId, kind: "playlist"\|"album"\|"artist", id, name?, artist?, allowCrossSourceFallback? }` | `200` `{ detail: Value \| null }`；`400` 未知 `kind`；`409` 切号 |
| `POST` | `/api/detail/page` | Body: `{ sourceId, kind: "playlist"\|"artist_songs"\|"artist_albums"\|"album", id, name?, artist?, offset?=0, limit?=50/30(1..=200), refresh?=false }` | `200` `{ sourceId, kind, id, items[], total, offset, limit, nextOffset, hasMore, meta: { name, coverUrl, description, bio, trackCount, total } }`；`400`/`404`/`409`/`502`/`504` |

### 3.1 `POST /api/detail/page` 归一化细则

- `artist_albums` 默认 `limit=30`，其余默认 `limit=50`，统一钳位至 `1..=200`；缓存 `300s`（`playlist` 带登录 `epoch`）。
- 自动从顶层及嵌套 `meta` / `artist` / `playlist` / `album` / `info` 抽取封面（兼容 `avatarUrl` / `coverUrl` / `coverImgUrl` / `artworkUrl` / `artwork.url` / `picUrl` / `imgUrl` / `img` / `avatar` / `pic` / `logo` / `face` / `sizable_avatar` / `sizable_cover`）与简介（`briefDesc` / `description` / `bio` / `intro` / `desc` / `summary` / `profile`）。
- 协议相对 `//` 补全为 `https://`，`{size}` 展开为 `400`，`{w}`/`{h}` 展开为 `600`；含 `coverReferer` / `avatarReferer` 时包裹为 `/api/proxy/image?url=...&referer=...`。严格单源路由，不静默跨平台替代。
- **可选曲目热度 `popularity` 透传**：在 `/api/detail/page`（`artist_songs` / `album` / `playlist`）、`/api/detail`、`/api/aggregate/search`、`/api/aggregate/search/stream` 及 `/api/sources/{id}/library` / `/api/sources/{id}/liked-songs` 中，若插件返回了 `0..=100` 范围内的数值型 `popularity`，网关原样归一为整数 `u8` 透传；插件未返回时严格省略，绝不伪造。

---

## 4. 播放解析、音质、歌词、评论与媒体代理（7 端点）

### 4.1 音频解析、音质与歌词

| Method | Path | 参数（Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `POST` | `/api/playback/resolve` | `{ song, quality?, allowCrossSourceFallback?=false, allowQualityDowngrade?=true, preferHighestAvailable? }` | `200` `status: "playable" \| "trial_only"`（含 `audio.proxiedUrl`、`sourceId`、`sourceName`、`availableQualities`；试听附带 `reason: "trial_only"`）；`404` 不可播结构化 JSON；`409` 授权代次变化 |
| `POST` | `/api/playback/qualities` | `{ song }` | `200` `{ sourceId, sourceName, supportsQualitySwitch, defaultQuality?, qualities[], profile? }` |
| `POST` | `/api/lyrics/resolve` | `{ song, allowCommunityFallback?=true }` | `200` `{ lyrics: Value \| null }`（无插件歌词且 `allowCommunityFallback=true` 时回退 `lrclib.net`） |

#### `POST /api/playback/resolve` 契约细则

- **默认值对齐**：当调用方省略 `preferHighestAvailable` 时，若未指定 `quality` 则默认 `true`（自动探测用户权限内最高可用音质），若显式指定了 `quality` 则默认 `false`（按指定音质及 `allowQualityDowngrade` 阶梯解析）。
- **缓存键**：支持字符串及数值型 `song.id`，并绑定主/备源会话 `Scope`（TTL `180s`）；任一失败路径在返回 `404` 前校验 `Scope`，切号/登出优先返回 `409 Conflict`。
- **`404` 不可播结构化 JSON**：`{ "status": "unavailable", "reason": "<enum>", "error": "...", "message": "...", "sourceId": "...", "sourceName": "...", "availableQualities": [] }`。
- **规范 `reason` 枚举（10 项）**：`trial_only`（HTTP 200）、`vip_required`、`copyright_restricted`、`region_locked`、`drm_protected`、`login_required`、`quality_unsupported`、`network_error`、`source_not_installed`、`unavailable`。

### 4.2 标准化评论双端点

| Method | Path | 参数（Path / Query / Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` | `/api/tracks/{source}/{id}/comments` | Path: `source`, `id`；Query: `sort?="hot"`, `limit?=20(0..=100)`, `offset?=0`, `countOnly?: bool=false`, `title?`, `artist?`, `album?`, `allowCrossSourceFallback?: bool=false` | 始终 `200 OK`：`{ sourceId, trackId, items[], total, hasMore, supported, countOnly, matchedSourceId? }` |
| `POST` | `/api/comments` | Body: `{ song, sort?="hot", limit?=20(0..=100), offset?=0, countOnly?=false, allowCrossSourceFallback?=true }`（用于携带平台扩展 `song.data` / `extra` 字段） | 始终 `200 OK`：与 `GET` 完全一致的强类型 Schema `{ sourceId, trackId, items[], total, hasMore, supported, countOnly, matchedSourceId? }` |

- **缓存隔离与跨源规则**：评论计数缓存仅存标量记录 `(total, supported, matchedSourceId)`，缓存键为 `comment_count:{source}:{id}:{allowCross}` 且绑定会话 `Scope`（TTL `60s`），`GET` 与 `POST` 均各自拼装完整 Schema，绝不互相污染。
- **跨源匹配**：当 `allowCrossSourceFallback=true`（无论 `countOnly` 真假）且原源无评论或不支持评论时，网关并发检索已启用候选平台（单源搜索超时 `2.8s`），命中后在响应中附带 `"matchedSourceId"` 标明实际评论来源。

### 4.3 流式音频代理与统一封面缩略图代理

| Method | Path | 参数（Query / Header） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` / `HEAD` | `/api/proxy/audio` | Query: `ticket`（桌面严格模式**仅允许** `ticket=<32hex>`）；独立模式另支持 `url`、`referer`；Header: `Range` | `200` / `206` 流式透传，`Cache-Control: no-store`；上游请求强制附加 `Accept-Encoding: identity`；保留 `ETag` 与 `Last-Modified`；仅在上游存在 `Content-Length` / `Content-Range` 且未声明 `Accept-Ranges: none` 时补 `Accept-Ranges: bytes`；将 `audio/x-m4p` 归一为 `audio/mp4`；过期票据返回 `404` 结构化 JSON `{ "code": "ticket_expired", "error": "...", "message": "..." }` |
| `GET` / `HEAD` | `/api/proxy/image` | Query: `url` 与 `ticket` 二选一（同时存在时 `ticket` 优先）、`size?(64..=1200)`、`referer?` | `200` 图片内容；`HEAD` 仅向上游发 `HEAD` 不下载正文；公开图片（含 `Vary: Accept` 与 `Expires` 响应）返回 `Cache-Control: private, max-age=...`（旁路默认 `300s`），仅 `Range` / `ticket` / 私有上游返回 `no-store`；`400`/`404`/`502` |

#### `GET /api/proxy/image` 安全 CDN 重写与防破图细则

1. **客户端二次包裹防呆**：若媒体接口返回的 `coverUrl` 已是 `/api/proxy/image?url=...` 相对路径，客户端仅应追加 `&size=N`，切勿再次编码包裹为嵌套 `/api/proxy/image?url=...`。
2. **占位符展开与签名 URL 保护**：先将 `//` 补全为 `https://` 并展开 `{size}` / `{w}` / `{h}`；若查询参数包含 `sign` / `sig` / `signature` / `token` / `auth_key` / `auth` / `expires` / `expire` / `wssecret` / `wstime` / `hdntl` / `policy` / `key-pair-id` / `x-oss-signature` / `x-oss-security-token` / `q-signature` / `q-sign-time` / `x-amz-signature` / `x-amz-credential` / `x-cos-security-token` / `vkey` 等 21 项签名参数，绝不改写路径或查询串。
3. **已知 CDN 缩略图重写（无签名时）**：`*.music.126.net`（`?param={s}y{s}`）、`*.kugou.com`/`*.kgimg.com`（`/stdmusic/`、`/softhead/`、`/album/` 三路径按 `150/240/400` 档位重写）、`*.mzstatic.com`（`/{w}x{h}{suffix}.{ext}`）、`*.gtimg.cn`/`y.qq.com`（`T002R`/`T001R` 按 `150/300/500/800` 档位重写）、`*.hdslb.com/bfs/...`（无 query 时 `@{s}w_{s}h_1c.{ext}`）。
4. **404 归一化回退**：重写地址上游返回 `400`/`404` 时，先将原始 `url` 归一化为默认尺寸地址（补全 `https://`、展开 `{size}`→`400` / `{w}/{h}`→`600`）并通过 SSRF 校验后再透明回退抓取。
5. **内存并发合并缓存**：键为 `(rewritten_url, referer, clamped_size)`，上限单图 `2 MiB`、总内存 `24 MiB`、`256` 条目、最长 `600s`、最多 `16` 路并发合并；带 `ticket` / `Range` / `Cookie` / `Authorization` / `Cache-Control` 等头时自动旁路。

---

## 5. 全方式平台鉴权与扫码登录（12 端点）

| Method | Path | 参数（Path / Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` | `/api/auth/summary` | 无 | `200` `{ platforms: [{ source, auth }] }`（并发 4 路汇总全部已安装平台） |
| `GET` | `/api/sources/{id}/auth/state` | Path: `id` | `200` 平台鉴权能力与当前会话对象（含 `qrChannels`、`profile`、`membership`、`updatedAt`；若请求在途发生切号/登出竞态，返回 2 字段退化对象 `{ enabled, loggedIn: false }`）；`404` 未安装 |
| `POST` | `/api/sources/{id}/auth/qr/create` | Path: `id`；Body?: `{ channel?: string }` | `200` `{ key, url, imageBase64, imageDataUrl, qrSvg, prompt }`（`imageDataUrl` 自动按图片魔数输出 `image/jpeg` / `image/webp` / `image/gif` / `image/png`）；`400` 失败 |
| `POST` | `/api/sources/{id}/auth/qr/poll` | Path: `id`；Body: `{ key }` | `200` `{ status, nickname, message, profile?, membership? }`；`400` 失败 |
| `POST` | `/api/sources/{id}/auth/qr/cancel` | Path: `id`；Body: `{ key }` | `200` `{ ok: true }` |
| `POST` | `/api/sources/{id}/auth/sms/send` | Path: `id`；Body: `{ phone, countryCode?="86" }` | `200` `{ ok, result, message }`；`400` 失败 |
| `POST` | `/api/sources/{id}/auth/sms/login` | Path: `id`；Body: `{ phone, code, countryCode?="86" }` | `200` `{ ok, loggedIn, profile, membership }`；`400` 失败 |
| `POST` | `/api/sources/{id}/auth/password` | Path: `id`；Body: `{ phone, password, countryCode?="86" }` | `200` `{ ok, loggedIn, profile, membership }`；`400` 失败 |
| `GET` | `/api/sources/{id}/auth/local-accounts` | Path: `id` | `200` 插件结果或 `{ supported: false, protocolAvailable: false, accounts: [] }` |
| `POST` | `/api/sources/{id}/auth/local-quick` | Path: `id`；Body: `{ uin, sessionToken }` | `200` `{ ok, loggedIn, profile, membership }`；`400` 失败 |
| `POST` | `/api/sources/{id}/auth/cookie` | Path: `id`；Body: `{ cookie?, credentials?, methodId? }` | `200` `{ ok, loggedIn, profile, membership }`；`400` 缺参或缺失能力；`401` `validate` / `credentialLogin`（含 `.qplug` 凭据提交）或 `restoreSession` 校验失败（绝不忽略失败写入会话） |
| `POST` | `/api/sources/{id}/auth/logout` | Path: `id` | `200` `{ ok: true, loggedIn: false }`（同步撤销该源 `Scope`、缓存与音频票据） |

---

## 6. 插件包、订阅仓库、洛雪音源与沙盒日志（16 端点）

| Method | Path | 参数（Path / Query / Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` | `/api/plugins` | 无 | `200` `{ plugins: InstalledPluginRecord[] }` |
| `GET` | `/api/plugins/update-status` | 无 | `200` `PluginForceUpdateStatus`（`state`: `idle\|checking\|updating\|up_to_date\|failed`、`blocking`、`revision`、`message`、`total`、`completed`、`failedCount`、`inFlightIds[]`、`updatedIds[]`、`items[]`） |
| `GET` | `/api/plugins/update-events` | 无 | `200` `text/event-stream`（SSE 实时推送 `event: plugin-update` 状态快照，含 25s 保活心跳） |
| `POST` | `/api/plugins/force-update` | Body?: `{ ids?: string[], refresh?: bool=true }` | `200` `PluginForceUpdateStatus`（触发或重试强制更新，按插件 ID 并发去重，SHA-256 校验失败 fail-closed 保留旧版） |
| `POST` | `/api/plugins/install-zip` | Query: `sha256?`；Body: 原始 ZIP 字节（<= 25 MiB） | `200` `{ plugin }`；`400` 校验或解压失败 |
| `POST` | `/api/plugins/install-url` | Body: `{ url, sha256? }` | `200` `{ plugin }`；`400` SSRF 拦截、下载或安装失败 |
| `POST` | `/api/plugins/install-dir` | Body: `{ directory }` | `200` `{ plugin }`；`403` 未启用 `CODA_ALLOW_DEV_INSTALL_DIR=1`；`400` 目录无效 |
| `GET` | `/api/plugins/{id}/icon` | Path: `id`（pluginId 或 sourceId） | `200` 图标二进制（`Cache-Control: public, max-age=3600`）；`404` 无图标 |
| `PATCH` | `/api/plugins/{id}/mode` | Path: `id`；Body: `{ mode: "enabled"\|"match-only"\|"disabled" }` | `200` `{ plugin }`；`400` 不存在或激活失败 |
| `DELETE` | `/api/plugins/{id}` | Path: `id`（pluginId 或 sourceId） | `200` `{ ok: true }`；`404` 未安装 |
| `GET` | `/api/plugin-repos` | 无 | `200` `{ repos: string[] }` |
| `POST` | `/api/plugin-repos` | Body: `{ url }` | `200` `{ repos: string[] }`；`400` URL 无效 |
| `DELETE` | `/api/plugin-repos` | Body: `{ url }` | `200` `{ repos: string[] }` |
| `GET` | `/api/plugin-repos/fetch` | Query: `url` | `200` `{ feed }`；`400` 缺 `url`；`502` SSRF 拦截或上游失败 |
| `GET` | `/api/lx-sources` | 无 | `200` `{ sources: CustomLxSourceRecord[] }` |
| `POST` | `/api/lx-sources` | Body: `{ code, filename? }` | `200` `{ source }`；`400` 安装失败 |
| `PATCH` | `/api/lx-sources/{id}` | Path: `id`；Body: `{ enabled: bool }` | `200` `{ source: record \| null }` |
| `DELETE` | `/api/lx-sources/{id}` | Path: `id` | `200` `{ ok: true }` |
| `GET` | `/api/logs` | Query: `pluginId?` | `200` `{ logs: PluginLogEntry[] }`（最多 300 条；入队前自动剥离 URL 用户信息/查询串/片段并脱敏 Cookie、Authorization、Token 与转义 JSON 凭据） |

---

## 7. 网络代理、跨端同步与应用更新（9 端点）

| Method | Path | 参数（Query / Body） | 响应与状态码 |
| --- | --- | --- | --- |
| `GET` | `/api/network/proxy` | 无（后台 `spawn_blocking` 探测系统代理，不阻塞异步线程） | `200` `{ config, detectedSystemProxy, effectiveProxy, active }`；`config` 严格脱敏（`password: ""`、`hasPassword: bool`、`maskedPassword: "********" \| ""`），绝不返回明文密码 |
| `PUT` | `/api/network/proxy` | Body: `{ mode, protocol, host, port, username?, password?, clearPassword?, scope }`（同用户名下回传空串或 `"********"` 时自动保留已存密码） | `200` `{ ok, config(脱敏), detectedSystemProxy, effectiveProxy, active, message }`；`400` 配置非法（错误信息中的代理凭据同样脱敏） |
| `POST` | `/api/network/proxy/test` | Body?: `NetworkProxyConfig`（同用户名下回传空串或 `"********"` 时复用已存密码；后台 `spawn_blocking` 探测系统代理） | `200` `{ ok, effectiveProxy(脱敏), checks[3] }`；`400` 配置非法 |
| `GET` | `/api/sync` | 无 | `200` `{ snapshot: Value \| null }` |
| `PUT` | `/api/sync` | Body: `{ snapshot: { version: 1, ... } }` | `200` `{ ok: true, updatedAt }`；`400` 格式无效；`500` 写盘失败 |
| `GET` | `/api/update/check` | Query: `platform?="windows"`, `currentVersion?`（旧客户端传入的 `delta` 参数会被静默忽略） | `200` `{ ok, status, currentVersion, latestVersion, hasUpdate, assetName, assetUrl, assetSize, assetSha256?, hotUpdateSupported, message, ... }`；Windows 仅返回与目标版本精确匹配、官方地址一致且 SHA-256 摘要有效的 `Coda-Omni-<latest>-Windows-x64-Full-Setup.exe`，否则清空 `assetName`/`assetUrl`/`assetSize` 与可下载白名单，且绝不返回 `.codadelta`；未匹配到平台时 `assetName` 和 `assetUrl` 为空，`assetSize` 为 0；`502` 元数据解析失败 |
| `POST` | `/api/update/download` | Body: `{ url, assetName, version? }` | `200` `{ ok, state: "downloading", assetName, targetPath }`；`403` 未在已校验发行清单或请求 `.codadelta`；`409` 下载中；`500` 建目录失败 |
| `GET` | `/api/update/status` | 无 | `200` `UpdateDownloadStatus`（`state`、`version`、`assetName`、`downloadedBytes`、`totalBytes`、`percent`、`filePath`、`sha256`、`message`） |
| `POST` | `/api/update/hot-refresh` | 无 | `200` `{ ok, version, refreshedAt, activePlatforms, message }`（当前为轻量状态回显占位接口，返回运行版本与活跃平台计数，不执行插件热重载） |
