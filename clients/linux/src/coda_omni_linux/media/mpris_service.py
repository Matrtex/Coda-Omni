"""Linux 原生 MPRIS 2 D-Bus 服务集成，支持系统媒体键、顶栏与锁屏播控。"""

from __future__ import annotations

from typing import Callable

MPRIS_BUS_NAME = 'org.mpris.MediaPlayer2.CodaOmni'
MPRIS_OBJECT_PATH = '/org/mpris/MediaPlayer2'

MPRIS_XML = """
<node>
  <interface name="org.mpris.MediaPlayer2">
    <property name="Identity" type="s" access="read"/>
    <property name="CanQuit" type="b" access="read"/>
    <property name="CanRaise" type="b" access="read"/>
  </interface>
  <interface name="org.mpris.MediaPlayer2.Player">
    <method name="PlayPause"/>
    <method name="Next"/>
    <method name="Previous"/>
    <property name="PlaybackStatus" type="s" access="read"/>
    <property name="Metadata" type="a{sv}" access="read"/>
    <property name="CanGoNext" type="b" access="read"/>
    <property name="CanGoPrevious" type="b" access="read"/>
    <property name="CanPlay" type="b" access="read"/>
    <property name="CanPause" type="b" access="read"/>
    <property name="CanControl" type="b" access="read"/>
  </interface>
</node>
"""


class MprisController:
    """在 Linux D-Bus 会话总线上注册标准 MPRIS 媒体控制接口。"""

    def __init__(
        self,
        on_play_pause: Callable[[], None],
        on_next: Callable[[], None],
        on_previous: Callable[[], None],
    ) -> None:
        self._on_play_pause = on_play_pause
        self._on_next = on_next
        self._on_previous = on_previous
        self._title = '未在播放'
        self._artist = 'Coda-Omni'
        self._status = 'Stopped'
        self._connection = None
        self._register()

    def _register(self) -> None:
        try:
            from gi.repository import Gio, GLib

            self._glib = GLib
            self._connection = Gio.bus_get_sync(Gio.BusType.SESSION, None)
            node_info = Gio.DBusNodeInfo.new_for_xml(MPRIS_XML)
            for iface in node_info.interfaces:
                self._connection.register_object(
                    MPRIS_OBJECT_PATH,
                    iface,
                    self._on_method_call,
                    self._on_get_property,
                    None,
                )
            Gio.bus_own_name_on_connection(self._connection, MPRIS_BUS_NAME, Gio.BusNameOwnerFlags.NONE, None, None)
        except Exception:
            self._connection = None

    def update_state(self, title: str, artist: str, is_playing: bool) -> None:
        self._title = title
        self._artist = artist
        self._status = 'Playing' if is_playing else 'Paused'

    def _on_method_call(self, _conn: object, _sender: str, _path: str, _iface: str, method: str, _params: object, inv: object) -> None:
        if method == 'PlayPause':
            self._on_play_pause()
        elif method == 'Next':
            self._on_next()
        elif method == 'Previous':
            self._on_previous()
        inv.return_value(None)  # type: ignore[attr-defined]

    def _on_get_property(self, _conn: object, _sender: str, _path: str, _iface: str, prop: str) -> object:
        v = self._glib.Variant
        if prop == 'Identity':
            return v('s', 'Coda-Omni')
        if prop == 'PlaybackStatus':
            return v('s', self._status)
        if prop == 'Metadata':
            return v('a{sv}', {'xesam:title': v('s', self._title), 'xesam:artist': v('as', [self._artist])})
        if prop in ('CanQuit', 'CanRaise', 'CanGoNext', 'CanGoPrevious', 'CanPlay', 'CanPause', 'CanControl'):
            return v('b', True)
        return None
