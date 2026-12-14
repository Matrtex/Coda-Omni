# 安全策略 / Security Policy

## 1. 安全模型设计
- **插件沙盒隔离**：`@coda-omni/bridge` 在独立的 `node:vm` 上下文中执行插件脚本，不暴露 Node.js 的 `require`、`fs`、`process` 或子进程能力。
- **域名白名单（Host Allowlist）**：`coda.net.fetch` 严格校验 `plugin.json` 声明的 `hosts` 规则，阻断未授权外链请求。
- **ZIP 路径穿越防护**：解包 `.codaplugin` 安装包时强制校验并归一化路径，拒绝任何 `..` 或绝对路径释放，支持安装前 SHA-256 完整性校验。
- **代理 SSRF 防护**：本地音频与封面代理接口（`/api/proxy/audio`、`/api/proxy/image`）自动拒绝环回地址与私有局域网 IP 段（`localhost`、`127.0.0.0/8`、`10.0.0.0/8`、`169.254.0.0/16`、`172.16.0.0/12`、`192.168.0.0/16`）。

## 2. 安全漏洞反馈
如你发现沙盒逃逸、SSRF 绕过、路径穿越或其他安全问题，请勿直接在公开 Issue 披露利用细节，请通过 GitHub Security Advisory（Private Vulnerability Reporting）联系维护者。
