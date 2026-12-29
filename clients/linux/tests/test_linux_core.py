"""Linux 原生端全量单元测试：覆盖 YRC/TTML 逐字解析、队列、报告、MPRIS 控制器及标准库 HTTP 服务器真端到端联调。"""

from __future__ import annotations

import json
import sys
import tempfile
import threading
import time
import types
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from unittest import mock

from coda_omni_linux.core.bridge_client import BridgeClient
from coda_omni_linux.core.models import (
    ListeningRecord,
    Song,
    build_listening_report,
    find_active_lyric_index,
    format_comment_count_compact,
    format_duration,
    format_quality_label,
    parse_lrc,
)
from coda_omni_linux.media.audio_engine import NativeGStreamerEngine
from coda_omni_linux.media.mpris_service import MprisController


class LinuxCoreParityTest(unittest.TestCase):
    def test_format_helpers(self) -> None:
        self.assertEqual(format_duration(245_000), '4:05')
        self.assertEqual(format_quality_label('lossless', 935_088), '无损 · 935.1 kbps')
        self.assertEqual(format_quality_label('exhigh', 320_000), '极高 · 320 kbps')
        self.assertEqual(format_comment_count_compact(0), '')
        self.assertEqual(format_comment_count_compact(None), '')
        self.assertEqual(format_comment_count_compact(680), '680')
        self.assertEqual(format_comment_count_compact(999), '999')
        self.assertEqual(format_comment_count_compact(1000), '999+')
        self.assertEqual(format_comment_count_compact(20_000), '2万')
        self.assertEqual(format_comment_count_compact(22_400), '2.2万')
        self.assertEqual(format_comment_count_compact(100_000), '10万+')
        self.assertEqual(format_quality_label('Studio-X'), '未知音质')
        self.assertEqual(format_quality_label('Studio-X', label='录音室母带'), '录音室母带')

    def test_lrc_yrc_ttml_and_cursor(self) -> None:
        lines = parse_lrc(
            '[00:00.00]作词：林夕\n[00:10.00]第一句正文\n[00:16.00]第二句正文\n[00:22.00]第三句正文\n[00:28.00]第四句正文',
            '[00:10.05]First line',
            filter_metadata=True,
        )
        self.assertEqual(len(lines), 4)
        kept = parse_lrc(
            '[00:00.00]作词：林夕\n[00:05.00]作曲：陈辉阳\n[00:10.00]第一句正文\n[00:16.00]第二句正文',
        )
        self.assertEqual(kept[0].text, '作词：林夕')
        self.assertEqual(lines[0].text, '第一句正文')
        self.assertEqual(lines[0].translation, 'First line')
        self.assertEqual(find_active_lyric_index(lines, 17_000), 1)

        yrc = parse_lrc('[1000,2000](1000,500,0)春(1500,500,0)风')
        self.assertEqual(len(yrc), 1)
        self.assertEqual(yrc[0].text, '春风')
        self.assertEqual(len(yrc[0].words), 2)

        ttml = parse_lrc(
            '<tt><body><div><p begin="00:02.000" end="00:05.000" ttm:agent="v2">'
            '<span begin="00:02.000" end="00:03.000">夜</span><span begin="00:03.000" end="00:05.000">曲</span>'
            '<span ttm:role="x-translation">Nocturne</span>'
            '<span ttm:role="x-roman">ye qu</span></p></div></body></tt>'
        )
        self.assertEqual(len(ttml), 1)
        self.assertEqual(ttml[0].text, '夜曲')
        self.assertEqual(ttml[0].translation, 'Nocturne')
        self.assertEqual(ttml[0].romanization, 'ye qu')
        self.assertTrue(ttml[0].is_secondary_agent)

        qrc = parse_lrc(
            '[ti:测试]\n[1000,2500]夜(1000,400)色(1400,600)(合)(2000,500) &amp; 风(2500,1000)',
            '[1080,2500]Night(1080,500) &amp; Wind(1580,500)',
            filter_metadata=False,
        )
        self.assertEqual(len(qrc), 1)
        self.assertEqual(qrc[0].text, '夜色(合) & 风')
        self.assertEqual(qrc[0].translation, 'Night & Wind')

        krc = parse_lrc('[1000,2000]男：<200,500,0>星<700,600,0>河', filter_metadata=False)
        self.assertEqual(krc[0].text, '男：星河')
        self.assertEqual(krc[0].words[0].end_ms, 1200)

        aligned = parse_lrc(
            '[00:10.00]第一句\n[00:10.25]插句无译文\n[00:15.00]第二句',
            '[00:10.00]Line One\n[00:15.12]Line Two',
            filter_metadata=False,
        )
        self.assertEqual(aligned[0].translation, 'Line One')
        self.assertIsNone(aligned[1].translation)
        self.assertEqual(aligned[2].translation, 'Line Two')

        barrier = parse_lrc('[01:20.00]第一句\n[01:25.00]\n[01:35.00]第二句', filter_metadata=False)
        self.assertEqual(len(barrier), 2)
        self.assertEqual(barrier[0].end_ms, 85_000)

    def test_queue_report_and_mpris(self) -> None:
        s1 = Song(id='1', source_id='local', title='夜曲', artist_text='周杰伦')
        s2 = Song(id='2', source_id='local', title='海浪', artist_text='落日飞车')
        engine = NativeGStreamerEngine()
        engine.set_queue([s1, s2], 0)
        self.assertEqual(engine.current_song, s1)
        self.assertEqual(engine.move_next(), s2)
        self.assertEqual(engine.move_next(), s1)

        report = build_listening_report(
            [ListeningRecord(song_key=s1.song_key, song=s1, played_at_ms=int(time.time() * 1000), listened_ms=240_000)]
        )
        self.assertEqual(report.total_plays, 1)
        self.assertEqual(report.total_minutes, 4)

        mpris = MprisController(lambda: None, lambda: None, lambda: None)
        mpris.update_state('夜曲', '周杰伦', True)

    def test_bridge_client_end_to_end_http(self) -> None:
        state: dict[str, str] = {'sync': '{"snapshot":null}'}

        class Handler(BaseHTTPRequestHandler):
            def log_message(self, format: str, *args: object) -> None:
                return

            def _send(self, code: int, body: str) -> None:
                raw = body.encode('utf-8')
                self.send_response(code)
                self.send_header('Content-Type', 'application/json; charset=utf-8')
                self.send_header('Content-Length', str(len(raw)))
                self.end_headers()
                self.wfile.write(raw)

            def do_GET(self) -> None:
                if self.path == '/api/health':
                    self._send(200, '{"ok":true}')
                elif self.path == '/api/recommend':
                    self._send(200, '{"tracks":[{"id":"rec1","sourceId":"p1","title":"Linux测试曲","artists":[{"name":"歌手A"}],"durationMs":200000}]}')
                elif self.path == '/api/sync':
                    self._send(200, state['sync'])
                else:
                    self._send(200, '{"plugins":[]}')

            def do_POST(self) -> None:
                length = int(self.headers.get('Content-Length', '0'))
                _ = self.rfile.read(length)
                if self.path == '/api/aggregate/search':
                    self._send(200, '{"results":[{"sourceId":"p1","items":[{"id":"s1","title":"搜索结果","artists":[{"name":"歌手B"}]}]}]}')
                elif self.path == '/api/playback/resolve':
                    self._send(200, '{"audio":{"url":"https://example.invalid/s1.flac","quality":"lossless","bitrate":960000}}')
                elif self.path == '/api/playback/qualities':
                    self._send(200, '{"qualities":[{"id":"Studio-X","label":"原始音质"}]}')
                elif self.path == '/api/lyrics/resolve':
                    self._send(200, '{"lyrics":{"lrc":"[00:01.00]Linux真实联调歌词"}}')
                elif self.path == '/api/comments':
                    self._send(200, '{"total":22400,"items":[{"id":"c1","content":"清澈透亮","likedCount":18,"user":{"nickname":"企鹅用户"}}]}')
                else:
                    self._send(200, '{"ok":true}')

            def do_PUT(self) -> None:
                length = int(self.headers.get('Content-Length', '0'))
                state['sync'] = self.rfile.read(length).decode('utf-8')
                self._send(200, '{"ok":true}')

            def do_PATCH(self) -> None:
                self._send(200, '{"ok":true}')

        server = ThreadingHTTPServer(('127.0.0.1', 0), Handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            client = BridgeClient(f'http://127.0.0.1:{server.server_address[1]}')
            self.assertTrue(client.check_health())
            rec = client.fetch_recommend()
            self.assertEqual(rec[0].title, 'Linux测试曲')
            searched = client.aggregate_search_songs('demo')
            self.assertEqual(searched[0].title, '搜索结果')
            audio = client.resolve_audio(searched[0])
            self.assertIsNotNone(audio)
            self.assertEqual(client.fetch_track_qualities(searched[0]).options[0].key, 'Studio-X')
            lrc, _, _ = client.resolve_lyrics(searched[0])
            self.assertIn('Linux真实联调歌词', lrc or '')
            cmts, total = client.fetch_comments_with_total(searched[0])
            self.assertEqual(cmts[0].nickname, '企鹅用户')
            self.assertEqual(total, 22400)
            self.assertEqual(format_comment_count_compact(total), '2.2万')
            self.assertTrue(client.set_plugin_mode('p1', 'match-only'))
            self.assertTrue(client.install_lx_script('// lx'))
            self.assertTrue(client.push_sync_snapshot(rec))
            pulled = client.pull_sync_liked_songs()
            self.assertEqual(json.loads(state['sync'])['snapshot']['deviceId'], 'linux-native')
            self.assertEqual(pulled[0].title, 'Linux测试曲')
        finally:
            server.shutdown()
            server.server_close()

    def test_gtk4_pages_and_callbacks_wiring(self) -> None:
        """使用轻量 GTK4/Adw 桩对象实际执行 app.main()，验证拆分后的 5 个页面构建器与全部回调绑定。"""

        class FakeWidget:
            def __init__(self, **kwargs: object) -> None:
                self.props = dict(kwargs)
                self.children: list[FakeWidget] = []
                self.signals: dict[str, list[object]] = {}
                self.css_classes: list[str] = []
                self.text = str(kwargs.get('text', kwargs.get('label', '')))
                self.child: object = kwargs.get('child')

            def append(self, child: object) -> None:
                self.children.append(child)  # type: ignore[arg-type]

            def remove(self, child: object) -> None:
                if child in self.children:
                    self.children.remove(child)  # type: ignore[arg-type]

            def get_first_child(self) -> object | None:
                return self.children[0] if self.children else None

            def set_child(self, child: object) -> None:
                self.child = child

            def add_css_class(self, cls: str) -> None:
                self.css_classes.append(cls)

            def remove_css_class(self, cls: str) -> None:
                if cls in self.css_classes:
                    self.css_classes.remove(cls)

            def pack_end(self, child: object) -> None:
                self.children.append(child)  # type: ignore[arg-type]

            def add_overlay(self, child: object) -> None:
                self.children.append(child)  # type: ignore[arg-type]

            def set_can_target(self, _v: bool) -> None:
                return

            def set_visible(self, v: bool) -> None:
                self.props['visible'] = v

            def set_sensitive(self, v: bool) -> None:
                self.props['sensitive'] = v

            def set_draw_func(self, fn: object) -> None:
                self.props['draw_func'] = fn

            def queue_draw(self) -> None:
                return

            def connect(self, sig: str, cb: object) -> None:
                self.signals.setdefault(sig, []).append(cb)

            def emit(self, sig: str, *args: object) -> None:
                for cb in list(self.signals.get(sig, [])):
                    cb(self, *args)  # type: ignore[operator]

            def set_text(self, val: str) -> None:
                self.text = val

            def get_text(self) -> str:
                return self.text

            def set_margin_top(self, _v: int) -> None:
                return

            def set_margin_bottom(self, _v: int) -> None:
                return

            def set_margin_start(self, _v: int) -> None:
                return

            def set_margin_end(self, _v: int) -> None:
                return

            def set_valign(self, _v: object) -> None:
                return

            def set_halign(self, _v: object) -> None:
                return

            def set_label(self, val: str) -> None:
                self.text = val

            def set_popover(self, pop: object) -> None:
                self.props['popover'] = pop

            def popdown(self) -> None:
                self.props['popped'] = False

            def set_pixel_size(self, _v: int) -> None:
                return

            def set_default_size(self, _w: int, _h: int) -> None:
                return

            def set_decorated(self, _v: bool) -> None:
                return

            def set_resizable(self, _v: bool) -> None:
                return

            def set_content(self, c: object) -> None:
                self.child = c

            def set_sidebar(self, c: object) -> None:
                self.props['sidebar'] = c

            def set_paintable(self, p: object) -> None:
                self.props['paintable'] = p

            def present(self) -> None:
                self.props['visible'] = True

            def hide(self) -> None:
                self.props['visible'] = False

            def close(self) -> None:
                self.props['closed'] = True

        class FakeStack(FakeWidget):
            def __init__(self, **kwargs: object) -> None:
                super().__init__(**kwargs)
                self.pages: dict[str, object] = {}
                self.visible: str = ''

            def add_named(self, widget: object, name: str) -> None:
                self.pages[name] = widget

            def add_titled(self, widget: object, name: str, _title: str) -> None:
                self.pages[name] = widget

            def set_visible_child_name(self, name: str) -> None:
                self.visible = name

        class FakeImage(FakeWidget):
            @staticmethod
            def new_from_icon_name(name: str) -> FakeWidget:
                return FakeWidget(icon_name=name)

            @staticmethod
            def new_from_file(path: str) -> FakeWidget:
                return FakeWidget(file=path)

            def set_from_file(self, path: str) -> None:
                self.props['file'] = path

        class FakeStyleManager:
            @staticmethod
            def get_default() -> FakeStyleManager:
                return FakeStyleManager()

            def set_color_scheme(self, _scheme: object) -> None:
                return

        class FakeNavPage:
            @staticmethod
            def new(child: object, title: str) -> FakeWidget:
                return FakeWidget(child=child, title=title)

        created_app: list[object] = []

        class FakeAdwApp:
            def __init__(self, application_id: str = '') -> None:
                self.application_id = application_id
                created_app.append(self)

            def run(self, _argv: object) -> int:
                self.do_activate()  # type: ignore[attr-defined]
                return 0

        gtk_mod = types.SimpleNamespace(
            Orientation=types.SimpleNamespace(VERTICAL=1, HORIZONTAL=0),
            Align=types.SimpleNamespace(CENTER=1),
            Box=FakeWidget,
            Label=FakeWidget,
            Button=FakeWidget,
            Entry=FakeWidget,
            ListBox=FakeWidget,
            ListBoxRow=FakeWidget,
            ScrolledWindow=FakeWidget,
            Expander=FakeWidget,
            Stack=FakeStack,
            StackSwitcher=FakeWidget,
            Window=FakeWidget,
            Picture=FakeWidget,
            Image=FakeImage,
            Overlay=FakeWidget,
            MenuButton=FakeWidget,
            Popover=FakeWidget,
            DrawingArea=FakeWidget,
            FileDialog=FakeWidget,
        )
        adw_mod = types.SimpleNamespace(
            Application=FakeAdwApp,
            ApplicationWindow=FakeWidget,
            HeaderBar=FakeWidget,
            NavigationSplitView=FakeWidget,
            NavigationPage=FakeNavPage,
            StyleManager=FakeStyleManager,
            ColorScheme=types.SimpleNamespace(FORCE_DARK=1, FORCE_LIGHT=2),
        )
        glib_mod = types.SimpleNamespace(timeout_add=lambda _ms, _cb: 1, source_remove=lambda _id: True)
        gi_repo = types.ModuleType('gi.repository')
        gi_repo.Gtk = gtk_mod  # type: ignore[attr-defined]
        gi_repo.Adw = adw_mod  # type: ignore[attr-defined]
        gi_repo.GLib = glib_mod  # type: ignore[attr-defined]
        gi_mod = types.ModuleType('gi')
        gi_mod.require_version = lambda _n, _v: None  # type: ignore[attr-defined]
        gi_mod.repository = gi_repo  # type: ignore[attr-defined]

        from coda_omni_linux import app as linux_app
        from coda_omni_linux.ui.pages.platforms_page import (
            render_catalog_list,
            render_platforms_list,
            render_plugins_list,
        )

        with (
            tempfile.TemporaryDirectory() as home,
            mock.patch.object(Path, 'home', return_value=Path(home)),
            mock.patch.object(BridgeClient, '_request_json', return_value={}),
            mock.patch.dict(sys.modules, {'gi': gi_mod, 'gi.repository': gi_repo}),
        ):
            with mock.patch.object(linux_app, 'apply_coda_css', lambda: None):
                rc = linux_app.main()

            self.assertEqual(rc, 0)
            app_inst = created_app[0]
            self.assertEqual(set(app_inst.stack.pages.keys()), {'home', 'search', 'report', 'plugins', 'settings'})  # type: ignore[attr-defined]
            self.assertEqual(set(app_inst.root_stack.pages.keys()), {'browse', 'lyrics'})  # type: ignore[attr-defined]
            app_inst._on_open_settings(None)  # type: ignore[attr-defined]
            self.assertEqual(app_inst.stack.visible, 'settings')  # type: ignore[attr-defined]
            app_inst.close_now_playing()  # type: ignore[attr-defined]
            app_inst.adjust_offset(500)  # type: ignore[attr-defined]
            self.assertIn('+0.5s', app_inst.offset_label.get_text())  # type: ignore[attr-defined]
            self.assertTrue(app_inst.desktop_lyrics.toggle())  # type: ignore[attr-defined]
            app_inst.desktop_lyrics.update_lyric('测试主歌词', 'Test Trans')  # type: ignore[attr-defined]
            self.assertFalse(app_inst.desktop_lyrics.toggle())  # type: ignore[attr-defined]
            app_inst._tick_playback()  # type: ignore[attr-defined]
            app_inst._refresh_report_view()  # type: ignore[attr-defined]
            self.assertIn('近 30 天听歌报告', app_inst.report_summary_label.get_text())  # type: ignore[attr-defined]
            app_inst._on_toggle_theme(None)  # type: ignore[attr-defined]
            self.assertTrue(app_inst.is_light_theme)  # type: ignore[attr-defined]
            app_inst._on_toggle_theme(None)  # type: ignore[attr-defined]
            self.assertFalse(app_inst.is_light_theme)  # type: ignore[attr-defined]

            # 无曲目时仅显示只读音质标签。
            app_inst._toggle_play()  # type: ignore[attr-defined]
            self.assertTrue(app_inst.toast.label.props.get('visible'))  # type: ignore[attr-defined]
            self.assertIn('暂无正在播放', app_inst.toast.label.get_text())  # type: ignore[attr-defined]
            picker = app_inst.quality_picker  # type: ignore[attr-defined]
            picker.select('hires')
            self.assertEqual(picker.widget.get_first_child().get_text(), '音质 · 未播放')
            picker.close()
            app_inst._render_comments([], 22400)  # type: ignore[attr-defined]
            self.assertEqual(app_inst.comments_count_label.get_text(), '2.2万')  # type: ignore[attr-defined]
            app_inst.switch_comment_sort('latest')  # type: ignore[attr-defined]
            self.assertEqual(app_inst.comment_sort, 'latest')  # type: ignore[attr-defined]

            render_catalog_list(gtk_mod, app_inst, [{'id': 'demo', 'name': '演示平台', 'installed': False}])
            self.assertEqual(len(app_inst.catalog_list.children), 1)  # type: ignore[attr-defined]
            render_platforms_list(
                gtk_mod,
                app_inst,
                [{'source': {'id': 'demo', 'name': '演示平台'}, 'auth': {'supported': True, 'loggedIn': False}}],
            )
            self.assertEqual(len(app_inst.platforms_list.children), 1)  # type: ignore[attr-defined]
            render_plugins_list(
                gtk_mod,
                app_inst,
                [{'id': 'p1', 'mode': 'enabled', 'manifest': {'name': '测试插件', 'version': '1.0.0'}}],
            )
            self.assertEqual(len(app_inst.plugins_list.children), 1)  # type: ignore[attr-defined]

    def test_ios_squircle_geometry_math(self) -> None:
        from coda_omni_linux.ui.squircle import compute_ios_squircle_metrics, trace_ios_squircle_cairo

        m = compute_ios_squircle_metrics(240.0, 120.0, 20.0)
        self.assertAlmostEqual(m['r'], 20.0, places=3)
        self.assertGreater(m['ext'], 20.0)
        self.assertLessEqual(m['ext'], 60.0)

        calls: list[str] = []

        class FakeCairo:
            def new_sub_path(self) -> None:
                calls.append('sub')

            def move_to(self, _x: float, _y: float) -> None:
                calls.append('move')

            def line_to(self, _x: float, _y: float) -> None:
                calls.append('line')

            def curve_to(self, *_args: float) -> None:
                calls.append('curve')

            def close_path(self) -> None:
                calls.append('close')

        trace_ios_squircle_cairo(FakeCairo(), 0.0, 0.0, 200.0, 80.0, 16.0)
        self.assertEqual(calls.count('curve'), 12)
        self.assertEqual(calls[-1], 'close')


if __name__ == '__main__':
    unittest.main()
