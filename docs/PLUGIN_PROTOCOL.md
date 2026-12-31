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

> 状态：**桌面端 `bridge-rs` 已落地 v1（Windows `.dll` / Unix `.so`/`.dylib` 隔离子进程加载）；Android 手机与平板端通过独立服务进程提供第 6 节的三符号 ABI 和 `isAvailable()`、`call()`，旧四符号 `info()` 返回 `null`、`invoke*()` 返回标准错误码。** 宿主主进程不预置任何插件二进制，也不实现任何商业平台专有算法。

### 5.1 清单声明与原生扩展默认启用（`plugin.json`）
插件如需声明原生扩展模块，须同时满足：
1. 在 `permissions` 中显式声明 `"native-addon"`（未声明时 `coda.native.info()` 返回 `null`，调用抛出 `permission-denied`）。
2. 桌面端 Rust Bridge 在安装、更新与启动加载阶段核验插件包目录与原生动态库的 SHA-256 完整性及相对路径边界后，**默认自动启用**该原生扩展模块，无需用户手动启用或更新后重新授权；历史遗留状态文件在加载校验通过后同样自动生效。
   - Rust Bridge 的插件列表通过 `hasNativeAddon`、`nativeAddonApproved` 与 `nativeAddonError` 返回扩展、可用状态与完整性异常信息；保留 `PATCH /api/plugins/{id}/native-addon` 路由做无害兼容（仅在包与二进制完整性校验通过时返回启用状态，篡改时拒绝）。
   - 运行时或加载期如检测到磁盘包摘要或原生库 SHA-256 失配、符号链接越界等篡改异常，将严格 fail-closed 拒载并提示重新安装插件。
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
// 1) 查询当前环境是否存在完整且匹配的原生扩展（当前架构无二进制或校验未通过时返回 null）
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
1. **强制完整性与目录边界校验**：每次调用前均重新校验相对路径位于插件解包目录内、禁止符号链接逃逸、文件后缀与系统匹配、体积 `<= 32 MiB`（Android 安装器限制为 16 MiB），并实时核验文件 SHA-256 与清单声明完全一致。Windows 加载采用 `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32` 防 DLL 搜索路径劫持。
2. **独立子进程隔离（桌面端）**：桌面端 `bridge-rs` 通过自身 `--native-addon-worker` 模式启动无特权子进程（清空环境变量，仅保留必要系统目录变量，不透传任何 `CODA_*` 令牌或代理凭据），以带协议前缀的 stdin/stdout 帧通信并限制 stdout/stderr 内存上限；子进程崩溃、异常退出或超时强制 `kill` 均不影响宿主主进程稳定性。
3. **宿主独占路径控制权**：调用前宿主强制剥离插件 JS 自行传入的 `inputPath` / `outputPath` 字段，仅由宿主根据当前插件拥有的 `coda.media` Blob 与临时暂存区注入受控路径，杜绝任意文件读写。
4. **严格零内置**：主端仓库仅保留通用加载器与纯桩测试，不打包、不分发、不硬编码任何第三方或商业平台的动态库。


## 6. 通用分段点播与队列预取（v1）

本节冻结 `playback.audio@1` 的可选扩展。插件只提交有权播放的明文音频。旧插件继续返回普通 URL 或通过 `invokeToBlob` 提交完整文件。宿主不解析插件私有控制面，不接收媒体密钥。所有时长均以秒为单位，路径以插件私有工作目录为基准。

### 6.1 能力检测与调用顺序

原生模块使用现有 `coda_plugin_abi_version() == 1`、`coda_plugin_call(op_utf8, req_json_utf8, work_dir_utf8, out)`、`coda_plugin_buffer_free(out)`。不增加符号。请求是 UTF-8 JSON 对象，`out` 是 `{uint8_t *data, size_t len, size_t capacity}`，内容直接是下表的 JSON 对象，不再嵌套一层 `ok`。成功返回码为 0。失败返回非零码及 `{ok:false,code:string,message:string}`，例如 `unsupported_op`、`invalid_stream`、`invalid_index`、`fetch_failed`、`cancelled`。错误信息不得含账户凭据、绝对路径或上游地址。

分段能力探测要求 `info.methods` 明确包含 `stream_open`、`stream_fetch_segment` 和 `stream_close`，仅有 `ops` 或通用成功回执时返回不可用。宿主按插件和架构绑定唯一已校验的模块，`nativeAddonRef` 是与 `coda.native.call` 一致的非空模块标识字符串（1–128 字节），不能传文件路径或函数。示例为插件的 `getAudioSource(song, quality)` 方法体。

```js
const ref = 'core';
if (typeof coda.media?.publishSegmentedStream === 'function' &&
    typeof coda.native?.call === 'function' && await coda.native.isAvailable(ref)) {
  const d = await coda.native.call(ref, 'stream_open', { song, quality });
  if (d.ok) {
    try {
      return await coda.media.publishSegmentedStream({ ...d, quality }, ref);
    } catch (error) {
      await coda.native.call(ref, 'stream_close', { streamId: d.streamId });
      throw error;
    }
  }
  if (d.code !== 'unsupported_op') throw new Error(d.message);
}
return resolveExistingAudio(song, quality);
```

### 6.2 `stream_open(req)`

| 字段 | 类型与约束 |
| --- | --- |
| 请求 `song` | 必填，沿用 `getAudioSource` 的曲目对象，包含 `sourceId`、`id` 和原有插件数据 |
| 请求 `quality` | 必填，插件音质 ID 字符串，空串表示自动 |
| 回执 `ok` | 成功固定为 `true` |
| `streamId` | 每次打开生成唯一、不可复用的标识，匹配 `^[A-Za-z0-9_-]{1,96}$`，建议随机 32 位十六进制 |
| `format` | 固定为 `"fmp4-hls"`，单音轨、时间连续、可独立从每片开始解码 |
| `mimeType` | 固定为 `"audio/mp4"`，指初始化段与媒体内容 |
| `totalDurationSec` | 有限正数，全部 `durationSec` 之和与其相差最多 0.001 秒 |
| `initPath` | 固定为 `<streamId>/init.mp4`，包含初始化信息，必须已关闭文件并完成写入 |
| `segments` | 1–4096 项，按播放顺序列出所有片的时间信息，首片必须就绪 |
| `segments[].index` | 从 0 连续递增的整数，与数组下标一致 |
| `segments[].durationSec` | 有限正数，最大 600 秒，有准确索引或已就绪时按实际采样帧数计算。无 SIDX 且尚未到片时可暂用下述估值 |
| `segments[].ready` | 布尔值。只需首片为 `true`，不要等待后续片 |
| `segments[].path` | 就绪时必填 `<streamId>/seg_<index>.m4s`，未就绪时省略 |
| `quality` | 可选，请求档位 ID 字符串。建议由 JS 补入 |
| `actualQuality` | 可选，实际输出档位 ID 字符串 |
| `bitrateKbps` | 可选，正数，单位 kbit/s |
| `sampleRateHz` | 可选，正整数，单位 Hz |
| `bitDepth` | 可选，正整数，每样本位数 |
| `codec` | 可选，通用编码标识字符串 |
| `isTrial` | 可选布尔值，试听必须标记为 `true`，禁止作为完整音轨缓存 |

原生模块在宿主传入的 `work_dir` 下创建独立目录并只写本流文件。使用正斜杠分隔的相对路径，禁止链接、重解析点、绝对路径、父目录、替代数据流和文件覆盖。初始化段建议不超过 4 MiB，每个文件上限 64 MiB，全流上限 512 MiB。每片使用相对本片的寻址，连续的解码时间戳与统一采样参数，不重复写入初始化段，不逐片重置编码器。宿主直接串联初始化段和全部片用于归档。

无 SIDX 时，未到片的时长可采用至少精确到百分之一秒的四舍五入值。每片容差为 5 毫秒加半个媒体时间刻度，已知更高精度时应使用更精确的值。开流时仍按本次提交值之和校验总长，1 毫秒的合计容差不变。跨越尚未测量的片段定位时，最坏误差为这些片段的容差之和。例如 48 kHz 的 49152 帧为 1.024 秒，暂报 1.02 秒会使五片累计少 20 毫秒。

Bridge 和 Android 本机对可识别的单音轨 fMP4 逐片核对。通过初始化段的 `mdhd` 获取时间刻度，根据 `trun`、`tfhd` 和 `trex` 的优先级累计采样时长，并核对轨道、样本数量和 `mdat` 长度。按下标替换已到片的估时，乱序完成不会改变其他下标。该测量路径适用于每片单个 `moof/traf/trun` 和单个 `mdat` 的常规 32 位大小盒，采样表所在盒最多 2 MiB。表损坏、截断、零时长或超差时不提交该次测量。无可识别初始化时钟的旧素材继续使用原描述符，应提供准确时长。

`stream_open` 和发布回执的 `totalDurationSec` 是初始快照。`stream_fetch_segment` 无需添加字段。重新读取同一票据的清单可获得更新后的 `EXTINF`（固定保留九位小数），不改变片名、顺序、内容或票据。Rust Bridge 与 Android 本地宿主在启用可识别 fMP4 片时钟校验时均附加可忽略注释 `#CODA-REMEASURE:1`。Windows 与 Android 播放器看到该注释后均在定位前刷新清单、探测目标分片并按原目标重选（提交前清单若漂移继续按原目标重选，提交后后台回填不导致进度倒跳）；未带 `#CODA-REMEASURE:1` 的旧清单不执行额外刷新与探测，仍保留旧估时与 `1500 ms` 提前结束防线。跨未测前缀远跳时，未拉取前缀片保留初始估时、不冒充精确，终态仅校对实际消费后缀。

分片拉取或片时钟核验失败时，Rust Bridge 与 Android 本地回环宿主统一返回 `HTTP 502 Bad Gateway`（空响应体），并仅通过固定响应头 `x-coda-segment-error` 暴露封闭错误类别：`fetch`（普通取片/校验失败）、`timeout`（拉片超时）或 `clock`（片时钟损坏、截断、零时长或超出 `5 ms + 0.5 / scale` 容差），绝不透传底层路径、凭据或上游噪声。客户端对缺失或未知响应头值统一按 `fetch` 降级，兼容旧版宿主；需回退协议扩展时可独立撤回客户端或宿主侧适配提交，旧版普通 URL、Blob 及无 `#CODA-REMEASURE:1` 清单路径不受影响。

### 6.3 `stream_fetch_segment(req)` 与 `stream_close(req)`

| 操作 | 请求字段 | 成功回执字段 |
| --- | --- | --- |
| `stream_fetch_segment` | `streamId:string`、`index:integer`，范围 0 至 N−1，可乱序或重试 | `ok:true`、`path:string`，固定为 `<streamId>/seg_<index>.m4s`，可选 `bytes:integer` 为实际文件字节数 |
| `stream_close` | `streamId:string`，必须支持幂等关闭 | `ok:true`，已经关闭或进程重启后找不到该流也视作成功 |

拉片时先写私有临时文件，完整提交后再返回。插件只为指定下标拉取数据，重试与超时要有上限。宿主按流隔离常驻进程，候选流打开超时不会终止旧流。每条流依次调用，当前调用结束后优先处理新定位，同片请求共享结果。只有尚未发往模块的排队请求可自动重排。单次拉片超时 15 秒，关闭超时 2 秒。切换、停止或 300 秒未访问后撤销票据。原生模块收到关闭请求后立即终止任务、释放文件句柄、清零敏感状态并移除流。取消阻塞调用可能强制回收隔离进程，宿主仍会尝试幂等关闭并清理工作子目录。

### 6.4 `await coda.media.publishSegmentedStream(descriptor, nativeAddonRef)`

第一个参数是 6.2 完整成功回执，第二个参数见 6.1。返回值可直接作为 `getAudioSource` 结果。成功发布后由宿主负责拉取、关闭与回收，禁止插件继续改写已提交的分片。校验失败时 Promise 拒绝，未成功发布的资源由插件回收。

| 回执字段 | 含义 |
| --- | --- |
| `url:string` | Rust Bridge 返回同源相对路径 `/api/proxy/stream/<ticket>/index.m3u8`，Android 本地返回带回环地址和随机端口的完整 URL |
| `format:string`、`mimeType:string`、`totalDurationSec:number` | 与描述符相同，清单的 HTTP 类型为 `application/x-mpegURL` |
| `quality`、`actualQuality`、`bitrateKbps`、`sampleRateHz`、`bitDepth`、`codec`、`isTrial` | 存在时沿用 6.2 类型和语义 |
| `audio.proxiedUrl:string` | 仅 Bridge 的 `/api/playback/resolve` 响应添加，校验插件归属并绑定登录会话后签发。客户端只拼接当前受信 Bridge 地址 |

`ticket` 是随机 32 位小写十六进制值，禁止写入持久队列或日志。相同路径前缀下的 `GET index.m3u8` 返回 VOD 清单，使用 `#EXT-X-MAP`、`#EXTINF` 和 `#EXT-X-ENDLIST`。相对资源为 `init.mp4` 和 `seg/<index>.m4s`。Rust Bridge 支持 HEAD 和分片 Range，`GET archive.mp4` 等待全片完成后按序输出可归档的字节流。客户端通过 `DELETE index.m3u8` 关闭 Bridge 票据。原生客户端不跟随其他地址或重定向。普通 URL 和旧 Blob 仍使用原来的代理与缓存。

**Android 包选择**。目录项提供非空 `variants` 时，宿主按当前进程 ABI 匹配键或 `targetTriple`，从同一变体读取 URL 和 SHA-256。缺少可用变体时跳过该条目，校验失败时保留现有安装。无变体的纯 JS 包仍使用顶层 URL 和摘要。同版基础包可以升级为受信的匹配变体。

**Android 本机原生路径**。手机与平板端与 Rust Bridge 直接复用 6.1 示例。插件声明 `native-addon` 和 5.1 的匹配架构库，例如 `aarch64-linux-android`。必须以预期包 SHA-256 校验安装。旧版安装记录缺少清单和入口脚本摘要时需重新安装或更新。宿主校验清单、脚本、相对路径与库摘要后，在非导出的独立服务进程中检查 ABI 和符号。该进程与应用使用同一 UID，有应用权限，只应安装来自可信发布者的原生插件。未匹配、校验失败或服务不可用时 `await coda.native.isAvailable(ref)` 返回 `false`。

`stream_open` 收到宿主分配的私有 `work_dir`。不传 `initBlob` 时，发布必须使用本宿主已打开、尚未发布的 `streamId` 和相同的 `nativeAddonRef`。初始化段和媒体段只接受 6.2、6.3 规定的确切路径，禁止链接。宿主直接向同一模块发送 6.3 的原生请求，优先处理定位，关闭时释放流目录。此路径无需 JS 拉片回调或 Blob。Android 仅公开原生 `isAvailable` 与 `call`，旧版 `info`、`invoke` 和 `invokeToBlob` 接口由桌面 Rust Bridge 提供。Android 只通过 Binder 传输每次至多 480 KiB 的 JSON 请求和回执，音频始终走工作目录。模块调用阻塞且被取消时可能回收服务进程，未完成的流需重新打开。

**Android 本机纯 JS 兼容路径**。插件可在 JS 实现同名操作，调用自身的 `stream_open` 后提交同一描述符与模块标识。额外在 `initBlob`、已就绪的 `segments[].blob` 和拉片成功回执的 `blob` 提供本沙盒 `coda.media.publishAudio` 或 `finishAudioBlob` 生成的回执对象。路径仍使用表中逻辑名，宿主按回执归属接管文件，不按脚本传入的路径打开磁盘文件。宿主回调 `playback.audio@1.stream_fetch_segment` 和 `stream_close`，请求增加 `moduleId:string`，即发布时的模块标识。Media3 使用本机 HLS 清单。连接远程 Bridge 时使用其原生插件实现。Node Bridge 无原生扩展入口，不声明分段发布能力。

### 6.5 `playback.audio@1.prefetchTrack(req)`

| 字段 | 类型与语义 |
| --- | --- |
| `song` | 必填，队列下一首的完整曲目对象，按 `song.sourceId` 选择已启用来源 |
| `quality` | 可选，下一曲的首选音质 ID 字符串，空串或缺省为自动 |
| 钩子返回值 | 可以返回 Promise，成功返回 `true` 或无返回值，跳过返回 `false`。失败不影响播放 |
| HTTP | `POST /api/playback/prefetch`，JSON 请求体同上，HTTP 200 返回 `{prefetched:boolean}`，未实现、忙、超时或失败时为 `false` |

仅允许预热元数据、连接或短期控制面缓存，禁止调用播放解析、打开流、下载音频、刷新界面或改变队列。预热缓存按账户、来源、曲目和档位隔离，账号变更即失效。客户端在当前曲目稳定播放约 750 毫秒后择一触发，队列无确定下一首时跳过。宿主将预热限制为单路，预算 1500 毫秒。插件要容忍任务取消、重复请求与预热缺失。
