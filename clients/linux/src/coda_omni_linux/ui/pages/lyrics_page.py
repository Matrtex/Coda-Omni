"""Linux GTK4 正在播放与同步歌词页视图：支持歌词偏移调节、逐行歌词与听友评论展示。"""

from __future__ import annotations

from typing import Any


def build_lyrics_page(gtk: Any, app: Any) -> Any:
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=12)
    toolbar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    app.offset_label = gtk.Label(label='歌词偏移：0.0s', xalign=0, hexpand=True)
    minus_btn = gtk.Button(label='-0.5s')
    minus_btn.connect('clicked', lambda _b: app.adjust_offset(-500))
    plus_btn = gtk.Button(label='+0.5s')
    plus_btn.connect('clicked', lambda _b: app.adjust_offset(500))
    toolbar.append(app.offset_label)
    toolbar.append(minus_btn)
    toolbar.append(plus_btn)
    box.append(toolbar)

    app.lyric_label = gtk.Label(label='暂无同步歌词', xalign=0)
    app.lyric_label.add_css_class('coda-lyric-active')
    box.append(app.lyric_label)
    app.lyrics_list = gtk.ListBox(vexpand=True)
    app.lyrics_list.add_css_class('coda-card-list')
    box.append(gtk.ScrolledWindow(child=app.lyrics_list, vexpand=True))

    box.append(gtk.Label(label='歌曲评论', xalign=0))
    app.comments_list = gtk.ListBox()
    box.append(gtk.ScrolledWindow(child=app.comments_list, min_content_height=150))
    return box
