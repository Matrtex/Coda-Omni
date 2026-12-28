# Coda-Omni Windows x64

本分支支持 [Windows 和 Android](../../README.md#支持平台)。Windows x64 提供 Full 离线安装包。播放器与安装器使用 Rust 和 Win32 开发，界面采用 Direct2D、DirectWrite、D3D11 和 DirectComposition。构建过程复用 WPF 工程的品牌、矢量路径和原始材质参数。首次安装即可离线播放本地文件，在线音源由用户从独立插件源按需安装。

## 安装、更新与卸载

- 双击 `Coda-Omni-<版本>-Windows-x64-Full-Setup.exe`，选择安装目录和快捷方式。若已有安装记录，升级到原目录。已安装的播放器和 Bridge 文件与包内一致时，可在运行中重装。需要替换时，安装向导会请求同一登录会话、安装路径和登记摘要均匹配的播放器保存并退出。安装结束前请勿重开播放器。若仍提示文件占用，请在通知区域右键选择“退出”，关闭其他占用程序后在原向导点“重试”。静默安装不会主动请求退出。
- 安装器先核验压缩载荷和文件摘要，再替换程序文件。遇到可捕获的写入错误时会尝试回滚。从没有文件清单的旧版升级时，安装成功后会移除与官方 SHA-256 一致的旧卸载器。其余被替换的旧文件会保留备份，保存在安装目录的 `.coda-legacy-*` 下，检查后可自行清理。
- 新版卸载器只保留原生程序自身，按安装清单移除应用，保留已修改文件、个人曲库和用户配置。可从 Windows 已安装应用页卸载。
- Windows 应用更新统一使用完整离线安装包（`Coda-Omni-<版本>-Windows-x64-Full-Setup.exe`），不再生成、上传或下载 `.codadelta` 差异包；同时保留应用内自动检查、SHA-256 校验、静默覆盖升级、`coda-manifest.json` 兼容清单与失败回滚。
- 静默升级支持 `/SILENT /RESTART /DIR="安装目录"`。卸载支持 `/UNINSTALL /SILENT`。仅验证可使用 `/VERIFY="已有空目录"`。

启动时会检查已安装插件的版本。窗口可见期间约每 30 分钟检查一次，最小化或收入托盘时暂停，恢复窗口后按需补查。发现新版时，侧栏显示「插件更新」和数量。悬停可看版本差异，点击进入「音乐平台」后可自行选择更新。提醒只在应用内显示，不会自动安装插件。

## 运行架构

- `core/native` 通过 Rust 库静态链接到播放器，另保留 C 接口。Symphonia 解码，CPAL 通过 WASAPI 输出。支持本地文件和本机桥接票据的 Range 音频流。格式、设备或网络流不兼容时回退到系统播放器。逐字、翻译和普通歌词在本机解析。
- `core/library` 使用 SQLite 索引已导入文件，后台分批读取标签和歌词。重新导入目录可发现新文件，暂时离线的磁盘保留已有记录。搜索在关键词或数据发生变化时更新命中列表，只绘制可见行。
- [`server/bridge-rs`](../../server/bridge-rs) 是独立进程中的统一本地网关，使用 QuickJS 隔离插件。搜索、授权、播放票据与云同步遵循 [Bridge API 契约](../../docs/bridge-api-contract.md)。客户端先展示本地内容，主页推荐和搜索按平台逐步返回。云端歌单先取摘要，手动同步时获取完整资料库。首次安装、缓存失效和会话恢复可能需要立即启动插件。
- 封面代理只缓存可复用的公开图片。并发的不同解码尺寸共享一次原图读取。切歌取消旧请求，打开评论面板时再读取评论。

## 性能、缓存与诊断

- **液态玻璃**　播放器复用静态图层与模糊纹理，按变化区域更新，避免静止画面持续占用 GPU 和 CPU。可在设置中降低动画帧率，或开启「节能玻璃模式」使用轻量磨砂。
- **音频缓存**　已播的非试听在线音轨默认启用磁盘缓存，重播时优先读取本机文件。超过容量时按 LRU 顺序淘汰，缓存损坏时回退在线流。上限可选 256 MB、512 MB（默认）、1 GB 或 2 GB，支持关闭和清空。
- **离线诊断**　在「设置与关于 → 诊断与日志」点击「导出诊断日志」。播放器会在本机生成脱敏的 `CodaOmni-Diagnostics-*.txt`，其中可包含本地网关日志。分享前请检查内容。

## 开发和验证

依赖要求见 [构建说明](../../docs/BUILD.md)。在仓库根目录运行以下命令。

```powershell
python tools/build_windows.py --test --out-dir "$env:TEMP/coda-release"
python tools/build_native_lab.py --out-dir "$env:TEMP/coda-test"
```

第一条命令生成正式版 `CodaOmni.exe` 的 Full 安装包，第二条以相同源码生成[隔离试用版 `CodaNativeLab.exe`](NativeLab/README.md)。新建的测试版使用独立目录和安装登记，详见 [升级与回归](../../docs/WINDOWS_MIGRATION.md)。正式打包固定使用 Windows x64 MSVC 目标并静态链接 VC 运行库。真实设备的音频输出测试需要可用的默认音频设备，可在本机单独执行。

```powershell
cargo test --locked --manifest-path core/native/Cargo.toml -- --include-ignored
```
