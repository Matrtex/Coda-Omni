"""Linux GTK4 音乐平台与插件中心管理页：开放社区标签自动发现、首次免责确认、按需点击下载与折叠高级扩展实验室。"""

from __future__ import annotations

from typing import Any

from ..icons import create_platform_logo
from ..platform_auth_dialog import open_platform_auth_dialog

DISCLAIMER_MSG = (
    '以下音乐平台扩展由第三方开源社区提供，下载后仅在您本机隔离沙盒中运行。\n'
    'Coda-Omni 本体不内置商业曲库，也不代理或留存账号凭据。请遵守各平台用户协议与版权规范。'
)


def _confirm_disclaimer_then(gtk: Any, app: Any, on_confirmed: Any) -> None:
    if getattr(app, 'disclaimer_accepted', False):
        on_confirmed()
        return
    if hasattr(gtk, 'AlertDialog'):
        dlg = gtk.AlertDialog(message='第三方社区扩展确认', detail=DISCLAIMER_MSG)
        dlg.set_buttons(['取消', '同意并下载'])
        dlg.set_cancel_button(0)
        dlg.set_default_button(1)

        def on_choose(source: Any, res: Any) -> None:
            try:
                if source.choose_finish(res) == 1:
                    app.disclaimer_accepted = True
                    on_confirmed()
            except Exception:
                pass

        dlg.choose(app.win, None, on_choose)
        return
    app.disclaimer_accepted = True
    on_confirmed()


def build_platforms_page(gtk: Any, app: Any) -> Any:
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=12)
    app.plugin_status_label = gtk.Label(label='插件中心状态：自动发现中...', xalign=0)
    box.append(app.plugin_status_label)

    app.force_update_bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    app.force_update_label = gtk.Label(label='', xalign=0, hexpand=True)
    app.force_update_retry_btn = gtk.Button(label='重试')
    app.force_update_retry_btn.connect('clicked', lambda _b: retry_force_plugin_update(gtk, app))
    app.force_update_bar.append(app.force_update_label)
    app.force_update_bar.append(app.force_update_retry_btn)
    if hasattr(app.force_update_bar, 'set_visible'):
        app.force_update_bar.set_visible(False)
    box.append(app.force_update_bar)

    header_bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    header_bar.append(
        gtk.Label(label='可下载的音乐平台（社区开放扩展 · 点击直接下载到本地沙盒）', xalign=0, hexpand=True)
    )
    refresh_btn = gtk.Button(label='刷新目录')
    refresh_btn.connect('clicked', app.on_refresh_catalog)
    header_bar.append(refresh_btn)
    box.append(header_bar)

    app.catalog_list = gtk.ListBox()
    box.append(gtk.ScrolledWindow(child=app.catalog_list, min_content_height=165))

    box.append(gtk.Label(label='已下载的音乐平台与账号（访客畅听 / 登录同步歌单 / 随时卸载）', xalign=0))
    app.platforms_list = gtk.ListBox()
    box.append(gtk.ScrolledWindow(child=app.platforms_list, min_content_height=150))

    expander = gtk.Expander(label='高级扩展实验室（自定义插件源 / 本地插件包 / 桥接设置 / 跨端同步）')
    adv = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=10, margin_top=8)

    repo_bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    app.repo_entry = gtk.Entry(
        placeholder_text='可选：输入自定义 catalog.json 地址或 codaomni://hub?url=... 深链',
        hexpand=True,
    )
    repo_btn = gtk.Button(label='应用自定义源')
    repo_btn.connect('clicked', app.on_install_repo_platforms)
    reset_btn = gtk.Button(label='恢复自动发现')
    reset_btn.connect('clicked', app.on_reset_discovery)
    repo_bar.append(app.repo_entry)
    repo_bar.append(repo_btn)
    repo_bar.append(reset_btn)
    adv.append(repo_bar)

    bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    app.bridge_entry = gtk.Entry(text=app.bridge.base_url, hexpand=True)
    conn_btn = gtk.Button(label='连接 Bridge')
    conn_btn.connect('clicked', app.on_save_bridge)
    install_btn = gtk.Button(label='手动导入 .codaplugin')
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
    adv.append(gtk.ScrolledWindow(child=app.plugins_list, min_content_height=110))
    expander.set_child(adv)
    box.append(expander)
    return box


def render_catalog_list(gtk: Any, app: Any, items: list[dict[str, object]]) -> None:
    while child := app.catalog_list.get_first_child():
        app.catalog_list.remove(child)
    for item in items:
        pid = str(item.get('id', ''))
        name = str(item.get('name', pid))
        version = str(item.get('version', '1.0.0'))
        installed = bool(item.get('installed'))
        update_avail = bool(item.get('updateAvailable'))
        icon_url = str(item.get('iconUrl') or '')
        row = gtk.ListBoxRow()
        hbox = gtk.Box(
            orientation=gtk.Orientation.HORIZONTAL,
            spacing=10,
            margin_top=6,
            margin_bottom=6,
            margin_start=10,
            margin_end=10,
        )
        logo = create_platform_logo(gtk, icon_url, 24, app.bridge.base_url)
        if logo is not None:
            hbox.append(logo)
        status_label = '有更新' if update_avail else ('已下载' if installed else '点击下载后即用')
        hbox.append(gtk.Label(label=f'{name} v{version} · {status_label}', xalign=0, hexpand=True))
        if not installed or update_avail:
            btn = gtk.Button(label='更新' if update_avail else '点击下载')

            def on_download(_btn: object, cid: str = pid, nm: str = name, force: bool = update_avail) -> None:
                def run() -> None:
                    try:
                        app.bridge.connect_bootstrap_platforms([cid], force=force, accept_disclaimer=True)
                        app.plugin_status_label.set_text(f'「{nm}」已下载并在本地沙盒激活')
                        app.refresh_bridge()
                    except Exception as exc:
                        app.plugin_status_label.set_text(f'下载「{nm}」失败：{exc}')

                _confirm_disclaimer_then(gtk, app, run)

            btn.connect('clicked', on_download)
            hbox.append(btn)
        if installed:
            rm_btn = gtk.Button(label='卸载')
            rm_btn.connect(
                'clicked',
                lambda _b, cid=pid, nm=name: (
                    app.bridge.uninstall_plugin(cid),
                    app.plugin_status_label.set_text(f'已卸载「{nm}」'),
                    app.refresh_bridge(),
                ),
            )
            hbox.append(rm_btn)
        row.set_child(hbox)
        app.catalog_list.append(row)


def render_platforms_list(gtk: Any, app: Any, platforms: list[dict[str, object]]) -> None:
    while child := app.platforms_list.get_first_child():
        app.platforms_list.remove(child)
    for item in platforms:
        src = item.get('source') if isinstance(item.get('source'), dict) else {}
        auth = item.get('auth') if isinstance(item.get('auth'), dict) else {}
        src_id = str(src.get('id', ''))
        plugin_id = str(src.get('pluginId') or src_id)
        src_name = str(src.get('name', src_id))
        icon_url = str(src.get('iconUrl') or auth.get('iconUrl') or '')
        enabled = auth.get('enabled') is not False
        logged_in = bool(auth.get('loggedIn'))
        prof = auth.get('profile') if isinstance(auth.get('profile'), dict) else {}
        status = '已停用' if not enabled else (f'已登录：{prof.get("nickname", "听友")}' if logged_in else '访客音源已就绪')

        row = gtk.ListBoxRow()
        hbox = gtk.Box(
            orientation=gtk.Orientation.HORIZONTAL,
            spacing=10,
            margin_top=6,
            margin_bottom=6,
            margin_start=10,
            margin_end=10,
        )
        logo = create_platform_logo(gtk, icon_url, 28, app.bridge.base_url)
        if logo is not None:
            hbox.append(logo)
        hbox.append(gtk.Label(label=f'{src_name} · {status}', xalign=0, hexpand=True))
        if enabled and auth.get('supported') and not logged_in:
            btn = gtk.Button(label=str(auth.get('loginButtonLabel') or '登录账号'))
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
        if enabled and logged_in and auth.get('hasLibrary'):
            sync_btn = gtk.Button(label='同步喜欢')
            sync_btn.connect('clicked', lambda _b, sid=src_id, nm=src_name: app.sync_platform_liked(sid, nm))
            hbox.append(sync_btn)
        if logged_in:
            out_btn = gtk.Button(label='退出')
            out_btn.connect('clicked', lambda _b, sid=src_id: (app.bridge.logout_auth(sid), app.refresh_bridge()))
            hbox.append(out_btn)
        toggle_btn = gtk.Button(label='停用' if enabled else '启用')
        toggle_btn.connect(
            'clicked',
            lambda _b, sid=src_id, next_en=(not enabled): (
                app.bridge.toggle_platform(sid, next_en),
                app.refresh_bridge(),
            ),
        )
        hbox.append(toggle_btn)
        uninstall_btn = gtk.Button(label='卸载')
        uninstall_btn.connect(
            'clicked',
            lambda _b, pid=plugin_id, nm=src_name: (
                app.bridge.uninstall_plugin(pid),
                app.plugin_status_label.set_text(f'已卸载「{nm}」'),
                app.refresh_bridge(),
            ),
        )
        hbox.append(uninstall_btn)
        row.set_child(hbox)
        app.platforms_list.append(row)


def sync_force_update_banner(app: Any, status: dict[str, Any] | None) -> None:
    """根据 Bridge 插件强制更新状态刷新强提示横幅与重试按钮，绝不静默吞错。"""
    if not isinstance(status, dict):
        return
    state = str(status.get('state') or 'idle')
    msg = str(status.get('message') or '').strip()
    bar = getattr(app, 'force_update_bar', None)
    label = getattr(app, 'force_update_label', None)
    retry_btn = getattr(app, 'force_update_retry_btn', None)
    if bar is None or label is None:
        return
    if state in ('updating', 'failed'):
        text = msg or ('插件更新失败，请重试' if state == 'failed' else '正在更新必要插件…')
        label.set_text(text)
        if hasattr(bar, 'set_visible'):
            bar.set_visible(True)
        if retry_btn is not None and hasattr(retry_btn, 'set_visible'):
            retry_btn.set_visible(state == 'failed')
    else:
        if hasattr(bar, 'set_visible'):
            bar.set_visible(False)


def retry_force_plugin_update(_gtk: Any, app: Any) -> None:
    """触发或重试 Bridge 插件强制更新并在完成后刷新界面。"""
    sync_force_update_banner(app, {'state': 'updating', 'message': '正在更新必要插件…'})
    try:
        status = app.bridge.trigger_force_plugin_update()
        sync_force_update_banner(app, status)
        if str(status.get('state') or '') != 'failed':
            app.refresh_bridge()
    except Exception as exc:
        sync_force_update_banner(app, {'state': 'failed', 'message': f'插件更新失败，请重试（{exc}）'})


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
