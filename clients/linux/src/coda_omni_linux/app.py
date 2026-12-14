"""Linux 原生 GTK4 + Libadwaita 多页面主应用界面（推荐与本地、聚合搜索、同步歌词+桌面浮窗+评论、听歌报告、跨端同步与插件中心）。"""

from __future__ import annotations

import sys
import time
from pathlib import Path

from .audio_engine import NativeGStreamerEngine
from .bridge_client import BridgeClient
from .lyrics_window import DesktopLyricsWindowController
from .models import (
    ListeningRecord,
    LyricLine,
    Song,
    build_listening_report,
    find_active_lyric_index,
    format_duration,
    parse_lrc,
    scan_local_audio_files,
)
from .mpris_service import MprisController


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
            self.win = Adw.ApplicationWindow(application=self, title='Coda-Omni · Linux 原生版')
            self.win.set_default_size(1200, 760)

            root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
            root_box.append(Adw.HeaderBar())

            split = Adw.NavigationSplitView(vexpand=True)
            sidebar_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            sidebar_box.set_margin_top(12)
            sidebar_box.set_margin_start(12)
            sidebar_box.set_margin_end(12)

            nav_items = [
                ('home', '推荐与本地离线'),
                ('search', '聚合搜索'),
                ('lyrics', '同步歌词与评论'),
                ('report', '听歌报告与收藏'),
                ('plugins', '插件中心与跨端同步'),
            ]
            nav_list = Gtk.ListBox()
            for page_id, title in nav_items:
                row = Gtk.ListBoxRow()
                row.page_id = page_id  # type: ignore[attr-defined]
                row.set_child(Gtk.Label(label=title, xalign=0, margin_top=10, margin_bottom=10, margin_start=12))
                nav_list.append(row)
            nav_list.connect('row-activated', self._on_nav_changed)
            sidebar_box.append(nav_list)
            split.set_sidebar(Adw.NavigationPage.new(sidebar_box, 'Coda-Omni'))

            content_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            content_wrap.set_margin_top(16)
            content_wrap.set_margin_bottom(14)
            content_wrap.set_margin_start(22)
            content_wrap.set_margin_end(22)

            self.stack = Gtk.Stack(vexpand=True, hexpand=True)
            self.stack.add_named(self._build_home_page(), 'home')
            self.stack.add_named(self._build_search_page(), 'search')
            self.stack.add_named(self._build_lyrics_page(), 'lyrics')
            self.stack.add_named(self._build_report_page(), 'report')
            self.stack.add_named(self._build_plugins_page(), 'plugins')
            content_wrap.append(self.stack)

            player_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            self.now_playing_label = Gtk.Label(label='未在播放 · GTK4 + GStreamer 原生引擎', xalign=0, hexpand=True)
            self.time_label = Gtk.Label(label='0:00 / 0:00')
            prev_btn = Gtk.Button(label='上一首')
            prev_btn.connect('clicked', lambda _b: self._play_prev())
            play_btn = Gtk.Button(label='播放 / 暂停')
            play_btn.connect('clicked', lambda _b: self._toggle_play())
            next_btn = Gtk.Button(label='下一首')
            next_btn.connect('clicked', lambda _b: self._play_next())
            fav_btn = Gtk.Button(label='喜欢')
            fav_btn.connect('clicked', lambda _b: self._toggle_favorite())
            lrc_win_btn = Gtk.Button(label='桌面歌词')
            lrc_win_btn.connect('clicked', lambda _b: self.desktop_lyrics.toggle())
            for w in (self.now_playing_label, self.time_label, prev_btn, play_btn, next_btn, fav_btn, lrc_win_btn):
                player_bar.append(w)
            content_wrap.append(player_bar)

            split.set_content(Adw.NavigationPage.new(content_wrap, '音乐空间'))
            root_box.append(split)
            self.win.set_content(root_box)
            self.win.present()

            self._refresh_bridge()
            GLib.timeout_add(150, self._tick_playback)

        def _build_home_page(self) -> Gtk.Widget:
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            box.append(Gtk.Label(label='好的音乐，没有“围墙”。（Linux GTK4 纯原生宿主 · 不内置商业平台插件）', xalign=0))
            bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            import_btn = Gtk.Button(label='导入本地音频')
            import_btn.connect('clicked', lambda _b: self._open_audio_dialog())
            refresh_btn = Gtk.Button(label='刷新 Bridge 推荐')
            refresh_btn.connect('clicked', lambda _b: self._refresh_bridge())
            bar.append(import_btn)
            bar.append(refresh_btn)
            box.append(bar)

            self.home_list = Gtk.ListBox(vexpand=True)
            self.home_list.connect('row-activated', lambda _lb, row: self._play_from_list('home', row))
            box.append(Gtk.ScrolledWindow(child=self.home_list, vexpand=True))
            return box

        def _build_search_page(self) -> Gtk.Widget:
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            self.search_entry = Gtk.Entry(placeholder_text='聚合搜索已启用插件与本地曲库...', hexpand=True)
            search_btn = Gtk.Button(label='聚合搜索')
            search_btn.connect('clicked', self._on_search)
            bar.append(self.search_entry)
            bar.append(search_btn)
            box.append(bar)

            self.search_list = Gtk.ListBox(vexpand=True)
            self.search_list.connect('row-activated', lambda _lb, row: self._play_from_list('search', row))
            box.append(Gtk.ScrolledWindow(child=self.search_list, vexpand=True))
            return box

        def _build_lyrics_page(self) -> Gtk.Widget:
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            toolbar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            self.offset_label = Gtk.Label(label='歌词偏移：0.0s', xalign=0, hexpand=True)
            minus_btn = Gtk.Button(label='-0.5s')
            minus_btn.connect('clicked', lambda _b: self._adjust_offset(-500))
            plus_btn = Gtk.Button(label='+0.5s')
            plus_btn.connect('clicked', lambda _b: self._adjust_offset(500))
            toolbar.append(self.offset_label)
            toolbar.append(minus_btn)
            toolbar.append(plus_btn)
            box.append(toolbar)

            self.lyric_label = Gtk.Label(label='暂无同步歌词', xalign=0)
            box.append(self.lyric_label)
            self.lyrics_list = Gtk.ListBox(vexpand=True)
            box.append(Gtk.ScrolledWindow(child=self.lyrics_list, vexpand=True))

            box.append(Gtk.Label(label='歌曲评论', xalign=0))
            self.comments_list = Gtk.ListBox()
            box.append(Gtk.ScrolledWindow(child=self.comments_list, min_content_height=150))
            return box

        def _build_report_page(self) -> Gtk.Widget:
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            self.report_summary_label = Gtk.Label(label='近 30 天听歌报告：0 分钟 · 0 次播放 · 0 首曲目', xalign=0)
            box.append(self.report_summary_label)
            box.append(Gtk.Label(label='我喜欢的音乐', xalign=0))
            self.fav_list = Gtk.ListBox(vexpand=True)
            self.fav_list.connect('row-activated', lambda _lb, row: self._play_from_list('favorites', row))
            box.append(Gtk.ScrolledWindow(child=self.fav_list, vexpand=True))
            return box

        def _build_plugins_page(self) -> Gtk.Widget:
            box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            self.bridge_entry = Gtk.Entry(text=self.bridge.base_url, hexpand=True)
            conn_btn = Gtk.Button(label='连接 Bridge')
            conn_btn.connect('clicked', self._on_save_bridge)
            install_btn = Gtk.Button(label='安装 .codaplugin')
            install_btn.connect('clicked', lambda _b: self._open_plugin_dialog())
            bar.append(self.bridge_entry)
            bar.append(conn_btn)
            bar.append(install_btn)
            box.append(bar)

            sync_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            push_btn = Gtk.Button(label='推送喜欢到跨端快照')
            push_btn.connect('clicked', lambda _b: self.bridge.push_sync_snapshot(self.favorites))
            pull_btn = Gtk.Button(label='拉取合并跨端快照')
            pull_btn.connect('clicked', self._on_pull_sync)
            sync_bar.append(push_btn)
            sync_bar.append(pull_btn)
            box.append(sync_bar)

            self.plugin_status_label = Gtk.Label(label='插件桥接状态：检测中...', xalign=0)
            box.append(self.plugin_status_label)
            self.plugins_list = Gtk.ListBox(vexpand=True)
            box.append(Gtk.ScrolledWindow(child=self.plugins_list, vexpand=True))
            return box

        def _on_pull_sync(self, _btn: object) -> None:
            pulled = self.bridge.pull_sync_liked_songs()
            existing = {s.song_key for s in self.favorites}
            added = [s for s in pulled if s.song_key not in existing]
            self.favorites = added + self.favorites
            self._refresh_report_view()
            self.plugin_status_label.set_text(f'已从跨端快照合并 {len(added)} 首我喜欢的曲目')

        def _on_nav_changed(self, _lb: object, row: object) -> None:
            page_id = getattr(row, 'page_id', 'home')
            self.stack.set_visible_child_name(page_id)
            if page_id == 'report':
                self._refresh_report_view()
            elif page_id == 'plugins':
                self._refresh_bridge()

        def _on_save_bridge(self, _btn: object) -> None:
            self.bridge.set_base_url(self.bridge_entry.get_text())
            self._refresh_bridge()

        def _refresh_bridge(self) -> None:
            online = self.bridge.check_health()
            if online:
                plugins = self.bridge.list_plugins()
                self.recommend_tracks = self.bridge.fetch_recommend()
                self.plugin_status_label.set_text(f'Bridge 在线 ({self.bridge.base_url}) · 已加载 {len(plugins)} 个插件')
                self._render_plugins(plugins)
            else:
                self.recommend_tracks = []
                self.plugin_status_label.set_text('Bridge 未连接 · 当前处于纯本地离线播放模式')
                self._render_plugins([])
            self._render_song_list(self.home_list, 'home', self.local_tracks + self.recommend_tracks)

        def _render_plugins(self, plugins: list[dict[str, object]]) -> None:
            while child := self.plugins_list.get_first_child():
                self.plugins_list.remove(child)
            for p in plugins:
                manifest = p.get('manifest') if isinstance(p.get('manifest'), dict) else {}
                name = manifest.get('name', p.get('id', '未命名插件')) if isinstance(manifest, dict) else p.get('id')
                version = manifest.get('version', '1.0.0') if isinstance(manifest, dict) else '1.0.0'
                row = Gtk.ListBoxRow()
                row.set_child(Gtk.Label(label=f'{name} v{version} ({p.get("mode", "enabled")})', xalign=0, margin_top=8, margin_bottom=8, margin_start=10))
                self.plugins_list.append(row)

        def _open_audio_dialog(self) -> None:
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

        def _open_plugin_dialog(self) -> None:
            dialog = Gtk.FileDialog(title='选择 .codaplugin 插件包')

            def on_done(src: object, res: object) -> None:
                try:
                    f = src.open_finish(res)  # type: ignore[attr-defined]
                    if f and f.get_path() and self.bridge.install_plugin_zip(f.get_path()):
                        self._refresh_bridge()
                except Exception:
                    pass

            dialog.open(self.win, None, on_done)

        def _on_search(self, _btn: object) -> None:
            kw = self.search_entry.get_text().strip()
            if not kw:
                return
            matched = [s for s in self.local_tracks if kw.lower() in s.title.lower() or kw.lower() in s.artist_text.lower()]
            if self.bridge.check_health():
                matched.extend(self.bridge.aggregate_search_songs(kw))
            self.search_tracks = matched
            self._render_song_list(self.search_list, 'search', matched)

        def _render_song_list(self, listbox: object, key: str, songs: list[Song]) -> None:
            self._active_lists[key] = songs
            while child := listbox.get_first_child():  # type: ignore[attr-defined]
                listbox.remove(child)  # type: ignore[attr-defined]
            for idx, song in enumerate(songs):
                row = Gtk.ListBoxRow()
                row.song_index = idx  # type: ignore[attr-defined]
                row.set_child(Gtk.Label(label=f'{idx + 1}. {song.title} — {song.artist_text}', xalign=0, margin_top=8, margin_bottom=8, margin_start=10))
                listbox.append(row)  # type: ignore[attr-defined]

        def _play_from_list(self, key: str, row: object) -> None:
            songs = self._active_lists.get(key, [])
            idx = getattr(row, 'song_index', 0)
            if not songs:
                return
            self._flush_history()
            self.engine.set_queue(songs, idx)
            self._play_current()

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
                row.set_child(Gtk.Label(label=f'{c.nickname} (♥{c.liked_count}): {c.content}', xalign=0, margin_top=4, margin_bottom=4, margin_start=8))  # type: ignore[attr-defined]
                self.comments_list.append(row)

        def _adjust_offset(self, delta_ms: int) -> None:
            self.lyric_offset_ms += delta_ms
            self.offset_label.set_text(f'歌词偏移：{self.lyric_offset_ms / 1000.0:+.1f}s')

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
