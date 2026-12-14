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
