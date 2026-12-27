// 管理工作区滚动条的绘制、滑块行程和命中范围。
use super::*;

#[derive(Clone, Copy)]
pub struct ScrollThumb {
    pub travel: f32,
    pub limit: f32,
}
impl Model {
    pub fn track_thumb(&mut self, side: bool, area: Rect, track: f32, limit: f32) {
        self.shell.scrolling.bars[side as usize].edge = Some(area.right);
        let travel = track - (area.bottom - area.top);
        if travel <= 0. || limit <= 0. {
            return;
        }
        self.shell.scrollbars[side as usize] = Some(ScrollThumb { travel, limit });
        let hit = Rect {
            left: area.right - 11.,
            right: area.right + 2.,
            ..area
        };
        self.register(hit, Action::Do(crate::shell::Cmd::Scrollbar(side)));
    }
}
impl Scene {
    pub(super) fn workspace_scroll(&self, m: &mut Model) {
        if matches!(m.page, crate::model::Page::Wall | crate::model::Page::Flow) || self.h < 140. {
            return;
        }
        let limit = (m.shell.content_h + 98. - self.h).max(0.);
        m.target = m.target.min(limit);
        if limit <= 0.5 {
            return;
        }
        let top = 51.;
        let track = self.h - top - 7.;
        let height = (track * self.h / (self.h + limit)).clamp(34., track);
        let y = top + (track - height) * (m.scroll / limit).clamp(0., 1.);
        let hover = m.cursor.0 > self.w - 15. && m.cursor.1 >= top;
        let w = if hover { 6.5 } else { 4.5 };
        let thumb = rect(self.w - w - 3.5, y, w, height);
        let alpha = if hover { 0.52 } else if m.light { 0.21 } else { 0.30 };
        self.p.fill(thumb, w * 0.5, ink(m), m.shell.scrolling.bars[0].opacity.v * alpha);
        m.track_thumb(false, thumb, track, limit);
    }
}
