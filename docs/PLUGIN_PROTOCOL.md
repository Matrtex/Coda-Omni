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

### 3.1 Web 端订阅播放

需要用平台播放器处理会员权限的插件可声明 `ui.web` 权限，在音源的 `profile.playback.webPlayer` 配置 `embedOrigin` 和 `openOrigin`。两者均为独立的 HTTPS 来源，仅使用默认端口，主机名必须明确列入 `hosts`。前者用于内嵌播放器，后者用于在新标签页打开曲目。只允许用户主动打开已启用音源的播放器。

曲目提供 `data.webPlayerPath`，例如 `/region/album/10?track=20`。路径段仅含字母、数字、下划线或短横线，可附一个字母键名、数字值的查询参数。请勿包含凭据或私人标识。播放器独立管理登录和播放，关闭时卸载。宿主不向其传递会话，也不将页面地址当作音频流。原有 `getAudioSource` 的试听应继续返回 `isTrial: true`。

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
