"""Linux GTK4 + Libadwaita 全界面统一液态玻璃样式表：深色烟熏黑曜石与浅色零黑边柔空气阴影严格对齐旗舰规范。"""

from __future__ import annotations

CODA_GTK_CSS = """
window, .background {
    background-image: radial-gradient(circle at 12% 8%, rgba(255, 255, 255, 0.04), transparent 52%),
                      radial-gradient(circle at 88% 90%, rgba(226, 228, 234, 0.03), transparent 48%);
    background-color: #0b0b0d;
    color: rgba(255, 255, 255, 0.96);
}

scrolledwindow, listview, listbox, listbox row, button, box {
    outline-style: none;
    outline-width: 0;
}

.coda-sidebar {
    background-color: #111114;
    border-radius: 0;
    border: none;
    border-right: 1px solid rgba(255, 255, 255, 0.075);
    margin: 0;
    box-shadow: none;
}

.coda-platform-logo {
    border-radius: 7px;
}

.coda-platform-rail {
    margin-bottom: 6px;
}

.coda-rail-pill {
    border-radius: 11px;
    padding: 4px 10px;
    font-size: 12px;
    background-color: transparent;
    color: rgba(255, 255, 255, 0.72);
    border: 1px solid transparent;
    transition: background-color 200ms ease, transform 220ms cubic-bezier(0.34, 1.56, 0.64, 1);
}

.coda-rail-pill:hover {
    background-color: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.96);
}

.coda-rail-pill.coda-rail-active {
    background-color: rgba(255, 255, 255, 0.14);
    border-color: rgba(255, 255, 255, 0.085);
    color: #f2f3f6;
    font-weight: 600;
}

window.coda-light .coda-rail-pill {
    color: rgba(26, 27, 31, 0.72);
}

window.coda-light .coda-rail-pill.coda-rail-active {
    background-image: linear-gradient(180deg, rgba(255, 255, 255, 1.0), rgba(246, 247, 250, 0.96));
    background-color: #ffffff;
    border: none;
    box-shadow: 0 3px 14px rgba(0, 0, 0, 0.06);
    color: #141518;
}

.coda-sidebar row {
    border-radius: 0;
    color: rgba(255, 255, 255, 0.68);
    transition: background-color 220ms cubic-bezier(0.34, 1.56, 0.64, 1), transform 240ms cubic-bezier(0.34, 1.56, 0.64, 1);
}

.coda-sidebar row:hover {
    background-image: linear-gradient(90deg, transparent 0%, rgba(255, 255, 255, 0.07) 18%, rgba(255, 255, 255, 0.04) 70%, transparent 100%);
    transform: translateX(3px);
}

.coda-sidebar row.coda-nav-active {
    background-image: linear-gradient(
        90deg,
        transparent 0%,
        rgba(255, 255, 255, 0.14) 16%,
        rgba(255, 255, 255, 0.09) 48%,
        rgba(255, 255, 255, 0.03) 82%,
        transparent 100%
    );
    color: #f2f3f6;
    font-weight: 600;
}

window.coda-light .coda-sidebar row {
    color: rgba(26, 27, 31, 0.72);
}

window.coda-light .coda-sidebar row.coda-nav-active {
    border-radius: 10px;
    background-image: linear-gradient(
        90deg,
        rgba(255, 255, 255, 0.96) 0%,
        rgba(250, 251, 253, 0.84) 38%,
        rgba(244, 245, 248, 0.45) 74%,
        transparent 100%
    );
    box-shadow: 0 2px 10px rgba(0, 0, 0, 0.055);
    color: #141518;
}

window.coda-light, window.coda-light .background {
    background-image: radial-gradient(circle at 12% 8%, rgba(214, 216, 224, 0.22), transparent 52%),
                      radial-gradient(circle at 88% 90%, rgba(220, 222, 228, 0.18), transparent 48%);
    background-color: #fafafb;
    color: #141518;
}

window.coda-light .coda-sidebar {
    background-color: #f3f3f5;
    border: none;
    box-shadow: 1px 0 12px rgba(0, 0, 0, 0.04);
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

window.coda-light .coda-subtitle {
    color: rgba(26, 27, 31, 0.62);
}

.coda-section-title {
    font-size: 18px;
    font-weight: 700;
}

.coda-comment-count {
    font-size: 13px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.56);
    margin-left: 6px;
}

window.coda-light .coda-comment-count {
    color: rgba(26, 27, 31, 0.54);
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
    background-color: rgba(255, 255, 255, 0.07);
}

window.coda-light .coda-card-list row:hover {
    background-color: rgba(20, 21, 24, 0.045);
}

.coda-lyric-active {
    font-size: 31px;
    font-weight: 700;
    color: #f2f3f6;
}

window.coda-light .coda-lyric-active {
    color: #141518;
}

.coda-lyric-near {
    font-size: 23px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.48);
}

.coda-lyric-mid {
    font-size: 22px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.28);
}

.coda-lyric-far {
    font-size: 21px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.14);
}

/* 统一黑曜石烟熏液态玻璃悬浮胶囊播放条 */
.coda-floating-bar {
    background-image: linear-gradient(
        180deg,
        rgba(255, 255, 255, 0.04) 0%,
        rgba(0, 0, 0, 0.04) 100%
    );
    background-color: rgba(11, 11, 14, 0.72);
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.085);
    box-shadow: 0 18px 44px rgba(0, 0, 0, 0.52), 0 4px 14px rgba(0, 0, 0, 0.3);
    padding: 8px 18px;
    margin-top: 8px;
}

window.coda-light .coda-floating-bar {
    background-image: linear-gradient(180deg, rgba(255, 255, 255, 0.94), rgba(246, 247, 250, 0.88));
    background-color: rgba(255, 255, 255, 0.88);
    border: none;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.088), 0 1px 4px rgba(0, 0, 0, 0.04);
    color: #141518;
}

/* 居中 3 秒液态玻璃悬浮提示胶囊 */
.coda-liquid-toast {
    background-color: rgba(11, 11, 14, 0.84);
    border: 1px solid rgba(255, 255, 255, 0.085);
    border-radius: 999px;
    color: #f2f3f6;
    font-size: 13px;
    font-weight: 600;
    padding: 10px 20px;
    box-shadow: 0 18px 44px rgba(0, 0, 0, 0.52);
}

window.coda-light .coda-liquid-toast {
    background-color: rgba(255, 255, 255, 0.94);
    border: none;
    color: #141518;
    box-shadow: 0 10px 28px rgba(0, 0, 0, 0.1), 0 2px 6px rgba(0, 0, 0, 0.045);
}

/* 统一音质下拉与待播队列 Popover 液态玻璃表面 */
popover.coda-popover > contents {
    background-color: rgba(11, 11, 14, 0.9);
    border: 1px solid rgba(255, 255, 255, 0.085);
    border-radius: 16px;
    padding: 8px;
    box-shadow: 0 20px 48px rgba(0, 0, 0, 0.54);
    color: #f2f3f6;
}

window.coda-light popover.coda-popover > contents {
    background-color: rgba(255, 255, 255, 0.96);
    border: none;
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.11), 0 2px 6px rgba(0, 0, 0, 0.045);
    color: #141518;
}

/* 评论热门/最新同心圆角胶囊排序容器 */
.coda-sort-group {
    background-color: rgba(255, 255, 255, 0.09);
    border-radius: 16px;
    padding: 3px;
}

window.coda-light .coda-sort-group {
    background-color: rgba(20, 21, 24, 0.06);
    border: none;
}

.coda-sort-pill {
    border-radius: 13px;
    padding: 4px 12px;
    font-size: 12px;
    background-color: transparent;
    border: none;
    color: rgba(255, 255, 255, 0.68);
}

.coda-sort-pill.active {
    background-color: rgba(255, 255, 255, 0.2);
    color: #f2f3f6;
    font-weight: 600;
}

window.coda-light .coda-sort-pill {
    color: rgba(26, 27, 31, 0.64);
}

window.coda-light .coda-sort-pill.active {
    background-color: #ffffff;
    color: #141518;
    box-shadow: 0 2px 8px rgba(0, 0, 0, 0.06);
}

.coda-pill-primary {
    background-image: linear-gradient(180deg, #fafafa, #e6e7ec);
    background-color: #f2f3f6;
    color: #0d0e12;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.35);
    font-weight: 700;
    padding: 6px 16px;
}

.coda-pill-ghost {
    background-color: rgba(11, 11, 14, 0.72);
    color: #f2f3f6;
    border-radius: 999px;
    border: 1px solid rgba(255, 255, 255, 0.085);
    padding: 6px 14px;
}

.coda-pill-ghost:hover {
    background-color: rgba(255, 255, 255, 0.12);
}

window.coda-light .coda-pill-ghost {
    background-image: linear-gradient(180deg, rgba(255, 255, 255, 0.99), rgba(246, 247, 250, 0.96));
    background-color: #ffffff;
    color: #141518;
    border: none;
    box-shadow: 0 3px 14px rgba(0, 0, 0, 0.055);
}

window.coda-light .coda-pill-primary {
    background-image: linear-gradient(180deg, #1b1e26, #141518);
    background-color: #141518;
    color: #ffffff;
    border: none;
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.14);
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

window.coda-light .coda-icon-btn:hover {
    background-color: rgba(20, 21, 24, 0.065);
}
"""


def apply_coda_css() -> None:
    """在检测到 GTK4 显示环境时加载全界面统一液态玻璃样式表。"""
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
