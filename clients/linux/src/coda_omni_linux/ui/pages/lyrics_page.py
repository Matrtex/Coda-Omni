"""Linux GTK4 正在播放与同步歌词页视图：6 档音质下拉、歌词偏移调节、逐行同步歌词与同心胶囊排序评论区。"""

from __future__ import annotations

from typing import Any

from ..player_helpers import build_quality_picker


def build_lyrics_page(gtk: Any, app: Any) -> Any:
    box = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=12)
    box.set_margin_top(18)
    box.set_margin_bottom(18)
    box.set_margin_start(32)
    box.set_margin_end(32)

    toolbar = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=10)
    close_btn = gtk.Button(label='收起播放')
    close_btn.add_css_class('coda-pill-ghost')
    close_btn.connect('clicked', lambda _b: app.close_now_playing())
    toolbar.append(close_btn)

    toolbar.append(build_quality_picker(gtk, app))

    app.offset_label = gtk.Label(label='歌词偏移：0.0s', xalign=0, hexpand=True)
    minus_btn = gtk.Button(label='-0.5s')
    minus_btn.add_css_class('coda-pill-ghost')
    minus_btn.connect('clicked', lambda _b: app.adjust_offset(-500))
    plus_btn = gtk.Button(label='+0.5s')
    plus_btn.add_css_class('coda-pill-ghost')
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

    comments_hdr = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=8)
    comments_title_box = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=4, hexpand=True)
    comments_title = gtk.Label(label='歌曲评论', xalign=0)
    comments_title.add_css_class('coda-section-title')
    app.comments_count_label = gtk.Label(label='', xalign=0)
    app.comments_count_label.add_css_class('coda-comment-count')
    comments_title_box.append(comments_title)
    comments_title_box.append(app.comments_count_label)
    comments_hdr.append(comments_title_box)

    sort_group = gtk.Box(orientation=gtk.Orientation.HORIZONTAL, spacing=2)
    sort_group.add_css_class('coda-sort-group')
    hot_btn = gtk.Button(label='热门')
    hot_btn.add_css_class('coda-sort-pill')
    hot_btn.add_css_class('active')
    hot_btn.connect('clicked', lambda _b: app.switch_comment_sort('hot'))
    latest_btn = gtk.Button(label='最新')
    latest_btn.add_css_class('coda-sort-pill')
    latest_btn.connect('clicked', lambda _b: app.switch_comment_sort('latest'))
    sort_group.append(hot_btn)
    sort_group.append(latest_btn)
    app.comment_sort_buttons = {'hot': hot_btn, 'latest': latest_btn}
    comments_hdr.append(sort_group)
    box.append(comments_hdr)

    app.comments_list = gtk.ListBox()
    app.comments_list.add_css_class('coda-card-list')
    box.append(gtk.ScrolledWindow(child=app.comments_list, min_content_height=180))
    return box
