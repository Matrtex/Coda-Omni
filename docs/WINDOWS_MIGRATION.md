# Windows 原生迁移与验收

## 构建和试用

Windows x64 只提供 Full 离线包。正式构建使用 `clients/windows/NativeLab` 下的 Rust 工程，主程序静态链接曲库和音频引擎，独立的 `coda-bridge.exe` 运行用户安装的插件。构建时读取原版图标、矢量路径和材质源码。安装包省去 WPF、CLR 和配套程序集。离线本地播放无需插件。在线授权页仍依赖系统提供的浏览器能力。

| 入口 | 应用数据和安装行为 |
| --- | --- |
| `tools/build_windows.py` | 正式产品身份。沿用已登记的安装目录，设置与新曲库位于 `%LOCALAPPDATA%\CodaOmni\Windows`，复用 `%APPDATA%\CodaOmni\bridge-data`。 |
| `tools/build_native_lab.py` | 同一源码的隔离试用包。独立的安装记录与 `%LOCALAPPDATA%\CodaNativeLab` 数据目录，不自动导入正式资料，不执行正式通道更新。已有试用数据会沿用。 |

先运行隔离包目录中的 `app\CodaNativeLab.exe`，保留同目录的 Bridge。拖入本地目录后，可试用搜索、专辑墙、封面流、播放舞台和桌面歌词。正式通道安装会替换已安装的旧版，测试时请先退出旧程序和托盘。安装包与应用通过文件摘要校验更新。签名及系统信誉提示需要独立验证。

## 旧版资料与恢复

1. 正式通道首次启动从 `%LOCALAPPDATA%\CodaOmni` 读取旧设置、曲库、收藏、自建歌单和播放记录。保留旧文件，在新目录建索引。支持带 BOM 的 JSON 和包含未合并 WAL 记录的 SQLite 快照，同名歌单通过后缀区分。导入中断后会重试，阻止用空会话覆盖失败的迁移。
2. 在线收藏和自建歌单只保存来源、曲目标识与展示元数据。播放时重新取得票据。没有可靠归属的云端数据需在对应账号重新同步。临时地址、口令、网页 Cookie 和播放票据不写入曲库。插件账号和代理配置由 Bridge 管理。
3. 保留 WPF 源文件作为对照。旧版不会读取新版新增的资料，降级前应备份两个本地资料目录和共享的 Bridge 目录。桌面歌词的旧坐标按系统 DPI 换算，混合 DPI 环境下可能需要重新拖动。
4. 安装器按用户权限写入 HKCU 和快捷方式，不更改音频文件关联。升级和卸载遇到占用时共用 12 秒等待预算，预检失败会停止。清单内的未修改旧文件可回收，用户改动与无关文件保留。回滚覆盖可捕获的错误，断电恢复需单独验证。

## 历史回归清单

对照 [GitHub 发行记录](https://github.com/Matrtex/Coda-Omni/releases) 至 [v0.1.16](https://github.com/Matrtex/Coda-Omni/releases/tag/v0.1.16) 及对应合并记录。范围为 Windows 和共享引擎，移动端特有行为由各端单独验证。表中列出已有自动化覆盖的重点，实机操作仍需按下节复核。

| 对照项 | 已覆盖场景 | 测试入口 |
| --- | --- | --- |
| #1、#5、#6、#30 | 纯插件、品牌图标 7 档、48 个矢量路径、独立授权回调和密码框清空 | 构建脚本、`glyphs`、`signin`、`online::tests` |
| #3、#11、#33、#37 | 歌词逐字进度、长句折行、拖动和偏移、桌面歌词穿透与锚点 | `stage::tests`、`desktop::tests`、`motion` |
| #4、#7、#23、#26、#35 | 音量、进度拖动、玻璃取景、双主题、银盐颗粒、窗口阴影、主题过渡、加载提示 | `slider`、`widgets`、`gpu::tests`、`pages::spinner` |
| #13、#15、#35、#40 | 流式搜索与返回、空搜索、热搜焦点、专辑墙、封面流倒影与翻转 | `online::cache`、`wall::tests`、`flow::tests`、`pages` |
| #27 | SQLite 迁移、WAL、同名歌单、损坏数据保护、文件占用和卸载回滚 | `media`、`core/library`、`Installer` |
| #41、#47 | 按需音质、失败保留原流、暂停及进度、清队列取消未完成请求 | `online::quality`、`media`、Bridge 播放取消测试 |
| #42、#49 | 切号、延迟页丢弃、非对齐游标、模拟 1,051 首喜欢歌曲、歌手 ID、空 APP1 封面 | `online::tests`、`online::pages`、`online::session`、`covers` |
| #43、#44、#45 | 插件按包去重、可见时检查、过期缓存不提示、托盘静默和调音 | `online::updates`、`platform::tray` |

### 连续曲率与渲染

- 以 [IosSquircleGeometry.cs](../clients/windows/CodaOmni.Windows/Services/Platform/IosSquircleGeometry.cs) 为基准，[Direct2D 路径](../clients/windows/NativeLab/src/paint/contour.rs) 与 [玻璃着色器](../clients/windows/NativeLab/src/gpu/effects.hlsl) 使用同组参数。每角三段三次贝塞尔，直边过渡最长为半径的 1.6 倍。短边空间不足时平滑收至胶囊。常规窗口采用 24 DIP 半径、10 DIP 投影留白，最大化时去除圆角和阴影。
- 四角像素测试同时覆盖底色、封面裁剪与描边。窗口、卡片、托盘和桌面歌词复用轮廓，每个绘制上下文最多缓存 256 个形状。玻璃仅取应用内背景层，独立浮窗合成半透明材质，不采集桌面。
- 无变化时跳过主窗呈现，最小化或隐藏约一秒后释放主场景。专辑墙自动巡航、播放进度与桌面歌词仍可产生绘制。按实际时间推进动画，图形初始化或绘制失败可尝试 WARP 软件渲染。

### 音频与进程

- 音频回调使用环形缓冲和原子状态，预加载 MMCSS 接口。设备失效和无回调超时在控制线程处理，恢复有次数和时间上限。模拟设备测试覆盖采样率变化、暂停拖动和停止。默认输出设备的静音测试需单独运行。
- 子进程在创建时加入 Job Object，系统分配回环端口。桌面控制请求带有每次启动独立的会话头。无头音频流仅接受有效短期票据。拒绝携带 Origin 的请求。封面和音频传输二进制内容。新 Bridge 在资料目录持锁，旧版进程无法识别新锁。
- 正式版沿用系统代理环境和插件源引导配置。桌面更新校验官方发行路径、版本、长度和 SHA-256，不继承自定义更新仓库地址。

## 复现

按 [构建说明](BUILD.md) 安装依赖。在 Windows 仓库根目录执行，输出目录使用新路径。

```powershell
npm run check
cargo test --locked --manifest-path server/bridge-rs/Cargo.toml
python tools/build_windows.py --test --out-dir clients/windows/NativeLab/target/full-qa
python tools/build_native_lab.py --out-dir clients/windows/NativeLab/target/isolated-qa
```

第一条打包命令会运行真实 Bridge 与本地模拟插件联调。两个包都校验 PE 依赖、品牌图标、完整解包和差分重建。Windows 托管 CI 另行下载固定摘要的 v0.1.16 Full，检查覆盖安装、重复安装、新装、卸载、快捷方式、HKCU 和用户文件保留。

带桌面、图形设备和静音素材的环境可继续运行以下检查。`CODA_SILENT_QA` 指向解压后的 193 首静音测试曲库目录，`CODA_QA_FRAMES` 指向独立输出目录。应先设置这两个环境变量。使用 `CODA_LAB_WARP=1` 可重复软件渲染测试。

```powershell
$env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS = '-C target-feature=+crt-static'
$env:TEST_LAB_BRIDGE = (Resolve-Path server/bridge-rs/target/x86_64-pc-windows-msvc/release/coda-bridge.exe).Path
cargo test --locked --manifest-path clients/windows/NativeLab/Cargo.toml --target x86_64-pc-windows-msvc -- --include-ignored --test-threads=1
```

## 实机复核

- 在 100% 和 150% 的显示器间移动窗口，检查中文候选框、预编辑、选择、清空、贴边最大化与还原，悬停最大化按钮检查 Windows 11 布局菜单。歌词和歌名沿用原版展示与拖动行为，不提供任意文本选区。
- 用触控板小幅滚动热词、长列表和歌词，在 120/144 Hz 屏幕上观察动画和拖拽。比较静止、巡航、播放、托盘四种状态的功耗。在远程桌面和虚拟机上检查显示恢复。
- 用蓝牙和 USB 设备执行切换、断开、休眠唤醒。分别在播放和暂停中拖动、切换音质并记录结果。用获授权的外部账号复核登录、分页、收藏、注销和重装后的隔离。
- 在独立 Windows 账户验证实际安装向导、签名和安全软件信誉提示，确认原业务资料和用户自建文件均保留。
