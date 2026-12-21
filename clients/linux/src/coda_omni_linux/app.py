"""Linux 原生 GTK4 + Libadwaita 主应用外壳：装配侧栏导航、悬浮播控条、五大页面模块与播放状态调度。"""

from __future__ import annotations

import sys
import time
from pathlib import Path

from .core.bridge_client import BridgeClient
from .core.models import (
    ListeningRecord,
    LyricLine,
    Song,
    build_listening_report,
    find_active_lyric_index,
    format_duration,
    parse_lrc,
    scan_local_audio_files,
)
from .media.audio_engine import NativeGStreamerEngine
from .media.mpris_service import MprisController
from .ui.lyrics_window import DesktopLyricsWindowController
from .ui.pages.home_page import build_home_page
from .ui.pages.lyrics_page import build_lyrics_page
from .ui.pages.platforms_page import (
    build_platforms_page,
    render_catalog_list,
    render_platforms_list,
    render_plugins_list,
)
from .ui.pages.report_page import build_report_page
from .ui.pages.search_page import build_search_page
from .ui.theme import apply_coda_css


def main() -> int:
    try:
        import gi

        gi.require_version('Gtk', '4.0')
        gi.require_version('Adw', '1')
        from gi.repository import Adw, GLib, Gtk
    except Exception as exc:
        print(f'[Coda-Omni Linux] 未检测到 GTK4 / Libadwaita 运行时：{exc}', file=sys.stderr)
        print('请先安装 python3-gi、gir1.2-gtk-4.0、gir1.2-adw-1 与 gir1.2-gstreamer-1.0。', file=sys.stderr)
        return 1

    class CodaOmniLinuxApp(Adw.Application):
        def __init__(self) -> None:
            super().__init__(application_id='dev.codaomni.Desktop')
            self.bridge = BridgeClient()
            self.engine = NativeGStreamerEngine(on_ended=self._on_track_ended)
            self.local_tracks: list[Song] = []
            self.recommend_tracks: list[Song] = []
            self.search_tracks: list[Song] = []
            self.favorites: list[Song] = []
            self.lyrics: list[LyricLine] = []
            self.lyric_offset_ms = 0
            self.history: list[ListeningRecord] = []
            self._session_started_ms = 0
            self._active_lists: dict[str, list[Song]] = {}
            self.desktop_lyrics = DesktopLyricsWindowController(self)
            self.mpris = MprisController(
                on_play_pause=self._toggle_play,
                on_next=self._play_next,
                on_previous=self._play_prev,
            )

        def do_activate(self) -> None:
            Adw.StyleManager.get_default().set_color_scheme(Adw.ColorScheme.FORCE_DARK)
            apply_coda_css()
            self.win = Adw.ApplicationWindow(application=self, title='Coda-Omni · Linux 原生版')
            self.win.set_default_size(1200, 760)

            root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
            root_box.append(Adw.HeaderBar())

            split = Adw.NavigationSplitView(vexpand=True)
            split.set_sidebar(Adw.NavigationPage.new(self._build_sidebar(), 'Coda-Omni'))

            content_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            content_wrap.set_margin_top(18)
            content_wrap.set_margin_bottom(14)
            content_wrap.set_margin_start(24)
            content_wrap.set_margin_end(24)

            self.stack = Gtk.Stack(vexpand=True, hexpand=True)
            self.stack.add_named(build_home_page(Gtk, self), 'home')
            self.stack.add_named(build_search_page(Gtk, self), 'search')
            self.stack.add_named(build_lyrics_page(Gtk, self), 'lyrics')
            self.stack.add_named(build_report_page(Gtk, self), 'report')
            self.stack.add_named(build_platforms_page(Gtk, self), 'plugins')
            content_wrap.append(self.stack)
            content_wrap.append(self._build_player_bar())

            split.set_content(Adw.NavigationPage.new(content_wrap, '音乐空间'))
            root_box.append(split)
            self.win.set_content(root_box)
            self.win.present()

            self.refresh_bridge()
            GLib.timeout_add(150, self._tick_playback)

        def _build_sidebar(self) -> Gtk.Widget:
            sidebar_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            sidebar_box.add_css_class('coda-sidebar')
            sidebar_box.set_margin_top(12)
            sidebar_box.set_margin_start(12)
            sidebar_box.set_margin_end(12)

            nav_items = [
                ('home', '主页', 'go-home-symbolic'),
                ('search', '搜索', 'system-search-symbolic'),
                ('lyrics', '正在播放与歌词', 'audio-x-generic-symbolic'),
                ('report', '资料库与报告', 'emblem-favorite-symbolic'),
                ('plugins', '插件与跨端同步', 'application-x-addon-symbolic'),
            ]
            nav_list = Gtk.ListBox()
            for page_id, title, icon_name in nav_items:
                row = Gtk.ListBoxRow()
                row.page_id = page_id  # type: ignore[attr-defined]
                item_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
                item_box.set_margin_top(8)
                item_box.set_margin_bottom(8)
                item_box.set_margin_start(10)
                item_box.set_valign(Gtk.Align.CENTER)
                icon_img = Gtk.Image.new_from_icon_name(icon_name)
                icon_img.set_pixel_size(16)
                icon_img.set_valign(Gtk.Align.CENTER)
                item_box.append(icon_img)
                item_box.append(Gtk.Label(label=title, xalign=0, valign=Gtk.Align.CENTER))
                row.set_child(item_box)
                nav_list.append(row)
            nav_list.connect('row-activated', self._on_nav_changed)
            sidebar_box.append(nav_list)
            return sidebar_box

        def _build_player_bar(self) -> Gtk.Widget:
            player_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=8)
            player_bar.add_css_class('coda-floating-bar')
            self.now_playing_label = Gtk.Label(label='未在播放 · Coda-Omni', xalign=0, hexpand=True)
            self.time_label = Gtk.Label(label='0:00 / 0:00')
            self.time_label.add_css_class('coda-subtitle')
            prev_btn = Gtk.Button(icon_name='media-skip-backward-symbolic', tooltip_text='上一首')
            prev_btn.add_css_class('coda-icon-btn')
            prev_btn.connect('clicked', lambda _b: self._play_prev())
            play_btn = Gtk.Button(icon_name='media-playback-start-symbolic', tooltip_text='播放 / 暂停')
            play_btn.add_css_class('coda-icon-btn')
            play_btn.connect('clicked', lambda _b: self._toggle_play())
            next_btn = Gtk.Button(icon_name='media-skip-forward-symbolic', tooltip_text='下一首')
            next_btn.add_css_class('coda-icon-btn')
            next_btn.connect('clicked', lambda _b: self._play_next())
            fav_btn = Gtk.Button(icon_name='emblem-favorite-symbolic', tooltip_text='我喜欢')
            fav_btn.add_css_class('coda-icon-btn')
            fav_btn.connect('clicked', lambda _b: self._toggle_favorite())
            lrc_win_btn = Gtk.Button(icon_name='view-list-symbolic', tooltip_text='切换桌面歌词')
            lrc_win_btn.add_css_class('coda-icon-btn')
            lrc_win_btn.connect('clicked', lambda _b: self.desktop_lyrics.toggle())
            for w in (self.now_playing_label, self.time_label, fav_btn, prev_btn, play_btn, next_btn, lrc_win_btn):
                player_bar.append(w)
            return player_bar

        def on_install_repo_platforms(self, _btn: object) -> None:
            url = self.repo_entry.get_text().strip()
            if not url:
                return
            try:
                boot = self.bridge.set_bootstrap_config(url)
                self.repo_entry.set_text('')
                self.plugin_status_label.set_text(
                    f'已同步「{boot.get("catalogName", "云端平台目录")}」共 {len(boot.get("availablePlatforms", []))} 个平台'
                )
                self.refresh_bridge()
            except Exception as exc:
                self.plugin_status_label.set_text(f'同步目录失败：{exc}')

        def on_pull_sync(self, _btn: object) -> None:
            pulled = self.bridge.pull_sync_liked_songs()
            existing = {s.song_key for s in self.favorites}
            added = [s for s in pulled if s.song_key not in existing]
            self.favorites = added + self.favorites
            self._refresh_report_view()
            self.plugin_status_label.set_text(f'已从跨端快照合并 {len(added)} 首我喜欢的曲目')

        def on_save_bridge(self, _btn: object) -> None:
            self.bridge.set_base_url(self.bridge_entry.get_text())
            self.refresh_bridge()

        def refresh_bridge(self) -> None:
            online = self.bridge.check_health()
            if online:
                plugins = self.bridge.list_plugins()
                platforms = self.bridge.get_auth_summary()
                boot = self.bridge.get_bootstrap()
                self.recommend_tracks = self.bridge.fetch_recommend()
                self.plugin_status_label.set_text(f'音乐引擎在线 · 已接入 {len(platforms)} 个平台')
                render_platforms_list(Gtk, self, platforms)
                render_catalog_list(Gtk, self, list(boot.get('availablePlatforms', [])))
                render_plugins_list(Gtk, self, plugins)
            else:
                self.recommend_tracks = []
                self.plugin_status_label.set_text('当前处于本地离线播放模式')
                render_platforms_list(Gtk, self, [])
                render_catalog_list(Gtk, self, [])
                render_plugins_list(Gtk, self, [])
            self._render_song_list(self.home_list, 'home', self.local_tracks + self.recommend_tracks)

        def sync_platform_liked(self, source_id: str, name: str) -> None:
            liked = self.bridge.fetch_source_library_liked(source_id)
            existing = {s.song_key for s in self.favorites}
            added = [s for s in liked if s.song_key not in existing]
            self.favorites = added + self.favorites
            self._refresh_report_view()
            self.plugin_status_label.set_text(f'已同步「{name}」喜欢曲目 {len(added)} 首')

        def open_audio_dialog(self) -> None:
            dialog = Gtk.FileDialog(title='选择本地音频文件')

            def on_done(src: object, res: object) -> None:
                try:
                    files = src.open_multiple_finish(res)  # type: ignore[attr-defined]
                    paths = [f.get_path() for f in files if f.get_path()]
                    self.local_tracks = scan_local_audio_files(paths) + self.local_tracks
                    self._render_song_list(self.home_list, 'home', self.local_tracks + self.recommend_tracks)
                except Exception:
                    pass

            dialog.open_multiple(self.win, None, on_done)

        def open_plugin_dialog(self) -> None:
            dialog = Gtk.FileDialog(title='选择 .codaplugin 插件包')

            def on_done(src: object, res: object) -> None:
                try:
                    f = src.open_finish(res)  # type: ignore[attr-defined]
                    if f and f.get_path() and self.bridge.install_plugin_zip(f.get_path()):
                        self.refresh_bridge()
                except Exception:
                    pass

            dialog.open(self.win, None, on_done)

        def on_search(self, _btn: object) -> None:
            kw = self.search_entry.get_text().strip()
            if not kw:
                return
            matched = [s for s in self.local_tracks if kw.lower() in s.title.lower() or kw.lower() in s.artist_text.lower()]
            if self.bridge.check_health():
                matched.extend(self.bridge.aggregate_search_songs(kw))
            self.search_tracks = matched
            self._render_song_list(self.search_list, 'search', matched)

        def play_from_list(self, key: str, row: object) -> None:
            songs = self._active_lists.get(key, [])
            idx = getattr(row, 'song_index', 0)
            if not songs:
                return
            self._flush_history()
            self.engine.set_queue(songs, idx)
            self._play_current()

        def adjust_offset(self, delta_ms: int) -> None:
            self.lyric_offset_ms += delta_ms
            self.offset_label.set_text(f'歌词偏移：{self.lyric_offset_ms / 1000.0:+.1f}s')

        def _on_nav_changed(self, _lb: object, row: object) -> None:
            page_id = getattr(row, 'page_id', 'home')
            self.stack.set_visible_child_name(page_id)
            if page_id == 'report':
                self._refresh_report_view()
            elif page_id == 'plugins':
                self.refresh_bridge()

        def _render_song_list(self, listbox: object, key: str, songs: list[Song]) -> None:
            self._active_lists[key] = songs
            while child := listbox.get_first_child():  # type: ignore[attr-defined]
                listbox.remove(child)  # type: ignore[attr-defined]
            for idx, song in enumerate(songs):
                row = Gtk.ListBoxRow()
                row.song_index = idx  # type: ignore[attr-defined]
                row.set_child(
                    Gtk.Label(
                        label=f'{idx + 1}. {song.title} — {song.artist_text}',
                        xalign=0,
                        margin_top=8,
                        margin_bottom=8,
                        margin_start=10,
                    )
                )
                listbox.append(row)  # type: ignore[attr-defined]

        def _play_current(self) -> None:
            song = self.engine.current_song
            if not song:
                return
            self._session_started_ms = int(time.time() * 1000)
            if song.local_path:
                self.engine.play_uri(song.local_path)
                if song.local_lrc_path and Path(song.local_lrc_path).is_file():
                    self.lyrics = parse_lrc(Path(song.local_lrc_path).read_text(encoding='utf-8'))
                else:
                    self.lyrics = []
                self._render_comments([])
            else:
                resolved = self.bridge.resolve_audio(song)
                if resolved:
                    self.engine.play_uri(resolved[0])
                lrc, trans, roman = self.bridge.resolve_lyrics(song)
                self.lyrics = parse_lrc(lrc or '', trans, romanization_lrc=roman)
                self._render_comments(self.bridge.fetch_comments(song))
            self._render_lyrics_list()
            self.now_playing_label.set_text(f'{song.title} — {song.artist_text}')
            self.mpris.update_state(song.title, song.artist_text, True)

        def _render_lyrics_list(self) -> None:
            while child := self.lyrics_list.get_first_child():
                self.lyrics_list.remove(child)
            for line in self.lyrics:
                row = Gtk.ListBoxRow()
                txt = f'{line.text}  ({line.translation})' if line.translation else line.text
                row.set_child(Gtk.Label(label=txt, xalign=0, margin_top=4, margin_bottom=4, margin_start=8))
                self.lyrics_list.append(row)

        def _render_comments(self, items: list[object]) -> None:
            while child := self.comments_list.get_first_child():
                self.comments_list.remove(child)
            for c in items:
                row = Gtk.ListBoxRow()
                row.set_child(
                    Gtk.Label(
                        label=f'{c.nickname} (♥{c.liked_count}): {c.content}',  # type: ignore[attr-defined]
                        xalign=0,
                        margin_top=4,
                        margin_bottom=4,
                        margin_start=8,
                    )
                )
                self.comments_list.append(row)

        def _toggle_favorite(self) -> None:
            song = self.engine.current_song
            if not song:
                return
            if any(s.song_key == song.song_key for s in self.favorites):
                self.favorites = [s for s in self.favorites if s.song_key != song.song_key]
            else:
                self.favorites.insert(0, song)
            self._refresh_report_view()

        def _refresh_report_view(self) -> None:
            rep = build_listening_report(self.history, 30)
            self.report_summary_label.set_text(
                f'近 30 天听歌报告：累计 {rep.total_minutes} 分钟 · {rep.total_plays} 次播放 · {rep.unique_songs} 首曲目 · 偏爱 {rep.peak_hour:02d}:00'
            )
            self._render_song_list(self.fav_list, 'favorites', self.favorites)

        def _flush_history(self) -> None:
            song = self.engine.current_song
            if not song or self._session_started_ms <= 0:
                return
            now_ms = int(time.time() * 1000)
            elapsed = now_ms - self._session_started_ms
            self._session_started_ms = 0
            if elapsed >= 3000:
                self.history.insert(0, ListeningRecord(song_key=song.song_key, song=song, played_at_ms=now_ms, listened_ms=elapsed))

        def _toggle_play(self) -> None:
            playing = self.engine.toggle_play_pause()
            if self.engine.current_song:
                self.mpris.update_state(self.engine.current_song.title, self.engine.current_song.artist_text, playing)

        def _play_next(self) -> None:
            self._flush_history()
            if self.engine.move_next(manual=True):
                self._play_current()

        def _play_prev(self) -> None:
            self._flush_history()
            if self.engine.move_previous():
                self._play_current()

        def _on_track_ended(self) -> None:
            self._flush_history()
            if self.engine.move_next(manual=False):
                self._play_current()

        def _tick_playback(self) -> bool:
            pos = self.engine.get_position_ms()
            dur = self.engine.current_song.duration_ms if self.engine.current_song else 0
            self.time_label.set_text(f'{format_duration(pos)} / {format_duration(dur)}')
            if self.engine.is_playing and self.lyrics:
                idx = find_active_lyric_index(self.lyrics, pos, self.lyric_offset_ms)
                if 0 <= idx < len(self.lyrics):
                    line = self.lyrics[idx]
                    text = f'{line.text}\n{line.translation}' if line.translation else line.text
                    self.lyric_label.set_text(text)
                    self.desktop_lyrics.update_lyric(line.text, line.translation or '')
            return True

    app = CodaOmniLinuxApp()
    return int(app.run(sys.argv))


if __name__ == '__main__':
    raise SystemExit(main())
