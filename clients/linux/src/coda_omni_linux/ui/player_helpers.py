"""Linux GTK4 播放辅助组件：居中 3 秒液态玻璃 Toast、悬浮播控条与队列弹窗、6 档音质下拉选择器。"""

from __future__ import annotations

from typing import Any

from ..core.models import QUALITY_NAMES, QUALITY_TIERS, normalize_quality
from .icons import create_coda_icon


class ToastBannerController:
    """管理挂载在顶层 Gtk.Overlay 的居中 3 秒自动消失液态玻璃提示胶囊。"""

    def __init__(self, gtk: Any, glib: Any) -> None:
        self._glib = glib
        self._timer_id: int | None = None
        self.label = gtk.Label(label='')
        self.label.add_css_class('coda-liquid-toast')
        align_center = getattr(getattr(gtk, 'Align', None), 'CENTER', 1)
        if hasattr(self.label, 'set_halign'):
            self.label.set_halign(align_center)
        if hasattr(self.label, 'set_valign'):
            self.label.set_valign(align_center)
        if hasattr(self.label, 'set_can_target'):
            self.label.set_can_target(False)
        if hasattr(self.label, 'set_visible'):
            self.label.set_visible(False)

    def show(self, message: str, duration_ms: int = 3000) -> None:
        if self._timer_id is not None and hasattr(self._glib, 'source_remove'):
            try:
                self._glib.source_remove(self._timer_id)
            except Exception:
                pass
            self._timer_id = None
        self.label.set_text(f'♪  {message}')
        if hasattr(self.label, 'set_visible'):
            self.label.set_visible(True)
        if hasattr(self._glib, 'timeout_add'):
            self._timer_id = self._glib.timeout_add(duration_ms, self._hide)

    def _hide(self) -> bool:
        self._timer_id = None
        if hasattr(self.label, 'set_visible'):
            self.label.set_visible(False)
        return False


def build_player_bar(gtk: Any, app: Any) -> Any:
    """构建悬浮液态玻璃播控条，包含播控按钮、桌面歌词与待播队列弹窗。"""
    player_bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=8)
    player_bar.add_css_class('coda-floating-bar')
    app.now_playing_label = gtk.Label(label='未在播放 · Coda-Omni', xalign=0, hexpand=True)
    app.time_label = gtk.Label(label='0:00 / 0:00')
    app.time_label.add_css_class('coda-subtitle')

    prev_btn = gtk.Button(icon_name='media-skip-backward-symbolic', tooltip_text='上一首')
    prev_btn.add_css_class('coda-icon-btn')
    prev_btn.connect('clicked', lambda _b: app._play_prev())

    play_btn = gtk.Button(icon_name='media-playback-start-symbolic', tooltip_text='播放 / 暂停')
    play_btn.add_css_class('coda-icon-btn')
    play_btn.connect('clicked', lambda _b: app._toggle_play())

    next_btn = gtk.Button(icon_name='media-skip-forward-symbolic', tooltip_text='下一首')
    next_btn.add_css_class('coda-icon-btn')
    next_btn.connect('clicked', lambda _b: app._play_next())

    fav_btn = gtk.Button(icon_name='emblem-favorite-symbolic', tooltip_text='我喜欢')
    fav_btn.add_css_class('coda-icon-btn')
    fav_btn.connect('clicked', lambda _b: app._toggle_favorite())

    queue_widget = _build_queue_button(gtk, app)

    lrc_win_btn = gtk.Button(icon_name='view-list-symbolic', tooltip_text='切换桌面歌词')
    lrc_win_btn.add_css_class('coda-icon-btn')
    lrc_win_btn.connect('clicked', lambda _b: app.desktop_lyrics.toggle())

    for w in (
        app.now_playing_label,
        app.time_label,
        fav_btn,
        prev_btn,
        play_btn,
        next_btn,
        queue_widget,
        lrc_win_btn,
    ):
        player_bar.append(w)
    return player_bar


def _build_queue_button(gtk: Any, app: Any) -> Any:
    """创建悬浮条待播队列弹出按钮（支持 Gtk.MenuButton + Gtk.Popover）。"""
    pop_box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=6)
    app.queue_header_label = gtk.Label(label='待播队列 (0)', xalign=0)
    app.queue_header_label.add_css_class('coda-section-title')
    pop_box.append(app.queue_header_label)
    app.queue_list = gtk.ListBox()
    app.queue_list.add_css_class('coda-card-list')
    app.queue_list.connect('row-activated', lambda _lb, row: app.play_queue_index(getattr(row, 'queue_index', 0)))
    pop_box.append(gtk.ScrolledWindow(child=app.queue_list, min_content_height=220))

    if hasattr(gtk, 'MenuButton') and hasattr(gtk, 'Popover'):
        popover = gtk.Popover()
        popover.add_css_class('coda-popover')
        popover.set_child(pop_box)
        app.queue_popover = popover
        menu_btn = gtk.MenuButton(icon_name='playlist-symbolic', tooltip_text='待播队列')
        menu_btn.add_css_class('coda-icon-btn')
        if hasattr(menu_btn, 'set_popover'):
            menu_btn.set_popover(popover)
        return menu_btn

    fallback_btn = gtk.Button(icon_name='playlist-symbolic', tooltip_text='待播队列')
    fallback_btn.add_css_class('coda-icon-btn')
    fallback_btn.connect('clicked', lambda _b: app.open_queue_fallback())
    return fallback_btn


def refresh_queue_popover(gtk: Any, app: Any) -> None:
    """刷新待播队列弹窗中的曲目列表与当前高亮。"""
    q_list = getattr(app, 'queue_list', None)
    if q_list is None:
        return
    tracks, cursor = app.engine.queue_snapshot()
    if hasattr(app, 'queue_header_label'):
        app.queue_header_label.set_text(f'待播队列 ({len(tracks)})')
    while child := q_list.get_first_child():
        q_list.remove(child)
    if not tracks:
        row = gtk.ListBoxRow()
        row.set_child(gtk.Label(label='待播队列为空，请先选择曲目', xalign=0, margin_top=8, margin_bottom=8))
        q_list.append(row)
        return
    for idx, song in enumerate(tracks):
        row = gtk.ListBoxRow()
        row.queue_index = idx
        prefix = '▶ ' if idx == cursor else f'{idx + 1}. '
        row.set_child(
            gtk.Label(
                label=f'{prefix}{song.title} — {song.artist_text}',
                xalign=0,
                margin_top=6,
                margin_bottom=6,
                margin_start=8,
            )
        )
        q_list.append(row)


def build_quality_picker(gtk: Any, app: Any) -> Any:
    """构建正在播放页 6 档音质下拉选择器（超清母带 / Hi-Res / 无损 / 极高 / 较高 / 标准）。"""
    current_key = normalize_quality(getattr(app, 'preferred_quality', 'lossless'))
    current_name = QUALITY_NAMES.get(current_key, '无损')

    menu_box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=4)
    menu_box.append(gtk.Label(label='切换播放音质', xalign=0))
    app.quality_option_buttons = {}

    if hasattr(gtk, 'MenuButton') and hasattr(gtk, 'Popover'):
        popover = gtk.Popover()
        popover.add_css_class('coda-popover')
        for key, title, tag in QUALITY_TIERS:
            btn = gtk.Button(label=f'{title} · {tag}')
            btn.add_css_class('coda-sort-pill')
            if key == current_key:
                btn.add_css_class('active')

            def on_pick(_b: object, q: str = key, pop: Any = popover) -> None:
                if hasattr(pop, 'popdown'):
                    pop.popdown()
                app.switch_quality(q)

            btn.connect('clicked', on_pick)
            menu_box.append(btn)
            app.quality_option_buttons[key] = btn
        popover.set_child(menu_box)
        app.quality_btn = gtk.MenuButton(label=f'{current_name} ▾', tooltip_text='选择播放音质')
        app.quality_btn.add_css_class('coda-pill-ghost')
        if hasattr(app.quality_btn, 'set_popover'):
            app.quality_btn.set_popover(popover)
        return app.quality_btn

    # 轻量测试桩降级容器
    app.quality_btn = gtk.Label(label=f'{current_name} ▾')
    for key, title, tag in QUALITY_TIERS:
        btn = gtk.Button(label=f'{title} · {tag}')
        btn.connect('clicked', lambda _b, q=key: app.switch_quality(q))
        menu_box.append(btn)
        app.quality_option_buttons[key] = btn
    return menu_box


def build_sidebar(gtk: Any, app: Any) -> Any:
    """构建侧栏横向声源切换轨道与核心导航列表。"""
    sidebar_box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=8)
    sidebar_box.add_css_class('coda-sidebar')
    sidebar_box.set_margin_top(12)
    sidebar_box.set_margin_start(12)
    sidebar_box.set_margin_end(12)

    app._selected_source_id = 'aggregate'
    if hasattr(gtk, 'PolicyType'):
        rail_scroll = gtk.ScrolledWindow(
            hscrollbar_policy=gtk.PolicyType.EXTERNAL,
            vscrollbar_policy=gtk.PolicyType.NEVER,
        )
    else:
        rail_scroll = gtk.ScrolledWindow()
    rail_scroll.add_css_class('coda-platform-rail')
    rail_box = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=6)
    app._rail_box = rail_box
    app._rail_buttons = []
    refresh_sidebar_rail(gtk, app, [])
    rail_scroll.set_child(rail_box)
    sidebar_box.append(rail_scroll)

    nav_items = [
        ('home', '主页', 'home', 'go-home-symbolic'),
        ('search', '搜索发现', 'search', 'system-search-symbolic'),
        ('lyrics', '正在播放', 'now_playing', 'audio-x-generic-symbolic'),
        ('report', '资料库与歌单', 'liked', 'emblem-favorite-symbolic'),
        ('plugins', '平台与插件中心', 'platforms', 'application-x-addon-symbolic'),
    ]
    nav_list = gtk.ListBox()
    app._nav_entries = []
    for page_id, title, coda_icon, fallback_sym in nav_items:
        is_active = page_id == 'home'
        row = gtk.ListBoxRow()
        row.page_id = page_id
        if is_active:
            row.add_css_class('coda-nav-active')
        item_box = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
        item_box.set_margin_top(8)
        item_box.set_margin_bottom(8)
        item_box.set_margin_start(10)
        item_box.set_valign(gtk.Align.CENTER)
        icon_img = create_coda_icon(gtk, coda_icon, 18, fallback_sym, active=is_active)
        item_box.append(icon_img)
        item_box.append(gtk.Label(label=title, xalign=0, valign=gtk.Align.CENTER))
        row.set_child(item_box)
        nav_list.append(row)
        app._nav_entries.append((page_id, coda_icon, row, icon_img))
    nav_list.connect('row-activated', app._on_nav_changed)
    sidebar_box.append(nav_list)
    return sidebar_box


def refresh_sidebar_rail(gtk: Any, app: Any, platforms: list[dict[str, object]]) -> None:
    """按已下载并启用的平台插件动态重建侧栏横向声源切换轨道。"""
    rail_box = getattr(app, '_rail_box', None)
    if rail_box is None:
        return
    while child := rail_box.get_first_child():
        rail_box.remove(child)
    app._rail_buttons = []
    entries: list[tuple[str, str]] = [('aggregate', '全部')]
    for item in platforms:
        src = item.get('source') if isinstance(item.get('source'), dict) else {}
        auth = item.get('auth') if isinstance(item.get('auth'), dict) else {}
        if auth.get('enabled') is False:
            continue
        sid = str(src.get('id') or '').strip()
        label = str(src.get('shortName') or src.get('name') or sid).strip()
        if sid:
            entries.append((sid, label))
    current = getattr(app, '_selected_source_id', 'aggregate')
    if current not in {e[0] for e in entries}:
        current = 'aggregate'
        app._selected_source_id = 'aggregate'
    for src_id, label in entries:
        btn = gtk.Button(label=label)
        btn.add_css_class('coda-rail-pill')
        if src_id == current:
            btn.add_css_class('coda-rail-active')
        btn.connect('clicked', lambda _b, sid=src_id: app._on_select_source_lens(sid))
        rail_box.append(btn)
        app._rail_buttons.append((src_id, btn))
