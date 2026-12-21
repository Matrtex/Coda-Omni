"""Linux GTK4 原生平台账号登录弹窗：支持多渠道二维码 PNG 渲染轮询、短信验证码与 Cookie 凭据（零 WebView）。"""

from __future__ import annotations

import base64
from typing import Any, Callable

from ..core.bridge_client import BridgeClient


def open_platform_auth_dialog(
    parent: Any,
    bridge: BridgeClient,
    platform_item: dict[str, Any],
    on_logged_in: Callable[[str], None],
) -> None:
    """弹出纯原生 GTK4 平台登录窗口（扫码 / 短信 / Cookie）。"""
    import gi

    gi.require_version('Gtk', '4.0')
    gi.require_version('Gdk', '4.0')
    gi.require_version('GdkPixbuf', '2.0')
    from gi.repository import Gdk, GdkPixbuf, GLib, Gtk

    src = platform_item.get('source', {})
    auth = platform_item.get('auth', {})
    source_id = str(src.get('id', ''))
    source_name = str(src.get('name', source_id))

    win = Gtk.Window(title=f'登录 {source_name}', transient_for=parent, modal=True, default_width=400, default_height=470)
    root = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12, margin_top=18, margin_bottom=18, margin_start=18, margin_end=18)
    win.set_child(root)

    root.append(Gtk.Label(label=f'登录 {source_name}（凭据仅保存在本地 Bridge）', xalign=0))
    stack = Gtk.Stack()
    switcher = Gtk.StackSwitcher(stack=stack)
    root.append(switcher)
    root.append(stack)

    err_label = Gtk.Label(label='', xalign=0)
    root.append(err_label)

    state: dict[str, Any] = {'qr_key': '', 'timer_id': 0}

    def stop_timer() -> None:
        if state['timer_id']:
            GLib.source_remove(state['timer_id'])
            state['timer_id'] = 0
        if state['qr_key']:
            bridge.cancel_qr_login(source_id, state['qr_key'])
            state['qr_key'] = ''

    win.connect('close-request', lambda _w: (stop_timer(), False)[1])

    if auth.get('qr'):
        qr_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10, halign=Gtk.Align.CENTER)
        qr_pic = Gtk.Picture(width_request=210, height_request=210)
        qr_status = Gtk.Label(label='正在生成二维码…')
        refresh_btn = Gtk.Button(label='刷新二维码')
        qr_box.append(qr_pic)
        qr_box.append(qr_status)
        qr_box.append(refresh_btn)
        stack.add_titled(qr_box, 'qr', '扫码登录')

        def start_qr(_btn: object = None) -> None:
            stop_timer()
            err_label.set_text('')
            try:
                res = bridge.create_qr_login(source_id)
                state['qr_key'] = str(res.get('key', ''))
                qr_status.set_text(str(res.get('prompt') or '请使用手机 App 扫码并确认'))
                b64 = res.get('imageBase64')
                if isinstance(b64, str) and b64:
                    loader = GdkPixbuf.PixbufLoader.new()
                    loader.write(base64.b64decode(b64))
                    loader.close()
                    pix = loader.get_pixbuf()
                    if pix:
                        qr_pic.set_paintable(Gdk.Texture.new_for_pixbuf(pix))
                if state['qr_key']:
                    state['timer_id'] = GLib.timeout_add(1500, poll_qr)
            except Exception as exc:
                err_label.set_text(f'生成二维码失败：{exc}')

        def poll_qr() -> bool:
            key = state['qr_key']
            if not key:
                return False
            try:
                res = bridge.poll_qr_login(source_id, key)
                st = str(res.get('status', 'waiting'))
                if st == 'scanned':
                    qr_status.set_text(str(res.get('message') or '已扫码，请在手机确认'))
                elif st == 'expired':
                    qr_status.set_text('二维码已过期，请点击刷新')
                    state['timer_id'] = 0
                    return False
                elif st == 'confirmed':
                    state['qr_key'] = ''
                    state['timer_id'] = 0
                    nick = str((res.get('profile') or {}).get('nickname') or res.get('nickname') or '已认证听友')
                    on_logged_in(nick)
                    win.close()
                    return False
            except Exception:
                pass
            return True

        refresh_btn.connect('clicked', start_qr)
        start_qr()

    if auth.get('sms'):
        sms_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
        phone_entry = Gtk.Entry(placeholder_text='手机号')
        code_entry = Gtk.Entry(placeholder_text='短信验证码')
        send_btn = Gtk.Button(label='发送验证码')
        login_btn = Gtk.Button(label='验证并登录')
        sms_box.append(phone_entry)
        sms_box.append(code_entry)
        sms_box.append(send_btn)
        sms_box.append(login_btn)
        stack.add_titled(sms_box, 'sms', '短信验证码')

        send_btn.connect(
            'clicked',
            lambda _b: err_label.set_text(
                '验证码已发送' if bridge.send_sms_code(source_id, phone_entry.get_text()) else '发送验证码失败'
            ),
        )

        def do_sms(_b: object) -> None:
            try:
                res = bridge.sms_login(source_id, phone_entry.get_text(), code_entry.get_text())
                nick = str((res.get('profile') or {}).get('nickname') or '已认证听友')
                on_logged_in(nick)
                win.close()
            except Exception as exc:
                err_label.set_text(f'短信登录失败：{exc}')

        login_btn.connect('clicked', do_sms)

    ck_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=10)
    ck_entry = Gtk.Entry(placeholder_text='粘贴平台 Cookie 字符串...')
    ck_btn = Gtk.Button(label='保存凭据并登录')
    ck_box.append(ck_entry)
    ck_box.append(ck_btn)
    stack.add_titled(ck_box, 'cookie', 'Cookie 凭据')

    def do_cookie(_b: object) -> None:
        try:
            res = bridge.cookie_login(source_id, ck_entry.get_text())
            nick = str((res.get('profile') or {}).get('nickname') or '已认证听友')
            on_logged_in(nick)
            win.close()
        except Exception as exc:
            err_label.set_text(f'Cookie 校验失败：{exc}')

    ck_btn.connect('clicked', do_cookie)
    win.present()
