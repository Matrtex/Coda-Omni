# Coda-Omni NativeLab · Windows x64

这个目录同时构建正式播放器与隔离测试版。默认构建使用正式产品身份和版本号，详见 [Windows 迁移说明](../../../docs/WINDOWS_MIGRATION.md)。本文下面的安装步骤只适用于启用 `native-lab` 特性的独立测试版。首次运行测试版显示空的本地资料库。

本分支支持 [Windows 和 Android](../../../README.md#支持平台)。Windows 版使用 Rust 与 Win32，正式版主程序为 `CodaOmni.exe`，独立试用版为 `CodaNativeLab.exe`。

## 播放与渲染

- Direct2D 和 DirectWrite 绘制界面与文字，D3D11 和 DirectComposition 处理液态玻璃与图层合成。复用静态画面、局部更新和按需唤醒可降低空闲 CPU 与 GPU 占用。设置支持节能玻璃和动画帧率调节。
- [`core/native`](../../../core/native) 负责音频解码和输出，[`core/library`](../../../core/library) 管理 SQLite 曲库。两个库静态链接到播放器。
- [`bridge-rs`](../../../server/bridge-rs) 作为统一本地网关运行 QuickJS 插件沙盒。平台授权、检索、播放票据、歌单云同步与收藏回写见 [Bridge API 契约](../../../docs/bridge-api-contract.md)，具体支持范围由插件决定。

## 安装与试用

- 使用带 NativeLab 名称的 Full 离线安装包。默认位置为 `%LOCALAPPDATA%\Programs\Coda-Omni NativeLab`。安装向导使用当前用户自己的卸载项、开始菜单目录和桌面快捷方式。首次安装请选择空目录。
- 也可以在已解包的 app 目录双击 `CodaNativeLab.exe`。请将同目录的 `coda-bridge.exe` 一起保留。两种启动方式共享测试版用户资料，使用时只开一个实例。
- 此包未做数字签名。播放器数据保存在 `%LOCALAPPDATA%\CodaNativeLab`。测试版卸载后会保留个人数据。正式版和测试版各自维护曲库及插件登录状态。
- 如需试验迁移，先在空曲库的「设置与关于」中选择「从旧版目录导入资料」，指定旧版资料目录的副本。迁移器读取本地索引、待导入清单、本地收藏、歌单、历史和部分偏好，只向测试版写入。旧版在线记录、插件和授权不随此操作迁移。
- 导入自己的本地文件、目录或静音测试文件后，可以关闭再运行，验证列表顺序、收藏、歌单及进度恢复。导入不会自动播放。音频格式支持取决于 Rust 和系统解码器。
- 外部音乐源需自行选择可信插件。网页授权需要系统已安装的 WebView2 Runtime 和插件运营方提供可用的授权配置。测试包不提供平台密钥、账号或音乐。只在确认信任插件的情况下授权。退出账号、切换身份和卸载会清理相应声源的本机在线条目。临时断连、停用和插件升级保留收藏与列表。

## 操作

| 入口 | 行为 |
| --- | --- |
| Ctrl + O 或拖放 | 导入本地音乐，也可以拖入目录 |
| Ctrl + K、Ctrl + F、左侧搜索 | 搜索曲目或浏览专辑墙 |
| 右上角三个圆点 | 悬停展开设置、深浅主题和窗口操作 |
| 左下角两个图标 | 导入音乐、切换桌面歌词 |
| 空格、左右方向键 | 播放或暂停、上一首或下一首 |
| 播放条、回车 | 切换沉浸播放页 |
| 歌词、顶部抓手 | 点歌词定位，向下拖动抓手退出舞台 |
| Esc | 关闭弹层、收起舞台或返回上一页 |
| 插件中心 | 选择外部源、导入插件、管理登录与更新 |

## 缓存与排障

在「设置与关于 → 音频缓存」查看已播音轨的磁盘占用。非试听音轨重播时优先读缓存，默认上限 512 MB，超限时按 LRU 顺序淘汰。可清空缓存或关闭缓存功能。

在「诊断与日志」选择「导出诊断日志」生成离线脱敏报告。网关未启动时仍可导出本机播放器日志。报告不会自动上传。

## 开发验证

在仓库根目录运行下列命令。依赖 Windows SDK、MSVC、Rust、Python 3.11 以上版本和 Node.js。构建脚本从 `../CodaOmni.Windows/` 读取品牌图、矢量图标表及玻璃着色器。输出目录需为新目录。

```powershell
npm run check
cargo test --manifest-path clients/windows/NativeLab/Cargo.toml --features native-lab
cargo clippy --manifest-path clients/windows/NativeLab/Cargo.toml --tests --features native-lab -- -D warnings
python tools/build_native_lab.py --out-dir clients/windows/NativeLab/target/full-check
```

安装器的 native-lab 特性只用于测试版。构建步骤自动执行完整解包与基于旧目录的增量恢复，逐文件比较 SHA-256。默认的正式版打包流程保持独立。
验证范围见 [迁移审计](AUDIT.md) 和 [液态玻璃对照](GLASS.md)。
