# Coda-Omni Windows x64

Windows 只发布 Full 离线安装包。安装向导使用 Rust 和 Win32，播放器随附一套 .NET 10 Desktop Runtime。WPF 负责界面和 HLSL 动效。首次安装即可离线播放本地文件，在线音源由用户从独立插件源按需安装。

## 安装、更新与卸载

- 双击发行页中的 `Windows-x64-Full-Setup.exe`，选择安装目录和快捷方式。若已有安装记录，升级到原目录。手动升级前请退出托盘中的应用。
- 安装器先核验压缩载荷和文件摘要，再替换程序文件。遇到可捕获的写入错误时会尝试回滚。从没有文件清单的旧版升级时，安装成功后会移除与官方 SHA-256 一致的旧卸载器。其余被替换的旧文件会保留备份，保存在安装目录的 `.coda-legacy-*` 下，检查后可自行清理。
- 新版卸载器只保留原生程序自身，按安装清单移除应用，保留已修改文件、个人曲库和用户配置。可从 Windows 已安装应用页卸载。
- 首个 Full 版本使用完整包更新。后续更新根据已安装清单和文件摘要选择差异数据，基线不符时下载完整包。差异数据用于同一个 Full 版本的升级，无需用户另选发行渠道。
- 静默升级支持 `/SILENT /RESTART /DIR="安装目录"`。卸载支持 `/UNINSTALL /SILENT`。仅验证可使用 `/VERIFY="已有空目录"`，增量验证另传 `/BASE="旧版程序目录"`。

启动时会检查已安装插件的版本。窗口可见期间约每 30 分钟检查一次，最小化或收入托盘时暂停，恢复窗口后按需补查。发现新版时，侧栏显示「插件更新」和数量。悬停可看版本差异，点击进入「音乐平台」后可自行选择更新。提醒只在应用内显示，不会自动安装插件。

## 运行架构

- `core/native` 提供 Rust 共享库和 C 接口。Symphonia 解码，CPAL 通过 WASAPI 输出。支持本地文件和本机桥接票据的 Range 音频流。格式、设备或网络流不兼容时回退到系统播放器。标准 LRC 通过共享核心解析，其他歌词格式继续由 Windows 解析器处理。
- `core/library` 使用 SQLite 索引已导入文件，后台分批读取标签和歌词。重新导入目录可发现新文件，暂时离线的磁盘保留已有记录。本地查询一次最多返回 200 条。
- `server/bridge-rs` 运行独立的 Rust + QuickJS 插件沙盒。客户端先展示本地内容，主页推荐和搜索按平台逐步返回。云端歌单先取摘要，手动同步时获取完整资料库。首次安装、缓存失效和会话恢复可能需要立即启动插件。
- Windows 只对可复用的公开封面使用桥接缓存。并发的不同解码尺寸共享一次原图读取。切歌取消旧请求，打开评论面板时再读取评论。

## 开发和验证

依赖要求见 [构建说明](../../docs/BUILD.md)。在仓库根目录运行以下命令。

```powershell
python tools/build_windows.py --test --out-dir "$env:TEMP/coda-release"
dotnet run --project clients/windows/CodaOmni.Windows/CodaOmni.Windows.csproj -c Release -p:NativeRelease=x86_64-pc-windows-msvc/release
```

普通开发构建默认查找各 Rust 工程的 `target/release`。正式打包固定使用 Windows x64 MSVC 目标并静态链接 VC 运行库。真实设备的音频输出测试需要可用的默认音频设备，可在本机单独执行。

```powershell
cargo test --locked --manifest-path core/native/Cargo.toml -- --include-ignored
```
