# 问题跟踪

## Windows 原生端 · 洛雪自定义音源

关联 [Issue #53](https://github.com/Matrtex/Coda-Omni/issues/53)。原帖后续确认使用 Android 0.1.7，Windows 截图反映的是高级选项只有通用插件入口。此项处理 Windows 端的导入、注册和播放，不涉及微信登录或歌单同步。

### 使用和边界

在「音乐平台 → 高级选项 → 洛雪自定义音源 · LX」选择本地 JS 或输入公网 HTTPS 脚本直链。首次使用须确认第三方插件说明。列表显示脚本名称、版本、平台码和状态，可启停或删除。重新启动时从本机副本恢复，不保存下载链接或自动拉取更新。内容相同的脚本使用同一个标识。删除只移除本机副本。

LX 用于补充已有插件的曲目播放地址。搜索、列表、授权和歌词仍由普通插件提供。原插件可播放时优先使用它。Windows 独立开启 LX 回退，不打开跨平台搜索。明确的账号、版权、地区、付费、DRM 限制和试听保留原结果。LX 票据在脚本停用或删除后失效，LX 音频不写入普通插件的持久缓存。

- 参考 [LX Desktop 接口](https://github.com/lyswhut/lx-music-desktop/blob/master/src/main/modules/userApi/renderer/preload.js)、[LX Mobile 接口](https://github.com/lyswhut/lx-music-mobile/blob/master/android/app/src/main/assets/script/user-api-preload.js) 与本项目 Android 的 `e2c65bb`。Windows 报告 `env=desktop`、`version=2.0.0`。支持同步或异步 `inited`、`on(request)` 和 `musicUrl`，接受字符串或含 `url` 的对象。不会显示脚本的更新提示。
- 平台按 `data.lxSource`、顶层 `lxSource`、来源标识依次选择，常见插件标识转换为 LX 平台码。只向脚本提供曲目公开字段。按声明的 `qualitys` 选档，也接受 `qualities`。缺少音质声明时兼容旧脚本，默认尝试 320k。最高可用依次尝试 flac24bit、flac、320k、192k、128k，分别对应 hires、lossless、exhigh、higher、standard。手动切换只请求目标档位。
- 仅支持非空且不超过 2 MiB 的 UTF-8 脚本。每个脚本单独运行 QuickJS，最多安装 32 个、同时启用 8 个。内存上限 48 MiB，初始化 4 秒，单次解析 8 秒，整轮 LX 尝试 10 秒。脚本的计时和网络异步调用每轮合计最多 16 次。
- 在线导入限公网 HTTPS，下载限 12 秒。脚本网络接口支持公网 HTTP(S) GET、HEAD、POST，支持文本、JSON 和普通表单，禁传账号认证头。导入和脚本请求直连并校验 DNS 与重定向。依赖系统代理才能访问的地址、内网服务、二进制或 multipart 请求、Node、DOM、文件系统、宿主凭据和移动端专用扩展可能无法使用。只导入可信脚本，脚本可向公网发送收到的曲目信息。

### 回归方法

- 在仓库根目录运行 `npm run check`，分别对 `server/bridge-rs` 和 `clients/windows/NativeLab` 运行 `cargo test --locked`。
- 将 `TEST_LAB_BRIDGE` 设为配套 Bridge 绝对路径，在 NativeLab 目录运行 `cargo test lx_ -- --ignored --test-threads=1 --nocapture`。需要 Windows 音频设备和 D2D，设置 `CODA_QA_FRAMES` 可保存隐藏窗口截图。用临时目录、自制插件和 16 秒静音 WAV 验证从搜索、解析、票据到原生播放进度，再检查音质切换、重启、重复导入、启停和删除。
- 默认走本地文件。将同一份测试脚本按 UTF-8 和 LF 原样托管到可信 HTTPS 测试站点后，可通过 `TEST_LAB_LX_URL` 重跑。此次 URL 验证用单独构建的测试 Bridge，仅在该构建中指定本机测试站点的 DNS 和临时证书。分发包不含测试证书或地址例外。未运行 Issue 中的第三方脚本。
