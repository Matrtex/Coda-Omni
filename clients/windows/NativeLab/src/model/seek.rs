// 拖动手柄按实际可用行程映射鼠标，进度预览与水平/垂直音量滑杆均精确贴合端点。
use super::{Action, Model};
use crate::paint::Rect;

fn value(stage: bool, x: f32, r: Rect) -> f32 {
    if stage {
        crate::slider::drag_value(x, r)
    } else {
        ((x - r.left) / (r.right - r.left).max(1.)).clamp(0., 1.)
    }
}

pub(crate) fn vertical_volume_value(y: f32, r: Rect) -> f32 {
    let h = (r.bottom - r.top).max(1.);
    let pad = 6.0_f32.min(h * 0.2);
    ((r.bottom - pad - y) / (h - 2. * pad).max(1.)).clamp(0., 1.)
}

impl Model {
    pub(super) fn volume(&mut self, x: f32, y: f32) {
        if let Some((r, _)) = self.hotspots.iter().rev().find(|(_, a)| *a == Action::Volume) {
            let v = if (r.bottom - r.top) > (r.right - r.left) {
                vertical_volume_value(y, *r)
            } else {
                value(self.stage.open, x, *r)
            };
            self.media.set_volume(v);
        }
    }
    pub(super) fn scrub(&mut self, x: f32) {
        if let Some(r) = self.seek {
            // 进度拖动只更新预览时间，松手时一次性提交给播放线程。
            self.preview = Some(self.duration() as f64 * value(self.stage.open, x, r) as f64);
        }
    }
}
