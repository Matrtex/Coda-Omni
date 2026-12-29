"""Linux 原生 GTK4 + Libadwaita 主应用外壳：装配侧栏导航、悬浮播控条、Toast 提示、五大页面模块与播放状态调度。"""

from __future__ import annotations

import json
import re
import sys
import time
from pathlib import Path
from typing import Any

_LOCAL_OR_PRIVATE_HINT_RE = re.compile(
    r'SSRF|内网|本地|localhost|127\.\d+\.\d+\.\d+|10\.\d+\.\d+\.\d+|192\.168\.\d+\.\d+|169\.254\.\d+\.\d+|::1',
    re.IGNORECASE,
)


def format_bootstrap_error(boot: dict[str, Any]) -> str:
    """将插件目录加载错误脱敏映射为明确引导文案，禁止向界面透出内网 URL。"""
    code = str(boot.get('errorCode') or '').strip()
    err = str(boot.get('error') or '').strip()
    repo = str(boot.get('repoUrl') or '').strip()
    mode = str(boot.get('discoveryMode') or '').strip()
    if code == 'local_repo_blocked' or _LOCAL_OR_PRIVATE_HINT_RE.search(err) or _LOCAL_OR_PRIVATE_HINT_RE.search(repo):
        return '当前插件源指向本地或内网地址并被安全规则拦截，请在高级扩展实验室点击「恢复自动发现」重置为默认社区源'
    if mode == 'custom' or code == 'custom_repo_failed':
        return '当前自定义插件源暂不可用，请在高级扩展实验室点击「恢复自动发现」重置为默认社区源'
    return '检查更新失败，请检查网络或代理设置后重试'


def format_bootstrap_exception(exc: Exception, *, repo_url: str = '', mode: str = 'community') -> str:
    """将重置或切换自定义插件源时的底层异常脱敏映射为安全提示，禁止直接展示原始异常。"""
    return format_bootstrap_error({'error': str(exc), 'repoUrl': repo_url, 'discoveryMode': mode})

from .core.bridge_client import BridgeClient
from .core.models import (
    ListeningRecord,
    LyricLine,
    Song,
    build_listening_report,
    find_active_lyric_index,
    format_comment_count_compact,
    format_duration,
    parse_lrc,
    scan_local_audio_files,
)
from .media.audio_engine import NativeGStreamerEngine
from .media.mpris_service import MprisController
from .ui.icons import ThemeWaveRippleOverlay, create_coda_icon, get_coda_icon_path
from .ui.lyrics_window import DesktopLyricsWindowController
from .ui.pages.home_page import build_home_page
from .ui.pages.lyrics_page import build_lyrics_page
from .ui.pages.platforms_page import (
    build_platforms_page,
    render_catalog_list,
    render_platforms_list,
    render_plugins_list,
    sync_force_update_banner,
)
from .ui.pages.report_page import build_report_page
from .ui.pages.search_page import build_search_page
from .ui.pages.settings_page import build_settings_page
from .ui.player_helpers import (
    ToastBannerController,
    build_player_bar,
    build_sidebar,
    refresh_queue_popover,
    refresh_sidebar_rail,
)
from .ui.quality_picker import QualityPicker
from .ui.theme import apply_coda_css

EMPTY_TRACK_TOAST = '当前暂无正在播放的音乐，请先在主页或搜索中选择歌曲'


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
            self.comment_sort = 'hot'
            self.comment_total = 0
            self.disclaimer_accepted = False
            self.history: list[ListeningRecord] = []
            self._session_started_ms = 0
            self._active_lists: dict[str, list[Song]] = {}
            self.desktop_lyrics = DesktopLyricsWindowController(self)
            self.mpris = MprisController(
                on_play_pause=self._toggle_play,
                on_next=self._play_next,
                on_previous=self._play_prev,
            )

        def _settings_path(self) -> Path:
            cfg = Path.home() / '.config' / 'coda-omni'
            cfg.mkdir(parents=True, exist_ok=True)
            return cfg / 'settings.json'

        def _load_theme_pref(self) -> bool:
            try:
                raw = json.loads(self._settings_path().read_text(encoding='utf-8'))
                return bool(raw.get('is_light_theme', False))
            except Exception:
                return False

        def _save_theme_pref(self, is_light: bool) -> None:
            try:
                self._settings_path().write_text(
                    json.dumps({'is_light_theme': is_light}, ensure_ascii=False, indent=2),
                    encoding='utf-8',
                )
            except Exception:
                pass

        def do_shutdown(self) -> None:
            if hasattr(self, 'quality_picker'):
                self.quality_picker.close()
            super().do_shutdown()

        def do_activate(self) -> None:
            self.is_light_theme = self._load_theme_pref()
            init_scheme = (
                getattr(Adw.ColorScheme, 'FORCE_LIGHT', Adw.ColorScheme.FORCE_DARK)
                if self.is_light_theme
                else Adw.ColorScheme.FORCE_DARK
            )
            Adw.StyleManager.get_default().set_color_scheme(init_scheme)
            apply_coda_css()
            self.win = Adw.ApplicationWindow(application=self, title='Coda-Omni · Linux 原生版')
            if self.is_light_theme and hasattr(self.win, 'add_css_class'):
                self.win.add_css_class('coda-light')
            self.win.set_default_size(1200, 760)

            root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
            header = Adw.HeaderBar()
            self.settings_btn = Gtk.Button(tooltip_text='设置与关于（检查更新 / 热更新）')
            self.settings_btn.add_css_class('coda-icon-btn')
            self.settings_btn.set_child(create_coda_icon(Gtk, 'settings', 17, 'preferences-system-symbolic'))
            self.settings_btn.connect('clicked', self._on_open_settings)
            self.theme_toggle_btn = Gtk.Button(tooltip_text='切换到浅色外观')
            self.theme_toggle_btn.add_css_class('coda-icon-btn')
            self.theme_toggle_btn.set_child(create_coda_icon(Gtk, 'theme_light', 17, 'weather-clear-symbolic'))
            self.theme_toggle_btn.connect('clicked', self._on_toggle_theme)
            if hasattr(header, 'pack_end'):
                header.pack_end(self.theme_toggle_btn)
                header.pack_end(self.settings_btn)
            root_box.append(header)

            split = Adw.NavigationSplitView(vexpand=True)
            split.set_sidebar(Adw.NavigationPage.new(build_sidebar(Gtk, self), 'Coda-Omni'))

            content_wrap = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=12)
            content_wrap.set_margin_top(18)
            content_wrap.set_margin_bottom(14)
            content_wrap.set_margin_start(24)
            content_wrap.set_margin_end(24)

            self.stack = Gtk.Stack(vexpand=True, hexpand=True)
            self.stack.add_named(build_home_page(Gtk, self), 'home')
            self.stack.add_named(build_search_page(Gtk, self), 'search')
            self.stack.add_named(build_report_page(Gtk, self), 'report')
            self.stack.add_named(build_platforms_page(Gtk, self), 'plugins')
            self.stack.add_named(build_settings_page(Gtk, self), 'settings')
            content_wrap.append(self.stack)
            content_wrap.append(build_player_bar(Gtk, self))

            split.set_content(Adw.NavigationPage.new(content_wrap, '音乐空间'))
            self.root_stack = Gtk.Stack(vexpand=True, hexpand=True)
            self.root_stack.add_named(split, 'browse')
            if hasattr(self, 'quality_picker'):
                self.quality_picker.close()
            self.quality_picker = QualityPicker(Gtk, GLib, self)
            self.root_stack.add_named(build_lyrics_page(Gtk, self), 'lyrics')
            self._last_browse_page = 'home'
            root_box.append(self.root_stack)

            self.theme_wave = ThemeWaveRippleOverlay(Gtk, GLib)
            self.toast = ToastBannerController(Gtk, GLib)
            if hasattr(Gtk, 'Overlay'):
                overlay = Gtk.Overlay(child=root_box)
                if hasattr(overlay, 'add_overlay'):
                    overlay.add_overlay(self.theme_wave.widget)
                    overlay.add_overlay(self.toast.label)
                self.win.set_content(overlay)
            else:
                self.win.set_content(root_box)
            self.win.present()

            self.refresh_bridge()
            refresh_queue_popover(Gtk, self)
            GLib.timeout_add(150, self._tick_playback)

        def show_toast(self, message: str) -> None:
            if hasattr(self, 'toast'):
                self.toast.show(message)

        def _on_toggle_theme(self, _btn: object) -> None:
            self.is_light_theme = not self.is_light_theme
            self._save_theme_pref(self.is_light_theme)
            scheme = (
                getattr(Adw.ColorScheme, 'FORCE_LIGHT', Adw.ColorScheme.FORCE_DARK)
                if self.is_light_theme
                else Adw.ColorScheme.FORCE_DARK
            )
            Adw.StyleManager.get_default().set_color_scheme(scheme)
            if self.is_light_theme:
                self.win.add_css_class('coda-light')
                self.theme_toggle_btn.set_child(create_coda_icon(Gtk, 'theme_dark', 17, 'weather-clear-night-symbolic'))
            else:
                if hasattr(self.win, 'remove_css_class'):
                    self.win.remove_css_class('coda-light')
                self.theme_toggle_btn.set_child(create_coda_icon(Gtk, 'theme_light', 17, 'weather-clear-symbolic'))
            self.theme_wave.trigger(to_light=self.is_light_theme)

        def _on_open_settings(self, _btn: object) -> None:
            self.root_stack.set_visible_child_name('browse')
            self.stack.set_visible_child_name('settings')

        def _on_select_source_lens(self, source_id: str) -> None:
            self._selected_source_id = source_id
            for sid, btn in getattr(self, '_rail_buttons', []):
                if sid == source_id:
                    btn.add_css_class('coda-rail-active')  # type: ignore[attr-defined]
                elif hasattr(btn, 'remove_css_class'):
                    btn.remove_css_class('coda-rail-active')  # type: ignore[attr-defined]
            pool = self.local_tracks + self.recommend_tracks
            if source_id != 'aggregate':
                filtered = [s for s in pool if s.source_id == source_id]
                pool = filtered or pool
            self._render_song_list(self.home_list, 'home', pool)
            self.root_stack.set_visible_child_name('browse')
            self.stack.set_visible_child_name('home')

        def on_refresh_catalog(self, _btn: object) -> None:
            boot = self.bridge.get_bootstrap(refresh=True)
            sync_force_update_banner(self, boot.get('pluginUpdateStatus'))
            self.disclaimer_accepted = bool(boot.get('disclaimerAccepted'))
            items = list(boot.get('availablePlatforms', []))
            render_catalog_list(Gtk, self, items)
            err = str(boot.get('error') or '').strip()
            if err and not boot.get('stale'):
                self.plugin_status_label.set_text(format_bootstrap_error(boot))
            else:
                self.plugin_status_label.set_text(
                    f'已刷新「{boot.get("catalogName", "社区扩展目录")}」，发现 {len(items)} 个扩展'
                )

        def on_reset_discovery(self, _btn: object) -> None:
            try:
                boot = self.bridge.set_bootstrap_config('', reset=True)
                self.repo_entry.set_text('')
                if str(boot.get('error') or '').strip() and not boot.get('stale'):
                    self.plugin_status_label.set_text(format_bootstrap_error(boot))
                else:
                    self.plugin_status_label.set_text(
                        f'已恢复社区自动发现，找到 {len(boot.get("availablePlatforms", []))} 个扩展'
                    )
                self.refresh_bridge()
            except Exception as exc:
                self.plugin_status_label.set_text(format_bootstrap_exception(exc, mode='community'))

        def on_install_repo_platforms(self, _btn: object) -> None:
            url = self.repo_entry.get_text().strip()
            if not url:
                self.on_reset_discovery(_btn)
                return
            try:
                boot = self.bridge.set_bootstrap_config(url)
                self.plugin_status_label.set_text(
                    f'已切换「{boot.get("catalogName", "自定义扩展目录")}」共 {len(boot.get("availablePlatforms", []))} 个扩展'
                )
                self.refresh_bridge()
            except Exception as exc:
                self.plugin_status_label.set_text(
                    format_bootstrap_exception(exc, repo_url=url, mode='custom')
                )

        def on_pull_sync(self, _btn: object) -> None:
            pulled = self.bridge.pull_sync_liked_songs()
            existing = {s.song_key for s in self.favorites}
            added = [s for s in pulled if s.song_key not in existing]
            self.favorites = added + self.favorites
            self._refresh_report_view()
            self.plugin_status_label.set_text(f'已从跨端快照合并 {len(added)} 首我喜欢的曲目')

        def on_save_bridge(self, _btn: object) -> None:
            previous = self.bridge.base_url
            if self.bridge.set_base_url(self.bridge_entry.get_text()) != previous:
                self.quality_picker.reset_bridge()
            self.refresh_bridge()

        def refresh_bridge(self) -> None:
            online = self.bridge.check_health()
            if online:
                plugins = self.bridge.list_plugins()
                platforms = self.bridge.get_auth_summary()
                boot = self.bridge.get_bootstrap()
                sync_force_update_banner(self, boot.get('pluginUpdateStatus') or self.bridge.get_plugin_update_status())
                self.disclaimer_accepted = bool(boot.get('disclaimerAccepted'))
                self.recommend_tracks = self.bridge.fetch_recommend()
                self.plugin_status_label.set_text(
                    f'音乐引擎在线 · 已下载 {len(platforms)} 个平台插件'
                    if platforms
                    else '音乐引擎在线 · 尚未下载音乐平台插件（请在下方点击下载）'
                )
                refresh_sidebar_rail(Gtk, self, platforms)
                render_platforms_list(Gtk, self, platforms)
                render_catalog_list(Gtk, self, list(boot.get('availablePlatforms', [])))
                render_plugins_list(Gtk, self, plugins)
            else:
                self.recommend_tracks = []
                self.plugin_status_label.set_text('当前处于本地离线播放模式')
                refresh_sidebar_rail(Gtk, self, [])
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

        def play_queue_index(self, index: int) -> None:
            self._flush_history()
            if self.engine.jump_to(index):
                self._play_current()
                if hasattr(self, 'queue_popover') and hasattr(self.queue_popover, 'popdown'):
                    self.queue_popover.popdown()

        def open_queue_fallback(self) -> None:
            tracks, _ = self.engine.queue_snapshot()
            if not tracks:
                self.show_toast(EMPTY_TRACK_TOAST)
                return
            self.root_stack.set_visible_child_name('lyrics')

        def adjust_offset(self, delta_ms: int) -> None:
            self.lyric_offset_ms += delta_ms
            self.offset_label.set_text(f'歌词偏移：{self.lyric_offset_ms / 1000.0:+.1f}s')

        def close_now_playing(self) -> None:
            self.root_stack.set_visible_child_name('browse')
            self.stack.set_visible_child_name(getattr(self, '_last_browse_page', 'home'))

        def _on_nav_changed(self, _lb: object, row: object) -> None:
            page_id = getattr(row, 'page_id', 'home')
            if page_id == 'lyrics':
                self.root_stack.set_visible_child_name('lyrics')
            else:
                self._last_browse_page = page_id
                self.root_stack.set_visible_child_name('browse')
                self.stack.set_visible_child_name(page_id)
            for pid, icon_name, nav_row, icon_img in getattr(self, '_nav_entries', []):
                active = pid == page_id
                if active:
                    nav_row.add_css_class('coda-nav-active')  # type: ignore[attr-defined]
                elif hasattr(nav_row, 'remove_css_class'):
                    nav_row.remove_css_class('coda-nav-active')  # type: ignore[attr-defined]
                path = get_coda_icon_path(icon_name, active=active)
                if path is not None and hasattr(icon_img, 'set_from_file'):
                    icon_img.set_from_file(str(path))  # type: ignore[attr-defined]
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
            preferred = self.quality_picker.bind(song)
            if not song:
                return
            self._session_started_ms = int(time.time() * 1000)
            if song.local_path:
                self.engine.play_uri(song.local_path)
                if song.local_lrc_path and Path(song.local_lrc_path).is_file():
                    self.lyrics = parse_lrc(Path(song.local_lrc_path).read_text(encoding='utf-8'))
                else:
                    self.lyrics = []
                self._render_comments([], 0)
            else:
                resolved = self.bridge.resolve_audio(song, preferred)
                if resolved:
                    self.engine.play_uri(resolved.url)
                    self.quality_picker.set_audio(song, resolved)
                lrc, trans, roman = self.bridge.resolve_lyrics(song)
                self.lyrics = parse_lrc(lrc or '', trans, romanization_lrc=roman)
                items, total = self.bridge.fetch_comments_with_total(song, sort=self.comment_sort)
                self._render_comments(items, total)
            self._render_lyrics_list()
            refresh_queue_popover(Gtk, self)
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

        def switch_comment_sort(self, sort: str) -> None:
            self.comment_sort = sort
            for mode, btn in getattr(self, 'comment_sort_buttons', {}).items():
                if mode == sort:
                    btn.add_css_class('active')
                elif hasattr(btn, 'remove_css_class'):
                    btn.remove_css_class('active')
            song = self.engine.current_song
            if not song or song.local_path:
                return
            items, total = self.bridge.fetch_comments_with_total(song, sort=sort)
            self._render_comments(items, total)

        def _render_comments(self, items: list[object], total: int = 0) -> None:
            self.comment_total = total
            compact = format_comment_count_compact(total)
            if hasattr(self, 'comments_count_label'):
                self.comments_count_label.set_text(compact)
            while child := self.comments_list.get_first_child():
                self.comments_list.remove(child)
            for c in items:
                row = Gtk.ListBoxRow()
                date_part = f' · {c.time_label}' if getattr(c, 'time_label', '') else ''
                row.set_child(
                    Gtk.Label(
                        label=f'{c.nickname}{date_part}  (👍 {c.liked_count:,})\n{c.content}',  # type: ignore[attr-defined]
                        xalign=0,
                        wrap=True,
                        margin_top=6,
                        margin_bottom=6,
                        margin_start=8,
                    )
                )
                self.comments_list.append(row)

        def _toggle_favorite(self) -> None:
            song = self.engine.current_song
            if not song:
                self.show_toast(EMPTY_TRACK_TOAST)
                return
            if any(s.song_key == song.song_key for s in self.favorites):
                self.favorites = [s for s in self.favorites if s.song_key != song.song_key]
                self.show_toast(f'已取消喜欢：{song.title}')
            else:
                self.favorites.insert(0, song)
                self.show_toast(f'已添加到我喜欢：{song.title}')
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
            if not self.engine.current_song:
                self.show_toast(EMPTY_TRACK_TOAST)
                return
            playing = self.engine.toggle_play_pause()
            self.mpris.update_state(self.engine.current_song.title, self.engine.current_song.artist_text, playing)

        def _play_next(self) -> None:
            if not self.engine.current_song:
                self.show_toast(EMPTY_TRACK_TOAST)
                return
            self._flush_history()
            if self.engine.move_next(manual=True):
                self._play_current()

        def _play_prev(self) -> None:
            if not self.engine.current_song:
                self.show_toast(EMPTY_TRACK_TOAST)
                return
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
