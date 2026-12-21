"""Linux GTK4 + Libadwaita 全界面统一水感极清液态玻璃样式表：通透悬浮侧栏、水膜微边卡片、按钮与胶囊播放条。"""

from __future__ import annotations

CODA_GTK_CSS = """
window, .background {
    background-image: radial-gradient(circle at 12% 8%, rgba(58, 86, 120, 0.11), transparent 52%),
                      radial-gradient(circle at 88% 90%, rgba(75, 55, 82, 0.09), transparent 48%);
    background-color: #101217;
    color: rgba(255, 255, 255, 0.94);
}

.coda-sidebar {
    background-image: linear-gradient(135deg, rgba(255, 255, 255, 0.06), rgba(255, 255, 255, 0.015) 45%, rgba(14, 17, 24, 0.18));
    background-color: rgba(20, 22, 30, 0.68);
    border-radius: 20px;
    border: 1px solid rgba(255, 255, 255, 0.14);
    margin: 10px 0 10px 10px;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.26), inset 0 1px 0 rgba(255, 255, 255, 0.16);
}

.coda-brand-title {
    font-size: 15.5px;
    font-weight: 700;
}

.coda-page-title {
    font-size: 30px;
    font-weight: 700;
}

.coda-subtitle {
    font-size: 12.5px;
    color: rgba(255, 255, 255, 0.58);
}

.coda-section-title {
    font-size: 18px;
    font-weight: 700;
}

.coda-card-list {
    background-color: transparent;
    border: none;
    padding: 4px 0;
}

.coda-card-list row {
    border-radius: 10px;
    padding: 6px 10px;
}

.coda-card-list row:hover {
    background-color: rgba(255, 255, 255, 0.08);
}

.coda-lyric-active {
    font-size: 28px;
    font-weight: 700;
    color: #ffffff;
}

/* 全界面平衡通透悬浮胶囊播放条 */
.coda-floating-bar {
    background-image: linear-gradient(
        180deg,
        rgba(255, 255, 255, 0.1) 0%,
        rgba(255, 255, 255, 0.02) 38%,
        rgba(255, 255, 255, 0.06) 100%
    );
    background-color: rgba(20, 23, 31, 0.56);
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.2);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.28), inset 0 1px 0 rgba(255, 255, 255, 0.24);
    padding: 8px 18px;
    margin-top: 8px;
}

.coda-pill-primary {
    background-color: #fa2d48;
    color: #ffffff;
    border-radius: 999px;
    font-weight: 600;
    padding: 6px 16px;
}

.coda-pill-ghost {
    background-image: linear-gradient(135deg, rgba(255, 255, 255, 0.08), rgba(255, 255, 255, 0.02));
    background-color: rgba(255, 255, 255, 0.05);
    color: rgba(255, 255, 255, 0.94);
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.15);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.16);
    padding: 6px 14px;
}

.coda-pill-ghost:hover {
    background-color: rgba(255, 255, 255, 0.14);
}

.coda-icon-btn {
    background-color: transparent;
    border-radius: 999px;
    border: none;
    min-width: 34px;
    min-height: 34px;
}

.coda-icon-btn:hover {
    background-color: rgba(255, 255, 255, 0.12);
}
"""


def apply_coda_css() -> None:
    """在检测到 GTK4 显示环境时加载全界面统一水感极清液态玻璃样式表。"""
    try:
        import gi

        gi.require_version('Gdk', '4.0')
        gi.require_version('Gtk', '4.0')
        from gi.repository import Gdk, Gtk

        display = Gdk.Display.get_default()
        if display is None:
            return
        provider = Gtk.CssProvider()
        provider.load_from_data(CODA_GTK_CSS.encode('utf-8'))
        Gtk.StyleContext.add_provider_for_display(
            display,
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )
    except Exception:
        pass
