"""GTK4 正在播放音质菜单，按曲目异步加载并校验实际切换结果。"""

from __future__ import annotations

from concurrent.futures import Future, ThreadPoolExecutor
from typing import Any, Callable

from ..core.models import Song
from ..core.quality import QualityOption, ResolvedAudio, TrackQualities


class QualityPicker:
    def __init__(self, gtk: Any, glib: Any, app: Any) -> None:
        self.gtk = gtk
        self.glib = glib
        self.app = app
        self.widget = gtk.Box()
        self._workers = ThreadPoolExecutor(max_workers=2, thread_name_prefix='track-quality')
        self._pending: Future | None = None
        self._song: Song | None = None
        self._audio: ResolvedAudio | None = None
        self._catalog = TrackQualities()
        self._preferences: dict[str, str] = {}
        self._render()

    def _cancel(self) -> None:
        pending, self._pending = self._pending, None
        if pending is not None:
            pending.cancel()

    def close(self) -> None:
        self._cancel()
        self._song = None
        self._workers.shutdown(wait=False, cancel_futures=True)

    def reset_bridge(self) -> None:
        self._preferences.clear()
        self.bind(None)

    def bind(self, song: Song | None) -> str | None:
        self._cancel()
        self._song = song
        self._audio = None
        self._catalog = TrackQualities()
        if not song or song.local_path or song.source_id == 'local':
            self._render()
            return None
        self._request(lambda: self.app.bridge.fetch_track_qualities(song), self._set_catalog)
        self._render()
        return self._preferences.get(song.source_id)

    def set_audio(self, song: Song, audio: ResolvedAudio) -> None:
        if song is self._song and song is self.app.engine.current_song:
            self._audio = audio
            self._render()

    def _request(self, work: Callable, apply: Callable) -> None:
        def complete(future: Future) -> bool:
            # 即使循环回同一个 Song，只有最近的请求可以更新界面或替换流。
            if future is not self._pending or self._song is not self.app.engine.current_song:
                return False
            self._pending = None
            apply(None if future.exception() else future.result())
            return False

        self._pending = self._workers.submit(work)
        self._pending.add_done_callback(lambda future: self.glib.idle_add(complete, future))

    def _set_catalog(self, catalog: TrackQualities | None) -> None:
        self._catalog = catalog or TrackQualities()
        self._render()

    def select(self, key: str) -> None:
        song = self._song
        if not song or song is not self.app.engine.current_song or self._pending or not self._catalog.supports_switch:
            return
        option = self._catalog.find(key)
        if not option or not option.enabled or option is self._catalog.current(self._audio):
            return
        self._request(
            lambda: self.app.bridge.resolve_audio(song, key, allow_downgrade=False),
            lambda audio: self._switch(song, option, audio),
        )
        self.widget.set_sensitive(False)

    def _switch(self, song: Song, option: QualityOption, audio: ResolvedAudio | None) -> None:
        self.widget.set_sensitive(True)
        if not audio or not audio.quality or audio.quality not in (option.key, option.actual_quality):
            self.app.show_toast(f'切换「{option.label}」失败，已保持当前音质')
            return
        engine = self.app.engine
        position = engine.get_position_ms()
        playing = engine.is_playing
        engine.play_uri(audio.url)
        if not playing:
            engine.toggle_play_pause()
        if position > 0:
            engine.seek_ms(position)
        self._preferences[song.source_id] = option.key
        self.set_audio(song, audio)
        self.app.show_toast(f'已切换音质：{self._catalog.label(audio)}')

    def _render(self) -> None:
        gtk = self.gtk
        if child := self.widget.get_first_child():
            self.widget.remove(child)
        self.widget.set_sensitive(True)
        catalog = self._catalog
        label = catalog.label(self._audio)
        if not self._song:
            label = '音质 · 未播放'
        elif self._song.local_path or self._song.source_id == 'local':
            label = '本地原始音质'
        elif self._pending and not self._audio:
            label = '正在查询音质…'
        if not catalog.supports_switch:
            details = '\n'.join(q.description for q in catalog.options)
            self.widget.append(gtk.Label(label=label, tooltip_text=details or label))
            return

        popover = gtk.Popover()
        popover.add_css_class('coda-popover')
        menu = gtk.Box(orientation=gtk.Orientation.VERTICAL, spacing=4)
        menu.append(gtk.Label(label='切换播放音质', xalign=0))
        current = catalog.current(self._audio)
        for option in catalog.options:
            button = gtk.Button(label=option.description)
            button.add_css_class('coda-sort-pill')
            if option is current:
                button.add_css_class('active')
            button.set_sensitive(option.enabled)
            if not option.enabled:
                tip = '暂不可用' if option.key.lower() == 'alac' else (option.reason or '暂不可用')
                button.set_tooltip_text(tip)

            def on_pick(_button: object, key: str = option.key) -> None:
                popover.popdown()
                if catalog is self._catalog:
                    self.select(key)

            button.connect('clicked', on_pick)
            menu.append(button)
        scroll = gtk.ScrolledWindow(
            hscrollbar_policy=gtk.PolicyType.NEVER,
            propagate_natural_height=True,
            max_content_height=360,
        )
        scroll.set_child(menu)
        popover.set_child(scroll)
        default = catalog.find(catalog.default_key)
        tooltip = f'选择播放音质 · 默认 {default.label}' if default and default.enabled else '选择播放音质'
        trigger = gtk.MenuButton(label=label, tooltip_text=tooltip)
        trigger.add_css_class('coda-pill-ghost')
        trigger.set_popover(popover)
        self.widget.append(trigger)
