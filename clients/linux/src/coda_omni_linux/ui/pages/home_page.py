"""Linux GTK4 主页视图：构建顶部推荐标题、本地音频导入与曲目列表。"""

from __future__ import annotations

from typing import Any


def build_home_page(gtk: Any, app: Any) -> Any:
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=14)
    header = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    titles = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=4, hexpand=True)
    title_lbl = gtk.Label(label='主页', xalign=0)
    title_lbl.add_css_class('coda-page-title')
    sub_lbl = gtk.Label(label='好的音乐，没有围墙 · 全平台声源聚合与本地无损离线播放', xalign=0)
    sub_lbl.add_css_class('coda-subtitle')
    titles.append(title_lbl)
    titles.append(sub_lbl)
    header.append(titles)

    import_btn = gtk.Button(label='导入音频')
    import_btn.add_css_class('coda-pill-primary')
    import_btn.connect('clicked', lambda _b: app.open_audio_dialog())
    refresh_btn = gtk.Button(label='刷新')
    refresh_btn.add_css_class('coda-pill-ghost')
    refresh_btn.connect('clicked', lambda _b: app.refresh_bridge())
    header.append(import_btn)
    header.append(refresh_btn)
    box.append(header)

    app.home_list = gtk.ListBox(vexpand=True)
    app.home_list.add_css_class('coda-card-list')
    app.home_list.connect('row-activated', lambda _lb, row: app.play_from_list('home', row))
    box.append(gtk.ScrolledWindow(child=app.home_list, vexpand=True))
    return box
