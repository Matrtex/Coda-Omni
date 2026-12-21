"""Linux 原生 GStreamer playbin 音频播放管道与循环/随机队列状态机。"""

from __future__ import annotations

import random
from pathlib import Path
from typing import Callable

from ..core.models import Song


class NativeGStreamerEngine:
    """封装 GStreamer playbin 与跨平台可测的播放队列逻辑。"""

    def __init__(self, on_ended: Callable[[], None] | None = None) -> None:
        self._on_ended = on_ended
        self._queue: list[Song] = []
        self._cursor: int = -1
        self.loop_mode: str = 'repeat-all'
        self.is_playing: bool = False
        self._volume: float = 0.85
        self._playbin = None
        self._gst = None
        self._init_gstreamer()

    def _init_gstreamer(self) -> None:
        try:
            import gi

            gi.require_version('Gst', '1.0')
            from gi.repository import Gst

            Gst.init(None)
            self._gst = Gst
            self._playbin = Gst.ElementFactory.make('playbin', 'coda-omni-player')
            if self._playbin is not None:
                self._playbin.set_property('volume', self._volume)
                bus = self._playbin.get_bus()
                bus.add_signal_watch()
                bus.connect('message::eos', self._handle_eos)
        except Exception:
            # 无 GStreamer GUI 运行时（如纯单元测试环境）自动退化为队列状态机模式
            self._playbin = None

    def _handle_eos(self, *_args: object) -> None:
        self.is_playing = False
        if self._on_ended:
            self._on_ended()

    @property
    def current_song(self) -> Song | None:
        if 0 <= self._cursor < len(self._queue):
            return self._queue[self._cursor]
        return None

    def set_queue(self, songs: list[Song], start_index: int = 0) -> None:
        self._queue = list(songs)
        self._cursor = max(0, min(start_index, len(self._queue) - 1)) if self._queue else -1

    def queue_snapshot(self) -> tuple[list[Song], int]:
        return list(self._queue), self._cursor

    def jump_to(self, index: int) -> Song | None:
        if 0 <= index < len(self._queue):
            self._cursor = index
            return self.current_song
        return None

    def remove_at(self, index: int) -> bool:
        if not (0 <= index < len(self._queue)):
            return False
        self._queue.pop(index)
        if not self._queue:
            self._cursor = -1
        elif index < self._cursor:
            self._cursor -= 1
        elif self._cursor >= len(self._queue):
            self._cursor = len(self._queue) - 1
        return True

    def seek_ms(self, position_ms: int) -> None:
        if position_ms <= 0:
            return
        if self._playbin is not None and self._gst is not None:
            try:
                self._playbin.seek_simple(
                    self._gst.Format.TIME,
                    self._gst.SeekFlags.FLUSH | self._gst.SeekFlags.KEY_UNIT,
                    int(position_ms) * 1_000_000,
                )
            except Exception:
                pass

    def play_uri(self, uri_or_path: str) -> None:
        uri = uri_or_path if '://' in uri_or_path else Path(uri_or_path).resolve().as_uri()
        if self._playbin is not None and self._gst is not None:
            self._playbin.set_state(self._gst.State.NULL)
            self._playbin.set_property('uri', uri)
            self._playbin.set_state(self._gst.State.PLAYING)
        self.is_playing = True

    def toggle_play_pause(self) -> bool:
        if self.current_song is None:
            return False
        self.is_playing = not self.is_playing
        if self._playbin is not None and self._gst is not None:
            state = self._gst.State.PLAYING if self.is_playing else self._gst.State.PAUSED
            self._playbin.set_state(state)
        return self.is_playing

    def set_volume(self, value: float) -> None:
        self._volume = max(0.0, min(1.0, value))
        if self._playbin is not None:
            self._playbin.set_property('volume', self._volume)

    def get_position_ms(self) -> int:
        if self._playbin is not None and self._gst is not None:
            ok, pos_ns = self._playbin.query_position(self._gst.Format.TIME)
            if ok and pos_ns >= 0:
                return int(pos_ns // 1_000_000)
        return 0

    def move_next(self, manual: bool = True) -> Song | None:
        if not self._queue:
            return None
        if self.loop_mode == 'repeat-one' and not manual:
            return self.current_song
        if self.loop_mode == 'shuffle' and len(self._queue) > 1:
            choices = [i for i in range(len(self._queue)) if i != self._cursor]
            self._cursor = random.choice(choices)
            return self.current_song
        if self._cursor + 1 < len(self._queue):
            self._cursor += 1
            return self.current_song
        if self.loop_mode in ('repeat-all', 'repeat-one'):
            self._cursor = 0
            return self.current_song
        return None

    def move_previous(self) -> Song | None:
        if not self._queue:
            return None
        self._cursor = self._cursor - 1 if self._cursor > 0 else len(self._queue) - 1
        return self.current_song
