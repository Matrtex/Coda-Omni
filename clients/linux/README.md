# Coda-Omni Linux 纯原生桌面端

基于 **GTK4 + Libadwaita + GStreamer + MPRIS 2 D-Bus** 构建（零 WebView / Electron 套壳），原生融入 GNOME / KDE / Wayland 桌面环境。

## 功能特性
- Libadwaita `Adw.NavigationSplitView` 原生磨砂侧边栏与自适应主窗口
- GStreamer `playbin` 原生无损音频解码与播放队列状态机
- 标准 `org.mpris.MediaPlayer2` D-Bus 媒体集成（系统锁屏、顶栏与硬件媒体键控制）
- 原生透明悬浮桌面歌词窗口与双语 LRC 歌词同步
- 纯净宿主，不内置任何平台插件；对接本地 `@coda-omni/bridge` 加载 `.codaplugin`，同时支持本机离线音频播放

## 安装与运行（Ubuntu / Fedora / Arch）

```bash
# Ubuntu / Debian 依赖示例
sudo apt install python3-gi gir1.2-gtk-4.0 gir1.2-adw-1 gir1.2-gstreamer-1.0 gstreamer1.0-plugins-good gstreamer1.0-plugins-ugly

# 运行原生应用
PYTHONPATH=clients/linux/src python3 -m coda_omni_linux.app

# 运行核心回归测试（跨平台无需 GUI）
PYTHONPATH=clients/linux/src python3 -m unittest discover -s clients/linux/tests -v
```
