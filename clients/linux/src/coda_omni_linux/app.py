"""Linux 原生 GTK4 + Libadwaita 透明悬浮桌面歌词窗口与主应用界面入口。"""

from __future__ import annotations

import sys
from pathlib import Path

from .audio_engine import NativeGStreamerEngine
from .bridge_client import BridgeClient
from .models import (
    ListeningRecord,
    LyricLine,
    Song,
    build_listening_report,
    find_active_lyric_index,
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
            self.lyrics: list[LyricLine] = []
            self.history: list[ListeningRecord] = []
            self.mpris = MprisController(
                on_play_pause=self._toggle_play,
                on_next=self._play_next,
                on_previous=self._play_prev,
            )

        def do_activate(self) -> None:
            Adw.StyleManager.get_default().set_color_scheme(Adw.ColorScheme.FORCE_DARK)
            win = Adw.ApplicationWindow(application=self, title='Coda-Omni · Linux 原生版')
            win.set_default_size(1160, 740)

            root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
            header = Adw.HeaderBar()
            root_box.append(header)

            split = Adw.NavigationSplitView(vexpand=True)
            sidebar_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
            sidebar_box.set_margin_top(12)
            sidebar_box.set_margin_start(12)
            sidebar_box.set_margin_end(12)

            nav_list = Gtk.ListBox()
            for title in ('推荐与本地离线', '聚合搜索', '同步歌词', '听歌报告', '插件中心 (.codaplugin)'):
                row = Gtk.ListBoxRow()
                lbl = Gtk.Label(label=title, xalign=0, margin_top=10, margin_bottom=10, margin_start=12)
                row.set_child(lbl)
                nav_list.append(row)
            sidebar_box.append(nav_list)
            split.set_sidebar(Adw.NavigationPage.new(sidebar_box, 'Coda-Omni'))

            content_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
            content_box.set_margin_top(20)
            content_box.set_margin_bottom(16)
            content_box.set_margin_start(24)
            content_box.set_margin_end(24)

            banner = Gtk.Label(
                label='好的音乐，没有“围墙”。（Linux GTK4 纯原生宿主 · 不内置任何商业平台插件）',
                xalign=0,
            )
            content_box.append(banner)

            action_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
            self.search_entry = Gtk.Entry(placeholder_text='聚合搜索已启用插件与本地曲库...', hexpand=True)
            search_btn = Gtk.Button(label='搜索')
            search_btn.connect('clicked', self._on_search)
            import_btn = Gtk.Button(label='导入本地音频')
            import_btn.connect('clicked', lambda _b: self._open_file_dialog(win))
            action_bar.append(self.search_entry)
            action_bar.append(search_btn)
            action_bar.append(import_btn)
            content_box.append(action_bar)

            self.track_list_box = Gtk.ListBox(vexpand=True)
            self.track_list_box.connect('row-activated', self._on_track_activated)
            scrolled = Gtk.ScrolledWindow(child=self.track_list_box, vexpand=True)
            content_box.append(scrolled)

            self.lyric_label = Gtk.Label(label='暂无同步歌词', xalign=0)
            content_box.append(self.lyric_label)

            # 底部原生播放控制栏
            player_bar = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
            self.now_playing_label = Gtk.Label(label='未在播放 · GTK4 + GStreamer 原生引擎', xalign=0, hexpand=True)
            prev_btn = Gtk.Button(label='上一首')
            prev_btn.connect('clicked', lambda _b: self._play_prev())
            play_btn = Gtk.Button(label='播放 / 暂停')
            play_btn.connect('clicked', lambda _b: self._toggle_play())
            next_btn = Gtk.Button(label='下一首')
            next_btn.connect('clicked', lambda _b: self._play_next())
            player_bar.append(self.now_playing_label)
            player_bar.append(prev_btn)
            player_bar.append(play_btn)
            player_bar.append(next_btn)
            content_box.append(player_bar)

            split.set_content(Adw.NavigationPage.new(content_box, '音乐空间'))
            root_box.append(split)
            win.set_content(root_box)
            win.present()

            GLib.timeout_add(150, self._tick_lyrics)

        def _open_file_dialog(self, parent: object) -> None:
            dialog = Gtk.FileDialog(title='选择本地音频文件')

            def on_done(src: object, res: object) -> None:
                try:
                    files = src.open_multiple_finish(res)  # type: ignore[attr-defined]
                    paths = [f.get_path() for f in files if f.get_path()]
                    imported = scan_local_audio_files(paths)
                    self.local_tracks = imported + self.local_tracks
                    self._render_tracks(self.local_tracks)
                except Exception:
                    pass

            dialog.open_multiple(parent, None, on_done)

        def _on_search(self, _btn: object) -> None:
            kw = self.search_entry.get_text().strip()
            if not kw:
                return
            matched = [s for s in self.local_tracks if kw.lower() in s.title.lower() or kw.lower() in s.artist_text.lower()]
            if self.bridge.check_health():
                matched.extend(self.bridge.aggregate_search_songs(kw))
            self._render_tracks(matched)

        def _render_tracks(self, songs: list[Song]) -> None:
            self._displayed = songs
            while child := self.track_list_box.get_first_child():
                self.track_list_box.remove(child)
            for idx, song in enumerate(songs):
                row = Gtk.ListBoxRow()
                row.song_index = idx  # type: ignore[attr-defined]
                row.set_child(Gtk.Label(label=f'{idx + 1}. {song.title} — {song.artist_text}', xalign=0, margin_top=8, margin_bottom=8, margin_start=10))
                self.track_list_box.append(row)

        def _on_track_activated(self, _lb: object, row: object) -> None:
            idx = getattr(row, 'song_index', 0)
            self.engine.set_queue(self._displayed, idx)
            self._play_current()

        def _play_current(self) -> None:
            song = self.engine.current_song
            if not song:
                return
            if song.local_path:
                self.engine.play_uri(song.local_path)
                if song.local_lrc_path and Path(song.local_lrc_path).is_file():
                    self.lyrics = parse_lrc(Path(song.local_lrc_path).read_text(encoding='utf-8'))
            else:
                resolved = self.bridge.resolve_audio(song)
                if resolved:
                    self.engine.play_uri(resolved[0])
                lrc, trans = self.bridge.resolve_lyrics(song)
                self.lyrics = parse_lrc(lrc or '', trans)
            self.now_playing_label.set_text(f'{song.title} — {song.artist_text}')
            self.mpris.update_state(song.title, song.artist_text, True)

        def _toggle_play(self) -> None:
            playing = self.engine.toggle_play_pause()
            if self.engine.current_song:
                self.mpris.update_state(self.engine.current_song.title, self.engine.current_song.artist_text, playing)

        def _play_next(self) -> None:
            if self.engine.move_next(manual=True):
                self._play_current()

        def _play_prev(self) -> None:
            if self.engine.move_previous():
                self._play_current()

        def _on_track_ended(self) -> None:
            if self.engine.move_next(manual=False):
                self._play_current()

        def _tick_lyrics(self) -> bool:
            if self.engine.is_playing and self.lyrics:
                idx = find_active_lyric_index(self.lyrics, self.engine.get_position_ms())
                if 0 <= idx < len(self.lyrics):
                    line = self.lyrics[idx]
                    text = f'{line.text}\n{line.translation}' if line.translation else line.text
                    self.lyric_label.set_text(text)
            return True

    app = CodaOmniLinuxApp()
    return int(app.run(sys.argv))


if __name__ == '__main__':
    raise SystemExit(main())
