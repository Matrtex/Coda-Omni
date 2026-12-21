"""Linux GTK4 + Libadwaita 独立透明悬浮桌面歌词窗口。"""

from __future__ import annotations


class DesktopLyricsWindowController:
    """管理 GTK4 桌面悬浮歌词浮窗：支持显示/隐藏与实时双语歌词刷新。"""

    def __init__(self, app: object) -> None:
        self._app = app
        self._window: object | None = None
        self._main_label: object | None = None
        self._trans_label: object | None = None
        self._visible = False

    def _ensure_window(self) -> None:
        if self._window is not None:
            return
        from gi.repository import Gtk

        win = Gtk.Window(application=self._app, title='Coda-Omni 桌面歌词')
        win.set_default_size(680, 96)
        win.set_decorated(False)
        win.set_resizable(True)

        box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        box.set_margin_top(12)
        box.set_margin_bottom(12)
        box.set_margin_start(18)
        box.set_margin_end(18)

        self._main_label = Gtk.Label(label='Coda-Omni · 等待歌词同步', xalign=0.5)
        self._trans_label = Gtk.Label(label='', xalign=0.5)
        box.append(self._main_label)
        box.append(self._trans_label)
        win.set_child(box)
        self._window = win

    def toggle(self) -> bool:
        self._ensure_window()
        if self._visible:
            self._window.hide()  # type: ignore[union-attr]
            self._visible = False
        else:
            self._window.present()  # type: ignore[union-attr]
            self._visible = True
        return self._visible

    def update_lyric(self, text: str, translation: str = '') -> None:
        if self._main_label is not None:
            self._main_label.set_text(text or 'Coda-Omni · 暂无同步歌词')  # type: ignore[union-attr]
        if self._trans_label is not None:
            self._trans_label.set_text(translation)  # type: ignore[union-attr]

    def close(self) -> None:
        if self._window is not None:
            self._window.close()  # type: ignore[union-attr]
            self._window = None
