# Coda-Omni 插件兼容协议规范

## 1. 宿主纯净红线
- Coda-Omni 任何版本均**不内置、不预置、不发布、不分发**任何第三方商业音乐平台插件、平台专有逻辑或插件源地址。
- 宿主仅提供干净室实现的平台无关隔离沙盒运行时，兼容用户自行准备的标准 `.codaplugin`（格式 1）安装包及自定义音源脚本（`globalThis.lx`）。
- 任何协议适配、加密握手、音频容器重封装、音质档位策略与授权服务均由外部插件自行实现，宿主只提供通用、平台无关的标准原语与契约。

## 2. 兼容的 `.codaplugin`（格式 1）宿主 API

| 命名空间 | 能力说明 | 安全隔离与配额 |
| --- | --- | --- |
| `coda.sources` | `register(def)`、`error(code, message, details)` | 仅允许注册 `plugin.json` 中声明的 `sources[].id` |
| `coda.net` | `fetch(url, init)`、独立 `cookies` 罐、`multipart` | 强校验 `net` 权限与 `hosts` 域名白名单；桌面端单次超时默认 20s，Android 端支持最长 30s |
| `coda.crypto` | `md5`/`sha1`/`sha256`/`sha512`/`hash`/`hmac`/`aes`/`des`/`tripleDes`/`rsa`/`modPow`/`randomBytes`/`uuid`（桌面端另含 `x25519`） | 宿主原生加速，支持 `RSA-OAEP-SHA256`、`RSA-OAEP-SHA1`、`RSA-PKCS1` 与裸模数 RSA-65537 无填充 |
| `coda.codec` | `utf8`/`base64`/`hex`/`latin1`/`zlib`/`gzip`/`concat` | 宿主原生字节编解码与压缩解压 |
| `coda.media` | `createAudioBlob`、`appendAudioChunk`、`finishAudioBlob`、`discardAudioBlob`、`publishAudio` | 跨插件严格归属隔离；单文件上限 64 MiB，总缓存上限 128 MiB（LRU + 30 分钟 TTL 自动淘汰） |
| `coda.storage` | 隔离键值存储（JSON） | 单插件上限 4 MB，需声明 `storage` 权限 |
| `coda.secrets` | 凭据槽位读写 | 仅允许访问 `plugin.json` 的 `secrets[]` 白名单槽位 |
| `coda.i18n` / `coda.log` | 本地化文本插值与分级日志 | 自动脱敏并归集至插件中心运行日志面板 |

### 2.1 通用密码学原语契约（`coda.crypto`）
外部插件在全端（桌面 `bridge-rs` 与 Android 本地 QuickJS）可直接依赖以下跨端对齐原语，无需在 JS 内编写慢速大整数或纯脚本加密：

- **非对称加密 `coda.crypto.rsa.encrypt(data, publicKey, options)`**：
  - `options.padding` 支持：
    - `'oaep-sha256'`（别名 `'oaep_sha256'`、`'oaep256'`）：RSAES-OAEP，摘要与 MGF1 均固定使用 **SHA-256**（全端严格一致）。
    - `'oaep'`（别名 `'oaep-sha1'`、`'oaep_sha1'`）：RSAES-OAEP，摘要与 MGF1 使用 SHA-1。
    - `'pkcs1'`（默认，别名 `'pkcs1v15'`）：RSAES-PKCS1-v1_5。
    - `'none'`（别名 `'nopadding'`）：当 `publicKey` 不含 `BEGIN` PEM 头时按十六进制裸模数执行 `data^0x10001 mod N`。
  - `publicKey` 支持 X.509 SPKI PEM（`BEGIN PUBLIC KEY`）；桌面端另兼容 PKCS#1 PEM（`BEGIN RSA PUBLIC KEY`）。
  - `options.output` 支持 `'bytes'`（默认，`Uint8Array`）、`'base64'`、`'base64url'`、`'hex'`。
- **大整数模幂 `coda.crypto.modPow(baseHex, exponentHex, modulusHex, width?)`**：
  - 全端原生大整数模幂，返回小写十六进制字符串；指定 `width`（最大 32768）时左侧补零至定长。
- **对称加密 `coda.crypto.aes.encrypt / decrypt(data, key, options)`**：
  - 支持 `mode`: `'cbc'` / `'ecb'` / `'ctr'` / `'gcm'`，128 / 192 / 256 位密钥（GCM 支持 128/256 位与 `aad`/`tag`），`padding: false | 'none'` 关闭分组填充。

### 2.2 通用本地二进制 / 分块音频通道（`coda.media`）
当外部插件需要在客户端完成音频分片下载、解密、容器重组或动态转封装，并向播放器交付可拖拽寻址（Seekable）的本地音频流时，使用 `coda.media` 通道，避免把数 MB~数十 MB 的音频常驻 JS 堆内存或自建明文 HTTP 端口。

```js
// 1) 流式分块写入（推荐：适合分片解密后逐块落盘，低内存占用）
const handle = coda.media.createAudioBlob({ mimeType: 'audio/mp4', ext: 'm4a' });
try {
  for (const chunk of decryptedChunks) {
    coda.media.appendAudioChunk(handle, chunk); // Uint8Array / ArrayBuffer / { base64 } / { hex }
  }
  const blob = coda.media.finishAudioBlob(handle);
  // 返回 { url, mimeType, size }，可直接作为 getAudioSource 的返回值
  return { url: blob.url, mimeType: blob.mimeType, quality: 'aac-256' };
} catch (err) {
  coda.media.discardAudioBlob(handle);
  throw err;
}

// 2) 便捷一次性发布（宿主自动按 512 KiB 切片写入）
const blob = coda.media.publishAudio(fullAudioBytes, { mimeType: 'audio/mp4', ext: 'm4a' });
```

- **支持的容器扩展名白名单**：`m4a`、`mp4`、`mp3`、`flac`、`ogg`、`opus`、`wav`、`aac`（未指定时按 `mimeType` 自动推断，缺省 `m4a`）。
- **跨端交付机制**：
  - **桌面 / Web（`bridge-rs`）**：`finishAudioBlob` 返回不透明 URI `coda-blob://<32位十六进制句柄>`（不暴露宿主磁盘路径）。`/api/playback/resolve` 校验该 Blob 归属于当前解析插件后，签发短时会话绑定票据 `/api/proxy/audio?ticket=<ticket>`；`/api/proxy/audio` 直接以流式分块提供完整 `HEAD`/`GET`、`Content-Type`、`Accept-Ranges: bytes` 与 `HTTP 206 Partial Content` 断点拖拽能力。
  - **Android 本地引擎**：写入当前插件隔离缓存目录并返回 `file://` URI，由 Media3 `DefaultDataSource` 直接本地寻址播放。
- **生命周期与隔离**：
  - 严格按 `plugin_id` 隔离读写与回放授权，插件 A 无法引用或读取插件 B 创建的 Blob。
  - 未提交句柄 5 分钟超时回收（单插件并发上限 16 个）；已提交 Blob 30 分钟 TTL，总容量超过 128 MiB 时按 LRU 淘汰最久未访问文件；插件卸载或停用时立即清理该插件的全部临时音频文件。

### 2.3 受控本机回环音频流白名单（可选）
若外部插件在用户本机配合独立本地辅助服务提供流式音频，且其 `plugin.json` 的 `hosts` 中显式声明了 `127.0.0.1`：
- 仅当解析出的 `audio.url` 满足 `http://127.0.0.1:<非特权端口 1024..=65535>/<非空路径>`（不含用户信息与路径穿越）时，宿主才签发带 `allow_loopback_stream` 标记的音频代理票据，并放行 `HEAD`/`Range` 探活与 `/api/proxy/audio?ticket=...` 转发。
- 非票据直传 `url=`、图片代理 `/api/proxy/image`、其他内网网段及未声明 `127.0.0.1` 的插件仍保持完整 SSRF 阻断。

### 2.4 在线曲目评论

`coda.comments@1.getComments(song, sort, offset, limit)` 与兼容的 `comments@1.getSongComments(song, limit, offset)` 继续负责读取。插件可在同一能力对象上实现 `postComment({ trackId, content, replyToCommentId? })`。宿主优先选择实现该方法的 `coda.comments@1`，其次选择 `comments@1`。仅声明读取能力的旧插件保持只读。

- `GET /api/sources` 的音源条目及 `GET /api/tracks/{source}/{id}/comments`、`POST /api/comments` 的评论页返回 `canPostComment`。它表示已启用的插件提供写入方法，登录状态在提交时另行校验。匹配到其他音源的评论页只读。旧版 Bridge 缺少此字段时，客户端隐藏输入框。
- 发表使用 `POST /api/tracks/{source}/{id}/comments`，两个路径段分别进行 URL 编码。请求体为 JSON 对象，例如 `{"content":"前奏很好听","replyToCommentId":"c42"}`。正文去除首尾空白后为 1 至 2000 个 Unicode 码点。回复目标为可选的非空字符串，最多 256 个码点。宿主从路径取 `trackId`，只向指定音源传递正文、曲目标识和可选回复标识。
- 插件使用该音源已恢复的账号会话，成功时返回新发布的 `CommentItem`，支持 Promise。必须包含非空字符串 `id` 和 `content`，同时应提供 `user.nickname`、毫秒时间戳 `time` 及可选头像、点赞数。会话过期时可返回 `{"ok":false,"code":"login_required"}`。若解析曲目或等待回执期间账号发生变化，返回 `{"ok":false,"code":"account_changed"}`。宿主不自动重试，需刷新评论确认结果。不得以本机草稿或布尔值代替平台回执。
- Bridge 成功返回 HTTP 200 和 `{"ok":true,"comment":{"id":"c43","content":"前奏很好听","time":1700000000000,"user":{"nickname":"听友"}}}`。Android 本机 QuickJS 使用相同插件参数和回执。客户端只在确认成功后清空草稿、更新计数并显示该条评论。发表不跨源、不自动重试，也不允许从通用 `/invoke` 路由调用。

失败响应包含 `ok: false`、`code` 和 `error`。

| HTTP | code | 含义 |
| --- | --- | --- |
| 400 | `invalid_comment` | 正文、回复目标或路径参数无效 |
| 401 | `login_required` | 请先登录该平台账号后再发表评论 |
| 409 | `account_changed` | 账号已变化，发表结果待确认，请刷新评论 |
| 501 | `comment_unsupported` | 音源未启用或插件不支持在线发评 |
| 502 | `comment_failed` | 插件拒绝、超时或回执无效，刷新列表确认结果 |

## 3. 插件包结构校验与通用音质 / 超时声明
- 必须包含有效 `plugin.json`（`coda: 1`、合规 `id`、`version`、安全的相对 `.js` 入口 `main`、非空 `sources`）。
- 上传或 URL 安装时自动校验 ZIP 路径安全（阻断路径穿越）并计算/比对 SHA-256 摘要。
- **音质目录与不可用档位保留**：
  - 各 `sources[]` 条目可声明 `profile`（`qualities`、`defaultQuality`、`supportsQualitySwitch`、`playback`、`lyrics`、`browse`）。
  - `playback.audio@1` 可选实现 `getTrackQualities(song)` 返回单曲音质数组（或 `{ qualities / items }` 对象）。
  - 任何在 `profile.qualities` 中静态声明为 `available: false` 且 `selectable: false` 的档位，即使动态 `getTrackQualities` 未返回该项，宿主全端也会按静态位置予以保留并展示为置灰不可选状态；所有置灰档位若未提供 `reason`，全端统一默认提示「暂不可用」。
  - 查询失败或没有有效档位时仅使用当前音源的 `profile.qualities`，两者均为空时不生成切换菜单。无法获取合法完整流时应返回或抛出带标准错误码的结构化错误，宿主默认严格保持原来源不自动换源。
- **通用解析超时声明（`profile.playback.resolveTimeoutMs`）**：
  - 插件可在 `sources[].profile.playback.resolveTimeoutMs` 声明单曲音频解析超时毫秒数（宿主限制在 `[8500, 60000]` 毫秒区间内），用于兼容需要多段握手、拉取分片或本地重封装的音源；未声明时遵循宿主默认值（Android 普通源 12s、海外源 40s）。

### 3.1 目录强制更新契约（通用协议）
- 外部插件目录（`catalog.json`）中的每条插件记录除标准 `id`、`version`、`url`、`sha256`、`variants` 外，可选声明以下通用字段：
  - `minVersion?: string` 表示最低兼容版本。Rust Bridge 在目录校验阶段拒绝数字主体无效的版本号。
  - `forceUpdate?: boolean` / `required?: boolean` 标记更新的必要性，不允许同版覆盖或降级。
  - `updateMessage?: string`：面向用户的更新说明文案。
- **默认策略与安全边界**：
  - 刷新有效目录时，已安装插件有新版或低于 `minVersion` 会触发更新检查。Rust Bridge、Node Bridge 和 Android 本地宿主只自动安装 SHA-256 有效且数字版本严格更高的包。同版本、降级和过期目录不能触发自动覆盖。
  - Rust Bridge 按点分隔数字逐段比较，缺位补零，忽略开头的 `v` 或 `V` 以及 `-`、`+` 后缀。例如 `v1.2`、`1.2.0-rc1` 与 `1.2.0+build` 比较相等。空段、非数字段或溢出值不可比较。
  - Rust Bridge 排空运行实例，保留播放中的音频 Blob，用预写日志恢复中断的更新和卸载。Node Bridge 与 Android 本地宿主在索引写入和启用项激活成功后才丢弃旧目录，失败时回滚，进程中断后在启动阶段恢复。

## 4. 可选的插件账号授权

Windows、Android 手机与平板 和 Web 支持在外部插件的 `auth@1` 中声明 `webLoginAuthorizeUrl`。仅在已配置官方授权服务时提供该字段。入口必须是绝对 HTTPS 地址，不含用户名、密码或片段。`webLoginUrl` 继续表示旧版手动入口。不要通过插件下发在登录页执行的提取脚本。

```js
// 示例只规定接口形状，开发者在插件中实现服务方的授权校验和会话恢复。
const auth = {
  webLoginAuthorizeUrl: 'https://auth.example.org/consent',
  webLoginTitle: '授权访问歌单',
  async validate({ cookie }) {
    return (await verifyWithProvider(cookie)) === true;
  },
  restoreSession({ cookie }) {
    setCurrentGrant(cookie);
  },
};
```

1. 客户端生成 16 个随机字节，编码为 32 位小写十六进制 `state`，有效期 5 分钟。原生授权入口的片段为 `#state=…&client=native`。Web 使用 `#state=…&client=web&origin=…`，其中 `origin` 用 `URLSearchParams` 编码。
2. 授权页校验参数并移除片段，再由用户操作打开服务提供方的官方授权流程。平台特定 SDK、开发者身份、授权服务与权限范围全部由外部插件运营方负责，主仓不包含任何服务方的登录实现。
3. 原生授权页在顶层发起 `codaomni-auth://complete#state=…&credential=…`，取消时用 `error=cancelled` 替换 `credential`。字段用 `URLSearchParams` 编码。Windows、Android 在授权窗口内拦截。不要注册全局协议处理器或将凭据写入查询参数、日志、剪贴板。
4. Web 授权页先按运营方预设的精确来源列表校验 `origin`，再调用 `window.opener.postMessage({ type: 'codaomni-auth', state, credential }, origin)`。取消时使用 `error: 'cancelled'` 替换凭据字段。宿主验证来源、窗口引用和状态后关闭弹窗，禁止通配目标来源。
5. 结果仅消费一次。`credential` 是至多 8192 字节的 UTF-8 字符串，不含控制字符、首尾空白。沿用现有 `auth/cookie` 接口的 `cookie` 字段传递不透明授权结果，插件必须实现 `validate` 和 `restoreSession`。校验须明确返回布尔值 `true`。验证失败或恢复异常时不保存登录状态。
6. 在验证身份、同步资料库与播放时分别检查服务权限。某个平台只有网页登录页或不允许内嵌认证时，继续使用它支持的官方扫码、系统认证或手动方式，不应通过登录页提取用户会话。

### 4.1 通用两步 2FA 挑战、渠道切换与重发契约（`auth@1`）

当外部插件通过账号密码登录并需要双重认证（2FA）时，宿主采用完全平台无关的通用两步契约，仅依赖插件声明的能力方法与标准挑战字段，不在宿主内硬编码任何商业平台逻辑或文案。

1. **能力方法与元信息声明（`auth@1`）**：
   - 开始与校验：`beginTwoStepLogin` / `verifyTwoStepLogin`（兼容 `storeLoginBegin` / `storeLoginVerify`），或由 `passwordLogin(params)` 统一承接。
   - 2FA 验证码重发与渠道切换：插件可声明 `sendTwoFactorCode(params)`（兼容 `storeLoginSendCode`），并可选在 `auth.twoFactorChallenge` 中声明：
     ```js
     twoFactorChallenge: {
       supportsResend: true,
       supportsChannelSwitch: true,
       sendMethod: 'sendTwoFactorCode',
       verifyMethod: 'verifyTwoStepLogin',
     }
     ```
   - 宿主探测能力时自动识别 `twoStepSendMethod`；未单独声明发送方法时，重发/切渠道请求回退调用 `passwordLogin` 并透传通用控制字段 `challengeAction`、`channel`、`targetId`。

2. **通用 2FA 挑战响应结构**：
   ```json
   {
     "ok": false,
     "loggedIn": false,
     "needsTwoFactor": true,
     "pendingToken": "<opaque-token>",
     "sendMethod": "sendTwoFactorCode",
     "activeChannel": "trusted_device",
     "activeTargetId": "",
     "deliveryState": "sent",
     "resendCooldownSec": 60,
     "codeSent": true,
     "message": "已向当前验证渠道发送 6 位验证码；如未收到可重新发送或切换验证渠道。",
     "verificationChannels": [
       {
         "id": "trusted_device",
         "kind": "device_push",
         "label": "受信任设备推送",
         "actionLabel": "重新发送至设备",
         "active": true,
         "canSend": true
       },
       {
         "id": "sms",
         "kind": "sms",
         "label": "手机短信验证码",
         "actionLabel": "发送短信验证码",
         "active": false,
         "canSend": true,
         "targets": [
           { "id": "1", "label": "+86 ••• •••• ••11", "selected": false }
         ]
       }
     ]
   }
   ```
   - `verificationChannels[]` 仅在存在 `canSend === true` 的渠道时由客户端渲染重发与切渠道操作；当活跃渠道包含多个 `targets` 时，客户端展示脱敏号码/目标选择器并在点击时携带 `targetId` 触发发送。
   - `deliveryState` 描述当前投递状态（如 `"sent"`、`"pending"`、`"rate_limited"`、`"failed"`）；`resendCooldownSec` 为重发冷却秒数（`0..=600`）；`codeSent` 标记本次发送调用是否实际下发成功（频控或发送失败时保持 `needsTwoFactor: true` 且不丢弃当前挑战）。

3. **重发与切换渠道请求路由**：
   - **推荐通用路由**：`POST /api/sources/{id}/auth/two-factor/send`
     - 请求体：`{ "pendingToken": "...", "channel": "sms", "targetId": "1", "challengeAction": "switch_channel" }`（`channel` 与 `targetId` 缺省时按当前活跃渠道重发）。
     - 桥接层调用插件声明的 `twoStepSendMethod`（未声明时回退 `passwordLogin` 并附带 `challengeAction`），返回同上 2FA 挑战 JSON。
   - **兼容透传路由**：`POST /api/sources/{id}/auth/password` 支持可选字段 `challengeAction`（`"resend"` | `"switch_channel"` | `"send_code"`）、`channel`、`targetId`、`resend`、`switchChannel`。当携带 `pendingToken`、未携带验证码且指定上述重发/切渠道字段时，自动路由至 `twoStepSendMethod` 或透传给 `passwordLogin`。
   - **严格无脏会话红线**：无论调用 `/auth/two-factor/send` 还是带重发/切渠道参数的 `/auth/password`，桥接层与端上引擎都**绝不落库会话，也绝不标记 `loggedIn: true`**；只有携带有效验证码并由插件明确返回 `ok: true` 且非 `loggedIn: false`、非 `needsTwoFactor: true` 时，宿主才执行会话恢复与持久化。

## 5. 插件自带原生动态库隔离加载契约（v1：`coda.native`）

> 状态：**桌面端 `bridge-rs` 已落地 v1（Windows `.dll` / Unix `.so`/`.dylib` 隔离子进程加载）；Android 端保持同一 JS 契约对齐（未开放动态库执行时 `info()` 返回 `null`、`invoke*()` 返回标准错误码）。** 宿主主进程不预置任何插件二进制，也不实现任何商业平台专有算法。

### 5.1 清单声明与原生扩展授权（`plugin.json`）
插件如需声明原生扩展模块，须同时满足：
1. 在 `permissions` 中显式声明 `"native-addon"`（默认关闭，未授权时 `coda.native.info()` 返回 `null`，调用抛出 `native-not-approved`）。
2. 桌面端 Rust Bridge 按插件 ID、插件包 SHA-256 和原生库 SHA-256 绑定授权。插件列表通过 `hasNativeAddon` 与 `nativeAddonApproved` 返回扩展和授权状态。调用 `PATCH /api/plugins/{id}/native-addon` 时，`{"approved": true}` 表示授权，`{"approved": false}` 表示撤销。
   - 只有 Rust Bridge 支持原生扩展。初装时须直接获取本机选定的 HTTPS 目录，包与目录同源或属于同一 GitHub 仓库，经包摘要和原生库摘要验证后方可自动授权。社区发现、临时目录、目录镜像、本地 ZIP、普通 URL 和开发目录不能自动授权。
   - 重装或更新时，只有目录身份一致、旧三元组有效、旧包和原生库仍与磁盘匹配且未撤权时才续授。换源、未知身份、缺失授权或已撤权时，需通过上述接口确认。撤销会同步到待恢复记录。运行时完整性校验失败会拒绝加载，单次拒载不代表授权状态已持久化。Rust Bridge 在加载插件或重新授权时检测到篡改，会尝试撤销授权，注册表写入成功后撤权才会跨重启生效。Windows 上请先重装校验失败的插件，再通过「音乐平台」的「更多」菜单选择「启用原生扩展」。
3. 在 `nativeAddons` 字段中按目标架构键（如 `x86_64-pc-windows-msvc` / `x86_64-pc-windows-gnu` / `windows-x86_64` / `x86_64-unknown-linux-gnu` / `aarch64-linux-android`）声明相对路径与强制 64 位小写十六进制 SHA-256 摘要：

```json
{
  "permissions": ["net", "storage", "native-addon"],
  "nativeAddons": {
    "x86_64-pc-windows-msvc": {
      "path": "native/win-x64/addon.dll",
      "sha256": "<64位小写十六进制摘要>"
    },
    "aarch64-linux-android": {
      "path": "native/android-arm64/libaddon.so",
      "sha256": "<64位小写十六进制摘要>"
    }
  }
}
```

### 5.2 平台无关 C ABI 导出符号（`coda_plugin_addon_v1`）
动态库仅需导出 4 个标准 C ABI 符号，所有请求与响应均采用 UTF-8 JSON 信封；大体积音频通过宿主分配的临时路径（`inputPath` / `outputPath`）直写并交由 `coda.media` 托管流式播放，避免大字节块占用 QuickJS 堆内存：

```c
// 返回支持的 ABI 版本号，v1 固定返回 1
uint32_t coda_addon_abi_version(void);

// 返回 UTF-8 JSON 描述字符串（如 {"name":"...","version":"...","methods":[...]}），由宿主调用 coda_addon_free 释放
char* coda_addon_info(void);

// 执行同步方法调用：method 与 req_json 均为以 '\0' 结尾的 UTF-8 字符串
// 返回 UTF-8 JSON：{"ok": <any>} 或 {"error": {"code": "...", "message": "..."}}
// 返回指针必须由宿主通过 coda_addon_free 释放
char* coda_addon_invoke(const char* method, const char* req_json);

// 释放由 coda_addon_info / coda_addon_invoke 分配的字符串内存
void coda_addon_free(char* ptr);
```

### 5.3 JS 侧调用接口（全端对齐）
```js
// 1) 查询当前环境是否已授权且存在匹配的原生扩展（未授权或当前架构无二进制时返回 null）
const info = await coda.native.info();

// 2) 常规 JSON RPC 调用（可选 inputBlobUrl 与 timeoutMs，默认超时 30s，上限 60s）
const meta = await coda.native.invoke('probe', { token: '...' }, { timeoutMs: 15000 });

// 3) 对接 coda.media 的大音频直写通道（零 JS 堆拷贝）：
//    宿主校验 inputBlobUrl 归属并注入只读 inputPath，同时在 media-blobs/ 分配临时 outputPath 注入 req_json；
//    动态库将解码/重封装后的完整音频直接写入 outputPath，宿主校验大小（1B ~ 64MiB）后发布为 coda-blob://<id>
const out = await coda.native.invokeToBlob(
  'transformAudio',
  { keyHex: '...' },
  { inputBlobUrl: encryptedBlob.url, mimeType: 'audio/mp4', ext: 'm4a', timeoutMs: 45000 },
);
// out = { url: 'coda-blob://<32hex>', mimeType: 'audio/mp4', size: 1234567, result: <addon ok> }
return { url: out.url, mimeType: out.mimeType, quality: 'aac-256' };
```

### 5.4 安全与隔离边界
1. **强制完整性与目录边界校验**：每次调用前均重新校验相对路径位于插件解包目录内、禁止符号链接逃逸、文件后缀与系统匹配、体积 `<= 32 MiB`，并实时核验文件 SHA-256 与清单声明完全一致。Windows 加载采用 `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` 防 DLL 搜索路径劫持。
2. **独立子进程隔离（桌面端）**：桌面端 `bridge-rs` 通过自身 `--native-addon-worker` 模式启动无特权子进程（清空环境变量，仅保留必要系统目录变量，不透传任何 `CODA_*` 令牌或代理凭据），以带协议前缀的 stdin/stdout 帧通信并限制 stdout/stderr 内存上限；子进程崩溃、异常退出或超时强制 `kill` 均不影响宿主主进程稳定性。
3. **宿主独占路径控制权**：调用前宿主强制剥离插件 JS 自行传入的 `inputPath` / `outputPath` 字段，仅由宿主根据当前插件拥有的 `coda.media` Blob 与临时暂存区注入受控路径，杜绝任意文件读写。
4. **严格零内置**：主端仓库仅保留通用加载器与纯桩测试，不打包、不分发、不硬编码任何第三方或商业平台的动态库。
