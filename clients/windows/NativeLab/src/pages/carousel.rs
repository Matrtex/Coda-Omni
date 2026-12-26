// 首页与详情横排独立处理滚轮、触控板、拖拽和纵向滚动接力。
use super::*;
use std::time::{Duration, Instant};
mod cards;
mod collection;
mod hstrip_cache;
pub(crate) mod optics;
mod play_button;
mod row_cache;
mod shelves;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Row {
    Mine,
    Recommended,
    Featured,
    Albums,
    Detail,
}

#[derive(Default)]
struct Motion {
    bounds: Option<Rect>,
    max: f32,
    value: f32,
    from: f32,
    target: f32,
    elapsed: f32,
}

impl Motion {
    fn arrange(&mut self, area: Rect, width: f32) -> f32 {
        self.bounds = Some(area);
        self.max = (width - (area.right - area.left)).max(0.);
        self.value = self.value.min(self.max);
        self.target = self.target.min(self.max);
        self.from = self.from.min(self.max);
        self.value
    }
    fn step(&mut self, rows: f32) -> bool {
        if self.max <= 1.
            || !rows.is_finite()
            || rows == 0.
            || (rows > 0. && self.target >= self.max - 1.)
            || (rows < 0. && self.target <= 1.)
        {
            return false;
        }
        self.from = self.value;
        self.target = (self.target + 210. * rows).clamp(0., self.max);
        self.elapsed = 0.;
        true
    }
    fn tick(&mut self, dt: f32) {
        if self.value != self.target {
            self.elapsed += dt;
            let k = (1. - self.elapsed / 0.280).clamp(0., 1.);
            self.value = self.target + (self.from - self.target) * k.powi(4);
        }
    }
}

#[derive(Default)]
pub(crate) struct Carousels {
    rows: [Motion; 5],
    press: Option<(usize, f32, f32, f32, bool)>,
    vertical: Option<Instant>,
    collection_filter: String,
    chips: Vec<(Rect, String)>,
    chip_press: Option<(Rect, String, f32, f32, bool)>,
    reset_scroll: bool,
}
impl Carousels {
    pub(super) fn keyword_strip(&mut self, area: Rect, width: f32) -> f32 {
        self.rows[0].arrange(area, width)
    }
    pub fn begin_frame(&mut self) {
        for r in &mut self.rows {
            r.bounds = None;
        }
        self.chips.clear();
    }
    pub(super) fn collection_filter(&self) -> &str {
        &self.collection_filter
    }
    pub(super) fn set_collection_filter(&mut self, key: String) {
        self.collection_filter = key;
    }
    pub(super) fn push_chip(&mut self, area: Rect, key: String) {
        self.chips.push((area, key));
    }
    pub(super) fn take_scroll_reset(&mut self) -> bool {
        std::mem::take(&mut self.reset_scroll)
    }
    fn begin_chip(&mut self, x: f32, y: f32) -> bool {
        self.chip_press = None;
        let Some((r, key)) = self.chips.iter().find(|(r, _)| inside(*r, x, y)) else {
            return false;
        };
        self.chip_press = Some((*r, key.clone(), x, y, false));
        true
    }
    pub fn moving(&self) -> bool {
        self.rows
            .iter()
            .any(|r| r.value != r.target && r.bounds.is_some())
            || self.press.is_some_and(|p| p.4)
    }
    /// 检测任意横排是否处于惯性滑动或拖拽状态（不依赖当帧已布局的 `bounds`，保证位于滚动行上方的静态行也能命中行缓存）。
    pub(crate) fn any_row_moving(&self) -> bool {
        self.rows.iter().any(|r| r.value != r.target) || self.press.is_some_and(|p| p.4)
    }
    pub(crate) fn row_moving(&self, row: Row) -> bool {
        let r = &self.rows[row as usize];
        (r.value != r.target && r.bounds.is_some())
            || self.press.is_some_and(|p| p.0 == row as usize && p.4)
    }
    pub(crate) fn row_states(&self) -> [(Option<Rect>, f32); 5] {
        std::array::from_fn(|i| (self.rows[i].bounds, self.rows[i].value))
    }
    pub fn hash_state(&self, h: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        for r in &self.rows {
            r.value.to_bits().hash(h);
            r.target.to_bits().hash(h);
        }
        self.collection_filter.hash(h);
    }
    pub fn tick(&mut self, dt: f32, vertical: bool) {
        if vertical {
            self.vertical = Some(Instant::now())
        }
        for r in &mut self.rows {
            r.tick(dt);
        }
    }
    fn at(&self, x: f32, y: f32) -> Option<usize> {
        self.rows
            .iter()
            .position(|r| r.bounds.is_some_and(|b| inside(b, x, y)))
    }
    fn wheel(&mut self, (x, y): (f32, f32), rows: f32, h: f32, manual: bool) -> bool {
        let Some(i) = self.at(x, y) else { return false };
        let r = &mut self.rows[i];
        if self.press.is_some()
            || (!manual
                && (r.bounds.is_some_and(|b| b.top < 26. || b.bottom > h - 36.)
                    || self
                        .vertical
                        .is_some_and(|v| v.elapsed() < Duration::from_millis(420))))
        {
            return false;
        }
        r.step(rows)
    }
    fn begin(&mut self, x: f32, y: f32) {
        self.press = None;
        if let Some(i) = self.at(x, y) {
            let r = &mut self.rows[i];
            r.target = r.value;
            if r.max > 1. {
                self.press = Some((i, x, y, r.value, false));
            }
        }
    }
    pub fn drag(&mut self, x: f32, y: f32) -> bool {
        if let Some((r, _, x0, y0, cancelled)) = &mut self.chip_press {
            if (x - *x0).abs().max((y - *y0).abs()) >= 6. || !inside(*r, x, y) {
                *cancelled = true;
            }
            return false;
        }
        let Some((i, x0, y0, base, started)) = &mut self.press else {
            return false;
        };
        let dx = x - *x0;
        *started |= dx.abs() > 7. && dx.abs() > (y - *y0).abs();
        if *started {
            let r = &mut self.rows[*i];
            r.value = (*base - dx).clamp(0., r.max);
            r.target = r.value;
        }
        *started
    }
    pub fn cancel_press(&mut self) {
        self.press = None;
        self.chip_press = None;
    }
    pub fn release(&mut self) {
        self.press = None;
        if let Some((_, key, _, _, cancelled)) = self.chip_press.take() {
            if !cancelled {
                self.collection_filter = key;
                self.reset_scroll = true;
            }
        }
    }
}

impl Model {
    fn carousel_allowed(&self, x: f32, y: f32) -> bool {
        !self.stage.open
            && self.wave.is_none()
            && self.shell.panel.is_none()
            && self.shell.edit.is_none()
            && !self.shell.bar.is_some_and(|b| inside(b, x, y))
    }
    pub fn press_carousel(&mut self, x: f32, y: f32) {
        self.shell.carousels.chip_press = None;
        if self.carousel_allowed(x, y) {
            if matches!(self.page, Page::Collection | Page::Browse(Row::Mine))
                && self.shell.carousels.begin_chip(x, y)
            {
                return;
            }
            self.shell.carousels.begin(x, y)
        }
    }
    pub fn carousel_wheel(&mut self, rows: f32, h: f32, manual: bool) -> bool {
        if !self.carousel_allowed(self.cursor.0, self.cursor.1)
            || (!manual && self.target != self.scroll)
        {
            return false;
        }
        self.shell.carousels.wheel(self.cursor, rows, h, manual)
    }
}
