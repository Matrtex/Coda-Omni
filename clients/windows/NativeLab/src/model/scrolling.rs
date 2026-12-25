// 以真实时间推进页面、侧栏和抽屉滚动，拖动滚动条时直接跟手。
use super::Model;
use crate::shell::Tween;

#[derive(Default)]
pub(crate) struct Axis {
    speed: f64,
    residual: f64,
}

impl Axis {
    pub fn step(&mut self, value: &mut f32, target: f32, dt: f32) {
        if *value == target {
            *self = Self::default();
            return;
        }
        if dt <= 0. {
            return;
        }
        // 临界阻尼的闭式解。保留大列表的亚像素尾数，避免在高刷屏上卡在同一像素。
        let dx = f64::from(*value) - f64::from(target) + self.residual;
        let t = f64::from(dt);
        let omega = 23.;
        let decay = (-omega * t).exp();
        let impulse = self.speed + omega * dx;
        let dist = (dx + t * impulse) * decay;
        self.speed = (self.speed - t * omega * impulse) * decay;
        let next = f64::from(target) + dist;
        if dist * dx <= 0. || dist.abs() < 0.05 || next as f32 == target {
            *value = target;
            *self = Self::default();
        } else {
            *value = next as f32;
            self.residual = next - f64::from(*value);
        }
    }
}
#[derive(Default)]
pub(crate) struct Indicator {
    pub opacity: Tween,
    hold: f32,
    pub edge: Option<f32>,
}
impl Indicator {
    pub fn show(&mut self) {
        self.hold = 1.15;
    }
    fn tick(&mut self, dt: f32, active: bool) -> bool {
        if active {
            self.show();
        } else {
            self.hold = (self.hold - dt).max(0.);
        }
        let previous = self.opacity.v;
        self.opacity.step(self.hold > 0., dt, 0.14, 0.54);
        self.opacity.v != previous
    }
}
#[derive(Default)]
pub(crate) struct Scrolling {
    pub main: Axis,
    pub panel: Axis,
    pub side: Axis,
    pub side_target: Option<f32>,
    pub bars: [Indicator; 2],
    pub tracking: bool,
    pub queue_focus: bool,
}

/// 计算打开播放列表时将当前播放曲目置于视口中上方的目标滚动偏移（夹紧至有效范围）。
pub(crate) fn queue_focus_offset(
    queue: &[usize],
    current: usize,
    view_h: f32,
    pitch: f32,
    trailing_pad: f32,
) -> Option<f32> {
    let pos = queue.iter().position(|&id| id == current)?;
    let total_h = queue.len() as f32 * pitch + trailing_pad;
    let limit = (total_h - view_h.max(1.)).max(0.);
    let ideal = pos as f32 * pitch - (view_h - pitch).max(0.) * 0.35;
    Some(ideal.clamp(0., limit))
}
impl Scrolling {
    pub fn moving(&self) -> bool {
        self.side_target.is_some() || self.bars.iter().any(|b| b.opacity.active())
    }
    pub fn near(&self, x: f32) -> bool {
        self.bars
            .iter()
            .any(|b| b.edge.is_some_and(|edge| (x - edge).abs() < 16.))
    }
}
impl Model {
    pub fn scroll_frame(&mut self, dt: f32) -> bool {
        let s = &mut self.shell;
        let a = &mut s.scrolling;
        let mut changed = false;
        if let Some(goal) = a.side_target {
            let goal = goal.clamp(0., s.side_limit);
            a.side.step(&mut s.side_offset, goal, dt);
            if s.side_offset == goal {
                a.side_target = None;
            }
            changed = true;
        }
        a.panel.step(&mut s.offset, s.scroll_to, dt);
        for (i, b) in a.bars.iter_mut().enumerate() {
            let active=(i==0 && self.scroll!=self.target)||(i==1 && a.side_target.is_some()) ||
              b.edge.is_some_and(|edge|(self.cursor.0-edge).abs()<16.&&self.cursor.1>=0.) ||
              self.press.as_ref().is_some_and(|p|matches!(p.action,super::Action::Do(crate::shell::Cmd::Scrollbar(side)) if usize::from(side)==i));
            changed |= b.tick(dt, active);
        }
        changed
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wheel_accelerates_then_settles_independent_of_refresh() {
        for hz in [60, 120, 144, 240] {
            let mut axis = Axis::default();
            let mut value = 0.;
            for _ in 0..hz / 6 {
                axis.step(&mut value, 94., 1. / hz as f32);
            }
            assert!((value - 84.17).abs() < 0.1, "{hz}: {value}");
            let prev = value;
            axis.step(&mut value, 188., 1. / hz as f32);
            assert!(value > prev && value < prev + 10.);
            for _ in 0..hz {
                axis.step(&mut value, 0., 1. / hz as f32);
                assert!(value >= 0.);
            }
            assert_eq!(value, 0.);
        }
    }
    #[test]
    fn sidebar_fractional_wheel_and_overlay_timeout() {
        let mut m = Model::new();
        m.cursor = (70., 330.);
        m.shell.side_limit = 1500.;
        for _ in 0..120 {
            m.scroll_overlay(1. / 120.);
        }
        assert_eq!(m.shell.side_offset, 0.);
        m.scroll_frame(0.04);
        assert!((1.0..40.).contains(&m.shell.side_offset));
        for _ in 0..60 {
            m.scroll_frame(1. / 60.);
        }
        assert!((m.shell.side_offset - 64.).abs() < 0.01);
        assert_eq!(m.shell.scrolling.bars[1].opacity.v, 1.);
        assert!(!m.shell.scrolling.moving());
        for _ in 0..120 {
            m.scroll_frame(1. / 60.);
        }
        assert_eq!(m.shell.scrolling.bars[1].opacity.v, 0.);
    }

    #[test]
    fn queue_focus_offset_centers_current_track_within_bounds() {
        let queue: Vec<usize> = (0..40).collect();
        // 顶部曲目夹紧在 0。
        assert_eq!(queue_focus_offset(&queue, 0, 420., 56., 16.), Some(0.));
        // 中间曲目落于视口上三分之一至居中位置。
        let mid = queue_focus_offset(&queue, 18, 420., 56., 16.).unwrap();
        assert!((mid - (18. * 56. - (420. - 56.) * 0.35)).abs() < 0.01);
        // 末尾曲目夹紧至最大滚动上限。
        let limit = (40.0_f32 * 56. + 16. - 420.).max(0.);
        assert_eq!(queue_focus_offset(&queue, 39, 420., 56., 16.), Some(limit));
    }
}
