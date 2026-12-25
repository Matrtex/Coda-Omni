// 同步原生输入框与窗口坐标。仅在没有文本与输入法预编辑时透出背后的占位符。
use super::*;
pub(super) unsafe fn layer(hwnd: HWND, empty: bool) -> Result<()> {
    let bg = if FIELD_LIGHT.get() {
        0xffffff
    } else {
        0x181312
    };
    SetLayeredWindowAttributes(
        hwnd,
        COLORREF(bg),
        255,
        if empty { LWA_COLORKEY } else { LWA_ALPHA },
    )
}
impl Host {
    pub unsafe fn sync_search(&mut self, m: &mut Model) -> bool {
        let Some(field) = self.field.as_mut() else {
            return false;
        };
        if field.kind == Edit::Search
            && (m.stage.open
                || !matches!(m.page, model::Page::Wall | model::Page::Search)
                || m.shell.edit != Some(Edit::Search))
        {
            self.field = None;
            m.mosaic.cancel_hot();
            m.mosaic.set_draft_empty(None);
            m.mosaic.search_blurred = false;
            if m.shell.edit == Some(Edit::Search) {
                m.shell.edit = None;
            }
            return true;
        }
        let dpi = GetDpiForWindow(self.hwnd).max(96) as i32;
        if dpi != field.dpi {
            let font = field_font(field.kind, dpi);
            if !font.is_invalid() {
                SendMessageW(
                    field.hwnd,
                    WM_SETFONT,
                    Some(WPARAM(font.0 as usize)),
                    Some(LPARAM(1)),
                );
                let _ = DeleteObject(field.font.into());
                field.font = font;
                field.dpi = dpi;
            }
        }
        let mut r = RECT::default();
        let _ = GetClientRect(self.hwnd, &mut r);
        let bounds = if field.kind == Edit::Search {
            search_geometry(r.right, dpi, margin(self.hwnd))
        } else {
            let (w, h) = (442 * dpi / 96, 35 * dpi / 96);
            [(r.right - w) / 2, (r.bottom - h) / 2, w, h]
        };
        let changed = bounds != field.geometry;
        if changed {
            let [x, y, w, h] = bounds;
            let _ = SetWindowPos(field.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            field.geometry = bounds;
        }
        if field.kind != Edit::Search {
            return changed;
        }
        let blurred = GetFocus() != field.hwnd;
        let focus_changed = blurred != m.mosaic.search_blurred;
        m.mosaic.search_blurred = blurred;
        if blurred {
            m.mosaic.cancel_hot();
        }
        let empty = GetWindowTextLengthW(field.hwnd) == 0 && !composing(field.hwnd);
        if CUSTOM.get() && (field.transparent != empty || FIELD_LIGHT.get() != m.light) {
            FIELD_LIGHT.set(m.light);
            if layer(field.hwnd, empty).is_ok() {
                field.transparent = empty;
            }
            let _ = InvalidateRect(Some(field.hwnd), None, true);
        }
        let before = m.mosaic.is_input_empty(&m.shell.query);
        m.mosaic.set_draft_empty(Some(empty));
        if empty && !before && !m.mosaic.library_only {
            m.online.load_hot_words();
        }
        before != empty || changed || focus_changed
    }
}
