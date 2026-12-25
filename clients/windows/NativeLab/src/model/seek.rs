// 拖动手柄按实际可用行程映射鼠标，进度预览与音量使用相同端点。
use super::{Action, Model};
use crate::paint::Rect;
fn value(stage: bool, x: f32, r: Rect) -> f32 {
    if stage {
        crate::slider::drag_value(x, r)
    } else {
        ((x - r.left) / (r.right - r.left).max(1.)).clamp(0., 1.)
    }
}
impl Model {
    pub(super) fn volume(&mut self, x: f32) {
        if let Some((r, _)) = self.hotspots.iter().find(|(_, a)| *a == Action::Volume) {
            self.media.set_volume(value(self.stage.open, x, *r));
        }
    }
    pub(super) fn scrub(&mut self, x: f32) {
        if let Some(r) = self.seek {
            // 进度拖动只更新预览时间，松手时一次性提交给播放线程。
            self.preview = Some(self.duration() as f64 * value(self.stage.open, x, r) as f64);
        }
    }
}
