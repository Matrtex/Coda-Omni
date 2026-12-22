"""Linux GTK4 定制双色光学 SVG 图标、动态插件平台图标加载器与 Cairo 径向水光波纹主题过渡层。"""

from __future__ import annotations

import math
import time
import urllib.request
from pathlib import Path
from typing import Any

ASSETS_ROOT = Path(__file__).resolve().parent.parent / 'assets'
ICONS_DIR = ASSETS_ROOT / 'icons'
_DYNAMIC_ICON_CACHE: dict[str, bytes] = {}


def create_coda_icon(
    gtk: Any,
    name: str,
    size: int = 18,
    fallback_symbol: str = 'audio-x-generic-symbolic',
    active: bool = False,
) -> Any:
    """加载 Coda-Omni 全端统一 24×24 定制双色 SVG 图标（默认中性墨色，仅选中态点亮品牌红）。"""
    suffix = '_active' if active else ''
    svg_path = ICONS_DIR / f'{name}{suffix}.svg'
    if not svg_path.is_file():
        svg_path = ICONS_DIR / f'{name}.svg'
    if svg_path.is_file() and hasattr(gtk.Image, 'new_from_file'):
        img = gtk.Image.new_from_file(str(svg_path))
    else:
        img = gtk.Image.new_from_icon_name(fallback_symbol)
    if hasattr(img, 'set_pixel_size'):
        img.set_pixel_size(size)
    if hasattr(img, 'set_valign') and hasattr(gtk, 'Align'):
        img.set_valign(gtk.Align.CENTER)
    return img


def get_coda_icon_path(name: str, active: bool = False) -> Path | None:
    """返回指定图标状态对应的 SVG 文件路径，用于原地更新选中态图标颜色。"""
    suffix = '_active' if active else ''
    candidate = ICONS_DIR / f'{name}{suffix}.svg'
    if candidate.is_file():
        return candidate
    fallback = ICONS_DIR / f'{name}.svg'
    return fallback if fallback.is_file() else None


def create_platform_logo(
    gtk: Any,
    icon_url: str | None,
    size: int = 28,
    base_url: str = 'http://127.0.0.1:4318',
) -> Any | None:
    """按插件声明的动态 iconUrl 加载平台图标（零内嵌商业 Logo 资源）。"""
    if not icon_url or not isinstance(icon_url, str):
        return None
    resolved = icon_url.strip()
    if resolved.startswith('/'):
        resolved = f"{base_url.rstrip('/')}{resolved}"
    if not resolved.startswith(('http://', 'https://')):
        return None
    try:
        raw = _DYNAMIC_ICON_CACHE.get(resolved)
        if raw is None:
            req = urllib.request.Request(resolved, headers={'User-Agent': 'Coda-Omni-Linux'})
            with urllib.request.urlopen(req, timeout=4) as resp:
                raw = resp.read()
            if len(raw) < 32:
                return None
            if len(_DYNAMIC_ICON_CACHE) > 64:
                _DYNAMIC_ICON_CACHE.clear()
            _DYNAMIC_ICON_CACHE[resolved] = raw
        import gi

        gi.require_version('Gdk', '4.0')
        gi.require_version('GdkPixbuf', '2.0')
        from gi.repository import Gdk, GdkPixbuf

        loader = GdkPixbuf.PixbufLoader.new()
        loader.write(raw)
        loader.close()
        pix = loader.get_pixbuf()
        if pix is None:
            return None
        pic = gtk.Picture(width_request=size, height_request=size)
        pic.set_paintable(Gdk.Texture.new_for_pixbuf(pix))
        if hasattr(pic, 'add_css_class'):
            pic.add_css_class('coda-platform-logo')
        return pic
    except Exception:
        return None


class ThemeWaveRippleOverlay:
    """GTK4 原生 Cairo 径向水光波纹主题切换层（零 WebView）。"""

    DURATION_SEC = 0.72

    def __init__(self, gtk: Any, glib: Any) -> None:
        self._glib = glib
        self._active = False
        self._start_ts = 0.0
        self._to_light = False
        self._timer_id: int | None = None
        self.widget = gtk.DrawingArea()
        if hasattr(self.widget, 'set_can_target'):
            self.widget.set_can_target(False)
        if hasattr(self.widget, 'set_visible'):
            self.widget.set_visible(False)
        if hasattr(self.widget, 'set_draw_func'):
            self.widget.set_draw_func(self._on_draw)

    def trigger(self, to_light: bool) -> None:
        self._to_light = to_light
        self._start_ts = time.monotonic()
        self._active = True
        if hasattr(self.widget, 'set_visible'):
            self.widget.set_visible(True)
        if self._timer_id is None:
            self._timer_id = self._glib.timeout_add(16, self._tick)
        if hasattr(self.widget, 'queue_draw'):
            self.widget.queue_draw()

    def _tick(self) -> bool:
        if not self._active:
            self._timer_id = None
            return False
        elapsed = time.monotonic() - self._start_ts
        if elapsed >= self.DURATION_SEC:
            self._active = False
            self._timer_id = None
            if hasattr(self.widget, 'set_visible'):
                self.widget.set_visible(False)
            return False
        if hasattr(self.widget, 'queue_draw'):
            self.widget.queue_draw()
        return True

    def _on_draw(self, _area: Any, cr: Any, width: int, height: int) -> None:
        if not self._active or width <= 1 or height <= 1:
            return
        k = min(max((time.monotonic() - self._start_ts) / self.DURATION_SEC, 0.0), 1.0)
        ease = 1.0 - (1.0 - k) ** 2.4
        fade = ((1.0 - k) ** 0.72) * min(1.0, k * 14.0 + 0.35)
        ox, oy = max(12.0, width - 38.0), 22.0
        max_r = math.hypot(max(ox, width - ox), max(oy, height - oy)) + 84.0
        r = max(2.0, max_r * ease)

        cr.set_line_width(2.2)
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.82 * fade)
        cr.arc(ox, oy, r, 0.0, math.tau)
        cr.stroke()

        if r > 22.0:
            cr.set_line_width(14.0)
            if self._to_light:
                cr.set_source_rgba(0.44, 0.80, 1.0, 0.24 * fade)
            else:
                cr.set_source_rgba(0.94, 0.36, 0.64, 0.28 * fade)
            cr.arc(ox, oy, r - 6.0, 0.0, math.tau)
            cr.stroke()
