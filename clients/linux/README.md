# Coda-Omni Linux 纯原生桌面端

本分支支持 [Windows 和 Android](../../README.md#支持平台)。此目录保留 Linux 桌面参考实现，可独立构建与测试。

基于 **GTK4 + Libadwaita + GStreamer + MPRIS 2 D-Bus** 构建（零 WebView / Electron 套壳），原生融入 GNOME / KDE / Wayland 桌面环境，并与全平台统一深浅双套液态玻璃配色体系及核心交互。

## 功能特性

- Libadwaita `Adw.NavigationSplitView` 原生磨砂侧边栏、统一烟熏黑曜石 / 瓷白双主题与水平轮播货架
- GStreamer `playbin` 原生音频解码与四态播放模式队列
- 正在播放页通过 `/api/playback/qualities` 获取单曲音质，保留插件顺序、自定义标识与不可用原因。查询失败或没有有效档位时仅使用同一音源的 `profile.qualities`。未声明档位、禁止切换或播放本地文件时仅显示音质信息。
- 标准 `org.mpris.MediaPlayer2` D-Bus 媒体集成（系统锁屏、顶栏与硬件媒体键控制）
- 原生透明悬浮桌面歌词窗口、多格式逐字/双语歌词解析（LRC / YRC / TTML）与评论总数展示
- 对接 [`bridge-rs` 本地网关](../../docs/bridge-api-contract.md)，按需安装外部插件，支持本机离线音频播放与一键 `.deb` 打包

## 安装与运行（Ubuntu / Fedora / Arch）

```bash
# Ubuntu / Debian 依赖示例
sudo apt install python3-gi python3-pil gir1.2-gtk-4.0 gir1.2-adw-1 gir1.2-gstreamer-1.0 gstreamer1.0-plugins-good gstreamer1.0-plugins-ugly

# 运行原生应用
PYTHONPATH=clients/linux/src python3 -m coda_omni_linux.app

# 运行核心回归测试（跨平台无需 GUI）
PYTHONPATH=clients/linux/src python3 -m unittest discover -s clients/linux/tests -v
```
