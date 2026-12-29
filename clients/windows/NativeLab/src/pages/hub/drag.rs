// 拖动期间只更新预览位置。释放时核对启用列表及来源标识，保证异步刷新后不会移错行。
use super::*;

pub(crate) struct SourceDrag {
    ids: Vec<String>,
    from: usize,
    origin: f32,
    pub offset: f32,
    pub slot: usize,
}
impl Model {
    fn active_ids(&self) -> Vec<String> {
        self.online
            .plugins
            .iter()
            .filter(|p| p.enabled && !p.lx)
            .map(|p| p.id.clone())
            .collect()
    }
    pub(crate) fn begin_source_drag(&mut self, index: usize, y: f32) {
        let Some(p) = self
            .online
            .plugins
            .get(index)
            .filter(|p| p.enabled && !p.lx)
        else {
            return;
        };
        let ids = self.active_ids();
        if let Some(from) = ids.iter().position(|id| *id == p.id) {
            self.shell.index.drag = Some(SourceDrag {
                ids,
                from,
                origin: y,
                offset: 0.,
                slot: from,
            });
            self.target = self.scroll;
        }
    }
    pub(crate) fn preview_source_drag(&mut self, y: f32) {
        if let Some(d) = &mut self.shell.index.drag {
            let row = (d.from as f32 + (y - d.origin) / 64.).clamp(0., (d.ids.len() - 1) as f32);
            d.slot = row.round() as usize;
            d.offset = (row - d.from as f32) * 64.;
        }
    }
    pub(crate) fn finish_source_drag(&mut self, y: f32, cancel: bool) {
        self.preview_source_drag(y);
        let Some(d) = self.shell.index.drag.take() else {
            return;
        };
        if cancel || self.page != Page::Sources || d.slot == d.from || d.ids != self.active_ids() {
            return;
        }
        if let Some(i) = self
            .online
            .plugins
            .iter()
            .position(|p| !p.lx && p.id == d.ids[d.from])
        {
            self.move_source(i, d.slot as i32 - d.from as i32);
        }
    }
    pub(crate) fn move_source(&mut self, index: usize, delta: i32) {
        let Some(p) = self
            .online
            .plugins
            .get(index)
            .filter(|p| p.enabled && !p.lx)
        else {
            return;
        };
        if self.shell.panel == Some(Panel::PlatformActions) {
            if self.shell.editing_source.as_ref() != Some(&p.id) {
                return;
            }
            self.hide_panel();
        }
        let mut ids = self.active_ids();
        let Some(from) = ids
            .iter()
            .position(|id| *id == self.online.plugins[index].id)
        else {
            return;
        };
        let Some(to) = from
            .checked_add_signed(delta as isize)
            .filter(|&n| n < ids.len() && n != from)
        else {
            return;
        };
        let moved = ids.remove(from);
        let moved_id = moved.clone();
        ids.insert(to, moved);
        let prefs = &mut self.shell.prefs;
        prefs.source_order = crate::online::merge_active_order(&prefs.source_order, &ids);
        if from == 0 || to == 0 {
            prefs.primary_source = ids[0].clone();
        }
        self.online
            .set_source_priority(prefs.primary_source.clone(), prefs.source_order.clone());
        self.online.clear_aggregate_search_cache();
        self.clear_aggregate_saved_search();
        self.save();
        if self.shell.index.restore_focus.is_some() {
            self.shell.index.restore_focus = self
                .online
                .plugins
                .iter()
                .position(|p| p.id == moved_id)
                .map(|i| Action::Do(Cmd::PlatformActions(i)));
        }
    }
}
impl SourceDrag {
    pub fn preview(&self, rows: &mut Vec<usize>, m: &Model) -> Option<(usize, f32)> {
        if rows.len() != self.ids.len()
            || rows
                .iter()
                .zip(&self.ids)
                .any(|(i, id)| m.online.plugins[*i].id != *id)
        {
            return None;
        }
        let i = rows.remove(self.from);
        rows.insert(self.slot, i);
        Some((i, self.from as f32 * 64. + self.offset))
    }
}
