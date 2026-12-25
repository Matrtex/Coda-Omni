// 正在播放舞台的共享几何布局，确保左栏控件、音质浮层锚点与右栏歌词视口精确对齐。
use crate::paint::{rect, Rect};

#[derive(Clone, Copy, Debug)]
pub struct StageLayout {
    pub cx: f32,
    pub side: f32,
    pub cover: Rect,
    pub span: f32,
    pub x: f32,
    pub right: f32,
    pub top: f32,
    pub transport_y: f32,
    pub transport_step: f32,
    pub transport_edge: f32,
    pub volume_bar: Rect,
    pub lx: f32,
    pub end_x: f32,
    pub origin: f32,
    pub viewport: Rect,
}

impl StageLayout {
    pub fn compute(w: f32, h: f32) -> Self {
        // 正式版双栏最多占 1160 DIP，列间距 64 DIP。小窗只缩短封面，不挤占底栏。
        let body = (w - 136.).clamp(340., 1160.);
        let left = (body - 64.) * 0.44;
        let cx = (w - body + left) * 0.5;
        let side = left.min(348.).min(h - 374.).max(96.);
        let y = 52. + ((h - 130. - side - 244.) * 0.5).max(0.);
        let cover = rect(cx - side / 2., y, side, side);
        // 对齐 NowPlayingPageView LeftColumnHost MaxWidth="390" 与左右 18 DIP 留白。
        let span = left.clamp(228., 390.) - 36.;
        let x = cx - span / 2.;
        let right = cx + span / 2.;
        let top = cover.bottom + 26.;
        let transport_y = top + 147.;
        let transport_step = (span * 0.27).min(75.);
        let transport_edge = (span * 0.5 - 18.).min(130.);
        let volume_bar = rect(x + 24., top + 189., (span - 48.).max(20.), 22.);
        let lx = (w - body) * 0.5 + left + 76.;
        let end_x = (w + body) * 0.5;
        let origin = 52. + (h - 130.) * 0.38;
        let viewport = rect(
            lx - 12.,
            52.,
            (end_x - lx + 12.).max(1.),
            (h - 130.).max(1.),
        );
        Self {
            cx,
            side,
            cover,
            span,
            x,
            right,
            top,
            transport_y,
            transport_step,
            transport_edge,
            volume_bar,
            lx,
            end_x,
            origin,
            viewport,
        }
    }

    pub fn quality_badge(&self, width: f32) -> Rect {
        rect(self.cx - width * 0.5, self.top + 85., width, 21.)
    }

    /// 音质浮层宽 228 DIP，紧贴舞台音质胶囊正下方 6 DIP，并自动夹紧在视口内。
    pub fn quality_popover(w: f32, h: f32, option_count: usize) -> Rect {
        let layout = Self::compute(w, h);
        let popover_w = 228.;
        let rows = option_count.clamp(1, 10) as f32;
        let popover_h = (38. + rows * 31.).min((h - 32.).max(72.));
        let badge_bottom = layout.top + 85. + 21.;
        let left = (layout.cx - popover_w * 0.5).clamp(16., (w - popover_w - 16.).max(16.));
        let top = (badge_bottom + 6.).min((h - popover_h - 14.).max(16.));
        rect(left, top, popover_w, popover_h)
    }

    /// 估算总时长右对齐区域，避免两位分钟数溢出右缘。
    pub fn duration_rect(&self, label: &str) -> Rect {
        let width = (label.len() as f32 * 6.8 + 4.).max(28.);
        rect(self.right - width, self.top + 85., width, 22.)
    }

    /// 右栏完整内容区域，与 WPF NowPlayingPageView Grid.Column="2" 及底栏下缘齐平。
    pub fn right_column(&self, h: f32) -> Rect {
        let left = self.lx - 12.;
        rect(left, 52., (self.end_x - left).max(1.), (h - 86.).max(1.))
    }
}
