# Coda-Omni 插件兼容协议规范

## 1. 宿主纯净红线
- Coda-Omni 任何版本均**不内置、不预置、不发布、不分发**任何第三方商业音乐平台插件或插件源地址。
- 宿主仅提供干净室实现的隔离沙盒运行时，兼容用户自行准备的标准 `.codaplugin`（格式 1）安装包及洛雪音乐自定义音源脚本（`globalThis.lx`）。

## 2. 兼容的 `.codaplugin`（格式 1）宿主 API
| 命名空间 | 能力说明 | 安全隔离 |
| --- | --- | --- |
| `coda.sources` | `register(def)`、`error(code, message, details)` | 仅允许注册 `plugin.json` 中声明的 `sources[].id` |
| `coda.net` | `fetch(url, init)`、独立 `cookies` 罐、`multipart` | 强校验 `net` 权限与 `hosts` 域名白名单 |
| `coda.crypto` | `md5`/`sha1`/`sha256`/`sha512`/`hmac`/`aes`/`des`/`tripleDes`/`rsa`/`randomBytes`/`uuid` | 宿主原生加速，支持裸模数 RSA-65537 无填充加密 |
| `coda.codec` | `utf8`/`base64`/`hex`/`latin1`/`zlib`/`gzip`/`concat` | 宿主原生字节编解码与压缩解压 |
| `coda.storage` | 隔离键值存储（JSON） | 单插件上限 4 MB，需声明 `storage` 权限 |
| `coda.secrets` | 凭据槽位读写 | 仅允许访问 `plugin.json` 的 `secrets[]` 白名单槽位 |
| `coda.i18n` / `coda.log` | 本地化文本插值与分级日志 | 归集至插件中心运行日志面板 |

## 3. 插件包结构校验
- 必须包含有效 `plugin.json`（`coda: 1`、合规 `id`、`version`、安全的相对 `.js` 入口 `main`、非空 `sources`）。
- 上传或 URL 安装时自动校验 ZIP 路径安全（阻断路径穿越）并计算/比对 SHA-256 摘要。
- 各 `sources[]` 条目可声明 `profile`（`qualities`、`defaultQuality`、`supportsQualitySwitch`、`playback`、`lyrics`、`browse`），`playback.audio@1` 可选实现 `getTrackQualities(song)` 返回单曲音质数组，也可用对象的 `qualities` 或 `items` 字段提供。宿主保留插件顺序、标识和不可用原因。查询失败或没有有效档位时仅使用当前音源的 `profile.qualities`，两者均为空时不生成切换菜单。无法获取合法完整流时应返回或抛出带标准错误码的结构化错误，宿主默认严格保持原来源不自动换源。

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

### 4.1 可选的隔离登录 Cookie 捕获

宿主也可以在插件声明 `webLoginCookie` 时，直接在独立临时 WebView2 中打开平台官方登录页，并在登录完成后读取插件明确列出的 Cookie。该方式不依赖 MusicKit，也不要求插件提供授权回调页；它只适用于登录页本身无法通过回调返回会话凭据的插件。

```js
const auth = {
  webLoginUrl: 'https://example.org/login',
  webLoginCookie: {
    loginUrl: 'https://example.org/login',
    cookieUrl: 'https://example.org/',
    cookieNames: ['media-user-token'],
    allowedOrigins: ['https://accounts.example.org'],
  },
};
```

- `loginUrl` 和 `cookieUrl` 必须是绝对 HTTPS 地址；`allowedOrigins` 用于允许登录流程中的受信任跳转来源，最多 16 个，每个必须是 HTTPS 来源。
- `cookieNames` 最多 4 个，只允许 ASCII 字母、数字、`_`、`-`、`.`；宿主只会在 `cookieUrl` 对应的隔离会话中查找这些名称，命中后以 `name=value` 形式交给现有 `auth/cookie` 校验。
- 窗口使用独立的临时用户数据目录，不读取用户日常浏览器资料，不注入脚本，不读取未声明的 Cookie，不把凭据写入日志。登录页的来源限制为 `loginUrl`、`cookieUrl` 和 `allowedOrigins` 的精确来源。
- 同时声明 `webLoginAuthorizeUrl` 与 `webLoginCookie` 时优先使用既有授权回调流程。两种方式都要求插件实现 `validate` 与 `restoreSession`。
