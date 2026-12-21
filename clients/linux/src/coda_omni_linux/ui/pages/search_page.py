"""Linux GTK4 聚合搜索页视图：支持本地离线音频与云端插件联合搜索。"""

from __future__ import annotations

from typing import Any


def build_search_page(gtk: Any, app: Any) -> Any:
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=12)
    bar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    app.search_entry = gtk.Entry(placeholder_text='聚合搜索已启用插件与本地曲库...', hexpand=True)
    search_btn = gtk.Button(label='聚合搜索')
    search_btn.connect('clicked', app.on_search)
    bar.append(app.search_entry)
    bar.append(search_btn)
    box.append(bar)

    app.search_list = gtk.ListBox(vexpand=True)
    app.search_list.connect('row-activated', lambda _lb, row: app.play_from_list('search', row))
    box.append(gtk.ScrolledWindow(child=app.search_list, vexpand=True))
    return box
