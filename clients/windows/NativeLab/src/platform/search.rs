// 同步原生输入框与窗口坐标。仅在没有文本与输入法预编辑时透出背后的占位符。
use super::*;

pub(super) fn search_geometry(width: i32, dpi: i32, inset: i32) -> [i32; 4] {
    let scale = dpi.max(1) as f32 / 96.;
    let r = crate::wall::hub::search_input_rect((width - 2 * inset) as f32 / scale);
    let [x, y, right, bottom] = [r.left, r.top + 5., r.right, r.bottom - 4.]
        .map(|x| (x * scale).round() as i32);
    [x + inset, y + inset, right - x, bottom - y]
}
pub(super) fn field_geometry(kind: Edit, client: RECT, dpi: i32, inset: i32) -> [i32; 4] {
    if kind == Edit::Search {
        return search_geometry(client.right, dpi, inset);
    }
    // 弹窗始终居中，窗口阴影左右、上下对称。
    let scale = dpi.max(1) as f32 / 96.;
    let r = crate::panel::input_pill(client.right as f32 / scale, client.bottom as f32 / scale);
    let [x, y, right, bottom] = [r.left + 16., r.top + 8., r.right - 16., r.bottom - 8.]
        .map(|v| (v * scale).round() as i32);
    [x, y, right - x, bottom - y]
}

pub(super) fn field_light(kind: Edit, m: &Model) -> bool {
    if matches!(kind, Edit::Comment(_)) { m.online.composer.light } else { m.light }
}

pub(super) fn active_geometry(kind: Edit, m: &Model, client: RECT, dpi: i32, inset: i32) -> Option<[i32; 4]> {
    let Edit::Comment(id) = kind else {
        return Some(field_geometry(kind, client, dpi, inset));
    };
    if !m.stage.open || m.shell.panel != Some(Panel::Comments) || m.shell.leaving
        || id != m.index() || !m.online.composer.writable || m.online.composer.sending
    {
        return None;
    }
    // 跟随当前帧输入胶囊的位置，包括舞台过渡和窗口缩放。
    let (r, _) = m.hotspots.iter().find(|(_, action)| *action == Action::Do(Cmd::Input(kind)))?;
    let scale = dpi.max(96) as f32 / 96.;
    let [x, y, width, height] = [r.left + 16., r.top + 10., r.right - r.left - 32., 22.]
        .map(|v| (v * scale).round() as i32);
    Some([x + inset, y + inset, width, height])
}

pub(super) unsafe fn layer(hwnd: HWND, empty: bool) -> Result<()> {
    SetLayeredWindowAttributes(
        hwnd,
        field_colors().1,
        255,
        if empty { LWA_COLORKEY } else { LWA_ALPHA },
    )
}
impl Host {
    pub unsafe fn sync_field(&mut self, m: &mut Model) -> bool {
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
            m.mosaic.suggest.clear();
            m.mosaic.search_blurred = false;
            if m.shell.edit == Some(Edit::Search) {
                m.shell.edit = None;
            }
            return true;
        }
        let dpi = crate::ui_scale::current() as i32;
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
        let Some(bounds) = active_geometry(field.kind, m, r, dpi, margin(self.hwnd)) else {
            self.field = None;
            m.shell.edit = None;
            m.shell.edit_focused = false;
            return true;
        };
        let changed = bounds != field.geometry;
        if changed {
            let [x, y, w, h] = bounds;
            let _ = SetWindowPos(field.hwnd, None, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
            field.geometry = bounds;
        }
        let light = field_light(field.kind, m);
        let theme_changed = FIELD_LIGHT.replace(light) != light;
        let blurred = GetFocus() != field.hwnd;
        if field.kind != Edit::Search {
            if theme_changed {
                // 仅重刷原生文字区，不重建 EDIT 或写回文字，以保留选区和 IME 上下文。
                let _ = InvalidateRect(Some(field.hwnd), None, true);
            }
            let focused = !blurred;
            let focus_changed = m.shell.edit_focused != focused;
            m.shell.edit_focused = focused;
            return changed || theme_changed || focus_changed;
        }
        let focus_changed = blurred != m.mosaic.search_blurred;
        m.mosaic.search_blurred = blurred;
        if blurred {
            m.mosaic.cancel_hot();
            m.mosaic.suggest.dismiss();
        } else if focus_changed {
            m.mosaic.suggest.on_focus();
        }
        let is_composing = composing(field.hwnd);
        let text_len = GetWindowTextLengthW(field.hwnd);
        let empty = text_len == 0 && !is_composing;
        let mut draft_changed = false;
        if !blurred && !is_composing {
            let draft = if text_len > 0 {
                let mut buf = vec![0u16; (text_len as usize).min(512) + 1];
                let n = GetWindowTextW(field.hwnd, &mut buf);
                String::from_utf16_lossy(&buf[..n as usize])
            } else {
                String::new()
            };
            draft_changed = m.mosaic.suggest.set_draft(&draft);
        }
        if theme_changed || (CUSTOM.get() && field.transparent != empty) {
            if CUSTOM.get() && layer(field.hwnd, empty).is_ok() {
                field.transparent = empty;
            }
            let _ = InvalidateRect(Some(field.hwnd), None, true);
        }
        let before = m.mosaic.is_input_empty(&m.shell.query);
        m.mosaic.set_draft_empty(Some(empty));
        if empty && !before && !m.mosaic.library_only {
            m.online.load_hot_words();
        }
        before != empty || changed || focus_changed || draft_changed || theme_changed
    }

    /// 处理搜索框专属的上下键选择联想、回车提交选中项、Esc 收起下拉与点击联想项。
    pub(super) unsafe fn handle_search_key(&mut self, msg: &MSG, m: &mut Model) -> Option<bool> {
        let field = self.field.as_ref()?;
        if field.kind != Edit::Search || msg.hwnd != field.hwnd || msg.message != WM_KEYDOWN {
            return None;
        }
        let key = msg.wParam.0 as u16;
        if (key == VK_UP.0 || key == VK_DOWN.0) && !composing(field.hwnd) && m.mosaic.suggest.visible() {
            let delta = if key == VK_DOWN.0 { 1 } else { -1 };
            m.mosaic.suggest.move_selection(delta);
            return Some(true);
        }
        if key == VK_ESCAPE.0 && !composing(field.hwnd) && m.mosaic.suggest.visible() {
            m.mosaic.suggest.dismiss();
            return Some(true);
        }
        if key == VK_RETURN.0 && !composing(field.hwnd) {
            if let Some(picked) = m.mosaic.suggest.selected_text() {
                m.submit(Edit::Search, &picked);
                m.mosaic.set_draft_empty(None);
                self.field = None;
                m.shell.edit = None;
                let _ = SetFocus(Some(self.hwnd));
                return Some(true);
            }
        }
        None
    }

    pub(super) unsafe fn handle_search_click(&mut self, x: f32, y: f32, m: &mut Model) -> bool {
        if let Some(picked) = m.mosaic.suggest.hit_text(x, y) {
            m.submit(Edit::Search, &picked);
            self.field = None;
            m.shell.edit = None;
            m.mosaic.set_draft_empty(None);
            let _ = SetFocus(Some(self.hwnd));
            return true;
        }
        if m.mosaic.suggest.contains(x, y) {
            return true;
        }
        let dropdown_open = m.mosaic.suggest.visible();
        if !dropdown_open && m.mosaic.begin_hot(x, y) {
            let _ = SetCapture(self.hwnd);
            return true;
        }
        if m.mosaic.clear_button_hit(x, y) {
            m.clear_search_hub();
            if let Some(f) = self.field.as_ref() {
                let _ = SetWindowTextW(f.hwnd, w!(""));
            }
            m.mosaic.set_draft_empty(Some(true));
            return true;
        }
        if m.hit(x, y) == Some(Action::Do(Cmd::Input(Edit::Search))) {
            if let Some(f) = self.field.as_ref() {
                let _ = SetFocus(Some(f.hwnd));
            }
            m.mosaic.suggest.on_focus();
            return true;
        }
        self.field = None;
        m.shell.edit = None;
        m.mosaic.set_draft_empty(None);
        m.mosaic.suggest.clear();
        let _ = SetFocus(Some(self.hwnd));
        // 收起下拉的这次按下不能再交给底层专辑墙或结果行。
        dropdown_open
    }
}
