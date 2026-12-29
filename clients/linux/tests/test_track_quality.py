"""验证单曲音质声明、同源回退、GTK 菜单和异步切歌保护。"""

from __future__ import annotations

import unittest
from queue import Queue
from unittest.mock import Mock, call, patch

from coda_omni_linux.core.bridge_client import BridgeClient
from coda_omni_linux.core.models import Song
from coda_omni_linux.core.quality import ResolvedAudio, parse_track_qualities
from coda_omni_linux.ui.quality_picker import QualityPicker


class QualityProtocolTest(unittest.TestCase):
    def test_dynamic_tiers_preserve_order_identity_and_restrictions(self) -> None:
        result = parse_track_qualities({
            'sourceId': 'source',
            'profile': {'qualities': [{'id': 'fallback'}]},
            'items': [
                {'quality': 'Studio-X', 'title': '原声', 'badge': 'PCM', 'detail': '24 bit', 'actualQuality': 'raw'},
                {'id': 'Studio-X', 'label': '重复'},
                {'id': 'studio-x', 'available': False, 'reason': '需登录'},
                {'id': 'fixed', 'selectable': False},
                None, {}, {'id': ' '},
            ],
        }, 'source')
        self.assertEqual([q.key for q in result.options], ['Studio-X', 'studio-x', 'fixed'])
        self.assertTrue(result.supports_switch)
        self.assertEqual(result.options[0].description, '原声 · PCM · 24 bit')
        self.assertEqual(result.label(ResolvedAudio('stream', 'raw', 768000)), '原声 · 768 kbps')
        self.assertFalse(result.options[1].enabled)
        self.assertIn('需登录', result.options[1].description)
        self.assertFalse(result.options[2].enabled)

    def test_same_source_fallback_only_when_song_has_no_valid_options(self) -> None:
        profile = {'qualities': [{'id': 'a'}, {'id': 'b'}], 'defaultQuality': 'b', 'supportsQualitySwitch': False}
        result = parse_track_qualities({'qualities': [{}], 'profile': profile}, 'src')
        self.assertEqual(result.default_key, 'b')
        self.assertFalse(result.supports_switch)
        locked = parse_track_qualities([{'id': 'only', 'available': False}], 'src', profile)
        self.assertEqual([q.key for q in locked.options], ['only'])
        self.assertFalse(locked.options[0].enabled)
        self.assertFalse(parse_track_qualities({'sourceId': 'other', 'profile': profile}, 'src').options)
        self.assertFalse(parse_track_qualities({'supportsQualitySwitch': True}, 'src').supports_switch)

    def test_older_bridge_falls_back_to_installed_profile_and_clears_it_on_host_change(self) -> None:
        bridge = BridgeClient()
        source = {'id': 'src', 'profile': {'qualities': [{'id': 'AAC'}, {'id': 'Custom'}]}}
        plugins = {'plugins': [{'manifest': {'sources': [source]}}]}
        song = Song('track', 'src', '测试')
        with patch.object(bridge, '_request_json', return_value=plugins):
            bridge.list_plugins()
        with patch.object(bridge, '_request_json', side_effect=TimeoutError):
            self.assertEqual(bridge.fetch_track_qualities(song).options[1].key, 'Custom')
            self.assertFalse(bridge.fetch_track_qualities(Song('track', 'other', '测试')).options)
            bridge.set_base_url('http://example.invalid')
            self.assertFalse(bridge.fetch_track_qualities(song).options)

    def test_quality_query_and_strict_resolution_send_same_private_song_data(self) -> None:
        bridge = BridgeClient()
        song = bridge._parse_song({'id': 'track', 'title': '测试', 'data': {'variant': 'abc'}}, 'src')
        response = {'audio': {'proxiedUrl': '/proxy', 'quality': 'Mix-A'}}
        with patch.object(bridge, '_request_json', side_effect=[{}, response]) as request:
            bridge.fetch_track_qualities(song)
            resolved = bridge.resolve_audio(song, 'Mix-A', allow_downgrade=False)
        self.assertEqual(resolved, ResolvedAudio(f'{bridge.base_url}/proxy', 'Mix-A'))
        query, switch = request.call_args_list
        self.assertEqual(query.args[:2], ('POST', '/api/playback/qualities'))
        self.assertEqual(query.args[2]['song']['data'], {'variant': 'abc'})
        self.assertEqual(switch.args[2]['song'], query.args[2]['song'])
        self.assertEqual(switch.args[2]['quality'], 'Mix-A')
        self.assertFalse(switch.args[2]['allowQualityDowngrade'])
        self.assertFalse(switch.args[2]['allowCrossSourceFallback'])
        for rejected in ({'status': 'trial_only'}, {'sourceId': 'other'}, {'status': 'unavailable'}):
            with patch.object(bridge, '_request_json', return_value=response | rejected):
                self.assertIsNone(bridge.resolve_audio(song, 'Mix-A', allow_downgrade=False))


class QualityPickerTest(unittest.TestCase):
    def setUp(self) -> None:
        self.gtk = Mock()
        self.app = Mock()
        self.song = Song('1', 'src', '测试')
        self.app.engine.current_song = self.song
        self.app.bridge.fetch_track_qualities.return_value = parse_track_qualities([
            {'id': 'A', 'label': '原声'},
            {'id': 'Studio-X', 'label': '录音室', 'actualQuality': 'raw'},
            {'id': 'locked', 'label': '多声道', 'available': False, 'reason': '暂不可用'},
            {'id': 'fixed', 'selectable': False},
        ], 'src')
        self.idle = Queue()
        glib = Mock()
        glib.idle_add.side_effect = lambda callback, future: self.idle.put((callback, future))
        self.picker = QualityPicker(self.gtk, glib, self.app)
        self.addCleanup(self.picker.close)

    def _dispatch(self) -> None:
        callback, future = self.idle.get(timeout=3)
        self.assertFalse(callback(future))

    def _load(self) -> None:
        self.picker.bind(self.song)
        self.picker.set_audio(self.song, ResolvedAudio('original', 'A'))
        self._dispatch()

    def test_read_only_without_catalog_and_for_local_files(self) -> None:
        self.app.bridge.fetch_track_qualities.return_value = parse_track_qualities({}, 'src')
        self._load()
        self.gtk.MenuButton.assert_not_called()
        self.assertEqual(self.gtk.Label.call_args.kwargs['label'], '未知音质')
        self.picker.bind(Song('1', 'local', '本地', local_path='local.flac'))
        self.picker.select('A')
        self.app.bridge.fetch_track_qualities.assert_called_once_with(self.song)
        self.app.bridge.resolve_audio.assert_not_called()
        self.gtk.MenuButton.assert_not_called()

    def test_disabled_and_unknown_options_never_resolve(self) -> None:
        self._load()
        self.assertEqual(self.gtk.MenuButton.call_args.kwargs['label'], '原声')
        self.assertIn(call(label='多声道 · 暂不可用'), self.gtk.Button.call_args_list)
        self.assertEqual(self.gtk.Button.return_value.set_sensitive.call_args_list,
                         [call(True), call(True), call(False), call(False)])
        for key in ('A', 'locked', 'fixed', 'undeclared'):
            self.picker.select(key)
        self.app.bridge.resolve_audio.assert_not_called()

    def test_switch_requires_actual_quality_and_preserves_pause_and_position(self) -> None:
        self._load()
        self.app.engine.is_playing = False
        self.app.engine.get_position_ms.return_value = 1234
        self.app.bridge.resolve_audio.return_value = ResolvedAudio('wrong', 'A')
        click_studio = self.gtk.Button.return_value.connect.call_args_list[1].args[1]
        click_studio(None)
        self._dispatch()
        self.app.engine.play_uri.assert_not_called()
        self.app.bridge.resolve_audio.return_value = ResolvedAudio('new', 'raw')
        self.picker.select('Studio-X')
        self._dispatch()
        self.app.bridge.resolve_audio.assert_called_with(self.song, 'Studio-X', allow_downgrade=False)
        self.app.engine.play_uri.assert_called_once_with('new')
        self.app.engine.toggle_play_pause.assert_called_once()
        self.app.engine.seek_ms.assert_called_once_with(1234)
        self.assertEqual(self.gtk.MenuButton.call_args.kwargs['label'], '录音室')
        self.assertIsNone(self.picker.bind(Song('1', 'other', '其他平台')))

    def test_plugin_can_mark_multiple_tiers_read_only(self) -> None:
        self.app.bridge.fetch_track_qualities.return_value = parse_track_qualities({
            'supportsQualitySwitch': False,
            'qualities': [{'id': 'A', 'label': '固定音质'}, {'id': 'B', 'available': False, 'reason': '当前曲目受限'}],
        }, 'src')
        self._load()
        self.assertEqual(self.gtk.Label.call_args.kwargs['label'], '固定音质')
        self.assertIn('当前曲目受限', self.gtk.Label.call_args.kwargs['tooltip_text'])
        self.gtk.MenuButton.assert_not_called()
        self.picker.select('B')
        self.app.bridge.resolve_audio.assert_not_called()

    def test_stale_catalog_and_switch_are_discarded_even_after_returning_to_same_song(self) -> None:
        self.picker.bind(self.song)
        old_query, query_result = self.idle.get(timeout=3)
        self._load()
        old_query(query_result)
        self.gtk.MenuButton.assert_called_once()
        self.app.bridge.resolve_audio.return_value = ResolvedAudio('stale', 'Studio-X')
        self.picker.select('Studio-X')
        old_switch, switch_result = self.idle.get(timeout=3)
        self.picker.bind(None)
        self._load()
        old_switch(switch_result)
        self.app.engine.play_uri.assert_not_called()
        self.assertEqual(self.gtk.MenuButton.call_args.kwargs['label'], '原声')

    def test_disabled_alac_is_preserved_and_aac256_label_falls_back(self) -> None:
        catalog = parse_track_qualities({
            'sourceId': 'src',
            'supportsQualitySwitch': True,
            'defaultQuality': 'aac-256',
            'qualities': [
                {'id': 'aac-256'},
                {'id': 'higher', 'label': '官方试听预览'},
            ],
            'profile': {
                'qualities': [
                    {'id': 'alac', 'available': False, 'selectable': False},
                    {'id': 'aac-256'},
                    {'id': 'higher', 'label': '官方试听预览'},
                ],
            },
        }, 'src')
        self.assertEqual([q.key for q in catalog.options], ['alac', 'aac-256', 'higher'])
        self.assertEqual(catalog.options[0].label, '无损')
        self.assertFalse(catalog.options[0].enabled)
        self.assertEqual(catalog.options[0].reason, '暂不可用')
        self.assertEqual(catalog.options[1].label, '高质量')
        self.app.bridge.fetch_track_qualities.return_value = catalog
        self._load()
        self.gtk.Button.return_value.set_tooltip_text.assert_called_with('暂不可用')

    def test_resolved_audio_preserves_actual_quality_and_trial_priority(self) -> None:
        catalog = parse_track_qualities({
            'sourceId': 'src',
            'supportsQualitySwitch': True,
            'qualities': [
                {'id': 'alac', 'label': '无损'},
                {'id': 'aac-256', 'label': '高质量'},
                {'id': 'higher', 'label': '较高'},
            ],
        }, 'src')
        # 实际降档：逻辑档 alac，实际档 aac-256 -> 显示「高质量」而非「无损」
        downgraded = ResolvedAudio('http://a', 'alac', 256_000, actual_quality='aac-256', is_trial=False)
        self.assertEqual(catalog.label(downgraded), '高质量 · 256 kbps')
        # 试听冲突：即使质量标为 alac 或 higher，带 is_trial 必须显示「试听」
        trial_alac = ResolvedAudio('http://b', 'alac', actual_quality='alac', is_trial=True)
        self.assertEqual(catalog.label(trial_alac), '试听')
        trial_higher = ResolvedAudio('http://c', 'higher', is_trial=True)
        self.assertEqual(catalog.label(trial_higher), '试听')
        # higher 单独不带试听标志时显示「较高」
        full_higher = ResolvedAudio('http://d', 'higher', is_trial=False)
        self.assertEqual(catalog.label(full_higher), '较高')

        # bridge_client.resolve_audio 完整保留 actualQuality 与 isTrial
        from coda_omni_linux.core.bridge_client import BridgeClient
        client = BridgeClient('http://127.0.0.1:1')
        client._request_json = lambda *_args, **_kwargs: {
            'status': 'trial_only',
            'sourceId': 'src',
            'audio': {'url': 'http://t', 'quality': 'alac', 'actualQuality': 'aac-256', 'bitrate': 256000},
        }
        resolved = client.resolve_audio(self.song, 'alac', allow_downgrade=True)
        self.assertIsNotNone(resolved)
        assert resolved is not None
        self.assertEqual(resolved.quality, 'alac')
        self.assertEqual(resolved.actual_quality, 'aac-256')
        self.assertTrue(resolved.is_trial)
        self.assertEqual(catalog.label(resolved), '试听')

        # 冲突目录与占位 ID：无 actualQuality、无试听标志时 higher 显示「较高」而不被目录「官方试听预览」覆盖，且占位 ID 不外露。
        conflict = parse_track_qualities({
            'sourceId': 'src',
            'supportsQualitySwitch': True,
            'qualities': [
                {'id': 'higher', 'label': '官方试听预览'},
                {'id': 'custom-raw', 'label': 'custom-raw'},
                {'id': 'custom-empty'},
                {'id': 'custom-studio', 'label': '录音室母带'},
            ],
        }, 'src')
        self.assertEqual(conflict.find('custom-raw').label, '未知音质')
        self.assertEqual(conflict.find('custom-empty').label, '未知音质')
        self.assertEqual(conflict.label(ResolvedAudio('http://e', 'higher', is_trial=False)), '较高')
        self.assertEqual(conflict.label(ResolvedAudio('http://f', 'custom-raw', is_trial=False)), '未知音质')
        self.assertEqual(conflict.label(ResolvedAudio('http://g', 'custom-studio', is_trial=False)), '录音室母带')
