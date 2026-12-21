"""Linux GTK4 资料库与近 30 天听歌报告页视图。"""

from __future__ import annotations

from typing import Any


def build_report_page(gtk: Any, app: Any) -> Any:
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=12)
    app.report_summary_label = gtk.Label(label='近 30 天听歌报告：0 分钟 · 0 次播放 · 0 首曲目', xalign=0)
    box.append(app.report_summary_label)
    box.append(gtk.Label(label='我喜欢的音乐', xalign=0))
    app.fav_list = gtk.ListBox(vexpand=True)
    app.fav_list.connect('row-activated', lambda _lb, row: app.play_from_list('favorites', row))
    box.append(gtk.ScrolledWindow(child=app.fav_list, vexpand=True))
    return box
