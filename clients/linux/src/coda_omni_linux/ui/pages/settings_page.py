"""Linux 原生 GTK4 设置与关于页面：提供网络代理热生效配置、版本信息、在线检查更新与零重启音源配置热更新。"""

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

    # 1. 网络与代理功能区
    proxy_title = Gtk.Label(label='网络与代理（智能分流 · 无需重启立即生效）', xalign=0)
    proxy_title.add_css_class('coda-section-title')
    page.append(proxy_title)

    proxy_state = app.bridge.get_network_proxy()
    proxy_cfg = dict(proxy_state.get('config') or {})
    proxy_status = Gtk.Label(
        label=f"当前生效：{proxy_state.get('effectiveProxy') or '直连模式'}",
        xalign=0,
        wrap=True,
    )
    page.append(proxy_status)

    proxy_form = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
    host_entry = Gtk.Entry(placeholder_text='代理主机（如 127.0.0.1）')
    host_entry.set_text(str(proxy_cfg.get('host') or '127.0.0.1'))

    port_entry = Gtk.Entry(placeholder_text='端口（如 7890）')
    port_entry.set_text(str(proxy_cfg.get('port') or 7890))
    if hasattr(port_entry, 'set_width_chars'):
        port_entry.set_width_chars(8)

    btn_sys = Gtk.Button(label='跟随系统')
    btn_sys.add_css_class('coda-pill-ghost')
    btn_custom = Gtk.Button(label='保存自定义代理')
    btn_custom.add_css_class('coda-pill-primary')
    btn_direct = Gtk.Button(label='直连')
    btn_direct.add_css_class('coda-pill-ghost')
    btn_test = Gtk.Button(label='测试连通性')
    btn_test.add_css_class('coda-pill-ghost')

    def apply_proxy(mode: str) -> None:
        try:
            port_val = int(port_entry.get_text().strip() or '7890')
            res = app.bridge.save_network_proxy({
                'mode': mode,
                'protocol': str(proxy_cfg.get('protocol') or 'http'),
                'host': host_entry.get_text().strip() or '127.0.0.1',
                'port': port_val,
                'scope': str(proxy_cfg.get('scope') or 'overseas'),
            })
            eff = str(res.get('effectiveProxy') or '')
            proxy_status.set_text(f"已生效：{eff}" if eff else '已切换为直连模式')
        except Exception as exc:
            proxy_status.set_text(f'保存代理失败：{exc}')

    def on_test_proxy(_btn: object) -> None:
        try:
            res = app.bridge.test_network_proxy()
            probes = list(res.get('probes') or [])
            summary = ' · '.join(
                f"{p.get('name')} {'✓ ' + str(p.get('latencyMs', 0)) + 'ms' if p.get('ok') else '✗'}"
                for p in probes
            )
            proxy_status.set_text(summary or '连通性测试完成')
        except Exception as exc:
            proxy_status.set_text(f'测试失败：{exc}')

    btn_sys.connect('clicked', lambda _b: apply_proxy('system'))
    btn_custom.connect('clicked', lambda _b: apply_proxy('custom'))
    btn_direct.connect('clicked', lambda _b: apply_proxy('direct'))
    btn_test.connect('clicked', on_test_proxy)

    for w in (host_entry, port_entry, btn_sys, btn_custom, btn_direct, btn_test):
        proxy_form.append(w)
    page.append(proxy_form)

    # 2. 关于与热更新
    app.update_status_label = Gtk.Label(
        label='当前版本 v0.1.16 · 点击「检查更新」检测最新 .deb 安装包与热更新',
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
        info = app.bridge.check_update(platform='linux', current_version='0.1.16')
        msg = str(info.get('message') or '当前已是最新版本 v0.1.16')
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
