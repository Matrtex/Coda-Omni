"""Linux 原生 GTK4 设置与关于页面：提供版本信息、在线检查更新、安装包获取与零重启音源配置热更新。"""

from __future__ import annotations

import webbrowser
from typing import Any


def build_settings_page(Gtk: Any, app: Any) -> Any:
    page = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)

    title = Gtk.Label(label='设置与关于', xalign=0)
    title.add_css_class('coda-page-title')
    page.append(title)

    subtitle = Gtk.Label(
        label='Coda-Omni Linux 原生端（GTK4 + Libadwaita + GStreamer，零 WebView 高性能架构）',
        xalign=0,
    )
    subtitle.add_css_class('coda-subtitle')
    page.append(subtitle)

    app.update_status_label = Gtk.Label(
        label='当前版本 v0.1.1 · 点击「检查更新」检测最新 .deb 安装包与热更新',
        xalign=0,
        wrap=True,
    )
    page.append(app.update_status_label)

    btn_row = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
    check_btn = Gtk.Button(label='检查更新')
    check_btn.add_css_class('coda-pill-primary')

    hot_btn = Gtk.Button(label='热更新音源配置')
    hot_btn.add_css_class('coda-pill-ghost')

    release_btn = Gtk.Button(label='前往发行页面')
    release_btn.add_css_class('coda-pill-ghost')
    release_btn.connect('clicked', lambda _b: webbrowser.open('https://github.com/Matrtex/Coda-Omni/releases'))

    def on_check_update(_btn: object) -> None:
        info = app.bridge.check_update(platform='linux', current_version='0.1.1')
        msg = str(info.get('message') or '当前已是最新版本 v0.1.1')
        app.update_status_label.set_text(msg)
        if info.get('hasUpdate') and info.get('assetUrl'):
            webbrowser.open(str(info['assetUrl']))

    def on_hot_refresh(_btn: object) -> None:
        msg = app.bridge.hot_refresh()
        app.update_status_label.set_text(msg)
        app.refresh_bridge()

    check_btn.connect('clicked', on_check_update)
    hot_btn.connect('clicked', on_hot_refresh)

    for btn in (check_btn, hot_btn, release_btn):
        btn_row.append(btn)
    page.append(btn_row)

    about = Gtk.Label(
        label='关于 Coda-Omni：开源非商业跨全平台原生音乐客户端 · 许可证 PolyForm Noncommercial 1.0.0。',
        xalign=0,
        wrap=True,
    )
    about.add_css_class('coda-subtitle')
    page.append(about)
    return page
