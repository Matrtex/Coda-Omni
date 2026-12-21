"""Linux GTK4 平台账号、云端热更目录与折叠高级扩展管理页视图。"""

from __future__ import annotations

from typing import Any

from ..icons import create_platform_logo
from ..platform_auth_dialog import open_platform_auth_dialog


def build_platforms_page(gtk: Any, app: Any) -> Any:
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=12)
    app.plugin_status_label = gtk.Label(label='平台与账号状态：检测中...', xalign=0)
    box.append(app.plugin_status_label)

    box.append(gtk.Label(label='已接入平台与账号（免登录可听访客音源，扫码登录同步歌单）', xalign=0))
    app.platforms_list = gtk.ListBox()
    box.append(gtk.ScrolledWindow(child=app.platforms_list, min_content_height=150))

    box.append(gtk.Label(label='云端可接入音乐平台', xalign=0))
    app.catalog_list = gtk.ListBox()
    box.append(gtk.ScrolledWindow(child=app.catalog_list, min_content_height=130))

    expander = gtk.Expander(label='高级扩展与手动配置（默认目录 / 本地扩展包 / 桥接设置）')
    adv = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=10, margin_top=8)

    repo_bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    app.repo_entry = gtk.Entry(placeholder_text='默认云端平台目录地址（绑定一次自动热更新）', hexpand=True)
    repo_btn = gtk.Button(label='同步目录')
    repo_btn.connect('clicked', app.on_install_repo_platforms)
    repo_bar.append(app.repo_entry)
    repo_bar.append(repo_btn)
    adv.append(repo_bar)

    bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    app.bridge_entry = gtk.Entry(text=app.bridge.base_url, hexpand=True)
    conn_btn = gtk.Button(label='连接 Bridge')
    conn_btn.connect('clicked', app.on_save_bridge)
    install_btn = gtk.Button(label='手动导入扩展包')
    install_btn.connect('clicked', lambda _b: app.open_plugin_dialog())
    bar.append(app.bridge_entry)
    bar.append(conn_btn)
    bar.append(install_btn)
    adv.append(bar)

    sync_bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    push_btn = gtk.Button(label='推送喜欢到跨端快照')

    def on_push_sync(_btn: object) -> None:
        ok = app.bridge.push_sync_snapshot(app.favorites)
        app.plugin_status_label.set_text(
            f'已推送 {len(app.favorites)} 首我喜欢的曲目至跨端快照' if ok else '推送跨端快照失败'
        )

    push_btn.connect('clicked', on_push_sync)
    pull_btn = gtk.Button(label='拉取合并跨端快照')
    pull_btn.connect('clicked', app.on_pull_sync)
    sync_bar.append(push_btn)
    sync_bar.append(pull_btn)
    adv.append(sync_bar)

    app.plugins_list = gtk.ListBox(vexpand=True)
    adv.append(gtk.ScrolledWindow(child=app.plugins_list, min_content_height=120))
    expander.set_child(adv)
    box.append(expander)
    return box


def render_catalog_list(gtk: Any, app: Any, items: list[dict[str, object]]) -> None:
    while child := app.catalog_list.get_first_child():
        app.catalog_list.remove(child)
    for item in items:
        pid = str(item.get('id', ''))
        name = str(item.get('name', pid))
        installed = bool(item.get('installed'))
        row = gtk.ListBoxRow()
        hbox = gtk.Box(
            orientation=gtk.Orientation.HORIZONTAL,
            spacing=10,
            margin_top=6,
            margin_bottom=6,
            margin_start=10,
            margin_end=10,
        )
        logo = create_platform_logo(gtk, pid, 24)
        if logo is not None:
            hbox.append(logo)
        hbox.append(gtk.Label(label=f'{name} · {"已接入" if installed else "免登录访客即听"}', xalign=0, hexpand=True))
        if not installed:
            btn = gtk.Button(label='一键接入')

            def on_connect(_btn: object, cid: str = pid, nm: str = name) -> None:
                try:
                    app.bridge.connect_bootstrap_platforms([cid])
                    app.plugin_status_label.set_text(f'已接入「{nm}」')
                    app.refresh_bridge()
                except Exception as exc:
                    app.plugin_status_label.set_text(f'接入「{nm}」失败：{exc}')

            btn.connect('clicked', on_connect)
            hbox.append(btn)
        row.set_child(hbox)
        app.catalog_list.append(row)


def render_platforms_list(gtk: Any, app: Any, platforms: list[dict[str, object]]) -> None:
    while child := app.platforms_list.get_first_child():
        app.platforms_list.remove(child)
    for item in platforms:
        src = item.get('source') if isinstance(item.get('source'), dict) else {}
        auth = item.get('auth') if isinstance(item.get('auth'), dict) else {}
        src_id = str(src.get('id', ''))
        src_name = str(src.get('name', src_id))
        logged_in = bool(auth.get('loggedIn'))
        prof = auth.get('profile') if isinstance(auth.get('profile'), dict) else {}
        status = f'已登录：{prof.get("nickname", "听友")}' if logged_in else '访客音源已就绪'

        row = gtk.ListBoxRow()
        hbox = gtk.Box(
            orientation=gtk.Orientation.HORIZONTAL,
            spacing=10,
            margin_top=6,
            margin_bottom=6,
            margin_start=10,
            margin_end=10,
        )
        logo = create_platform_logo(gtk, src_id, 28)
        if logo is not None:
            hbox.append(logo)
        hbox.append(gtk.Label(label=f'{src_name} · {status}', xalign=0, hexpand=True))
        if auth.get('supported') and not logged_in:
            btn = gtk.Button(label='扫码/账号登录')
            btn.connect(
                'clicked',
                lambda _b, pf=item, nm=src_name: open_platform_auth_dialog(
                    app.win,
                    app.bridge,
                    pf,
                    lambda nick: (
                        app.plugin_status_label.set_text(f'已登录「{nm}」（{nick}）'),
                        app.refresh_bridge(),
                    ),
                ),
            )
            hbox.append(btn)
        if logged_in and auth.get('hasLibrary'):
            sync_btn = gtk.Button(label='同步喜欢')
            sync_btn.connect('clicked', lambda _b, sid=src_id, nm=src_name: app.sync_platform_liked(sid, nm))
            hbox.append(sync_btn)
        if logged_in:
            out_btn = gtk.Button(label='退出')
            out_btn.connect('clicked', lambda _b, sid=src_id: (app.bridge.logout_auth(sid), app.refresh_bridge()))
            hbox.append(out_btn)
        row.set_child(hbox)
        app.platforms_list.append(row)


def render_plugins_list(gtk: Any, app: Any, plugins: list[dict[str, object]]) -> None:
    while child := app.plugins_list.get_first_child():
        app.plugins_list.remove(child)
    for p in plugins:
        manifest = p.get('manifest') if isinstance(p.get('manifest'), dict) else {}
        name = manifest.get('name', p.get('id', '未命名插件')) if isinstance(manifest, dict) else p.get('id')
        version = manifest.get('version', '1.0.0') if isinstance(manifest, dict) else '1.0.0'
        row = gtk.ListBoxRow()
        row.set_child(
            gtk.Label(
                label=f'{name} v{version} ({p.get("mode", "enabled")})',
                xalign=0,
                margin_top=8,
                margin_bottom=8,
                margin_start=10,
            )
        )
        app.plugins_list.append(row)
