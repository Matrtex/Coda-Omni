// 播放大屏方案 B3 共享几何布局：上栏放大封面与宽裕歌词区，底缘零背景统一进度与三栏锚点。
use crate::paint::{rect, Rect};

#[derive(Clone, Copy, Debug)]
pub struct StageLayout {
    pub body_left: f32,
    pub body_right: f32,
    pub side: f32,
    pub cover: Rect,
    pub span: f32,
    pub x: f32,
    pub right: f32,
    pub top: f32,
    pub lx: f32,
    pub end_x: f32,
    pub origin: f32,
    pub viewport: Rect,
    pub lyric_scale: f32,
    pub bottom_top: f32,
    pub progress_y: f32,
    pub time_left: Rect,
    pub progress_bar: Rect,
    pub controls_y: f32,
    pub transport_cx: f32,
    pub transport_step: f32,
    pub volume_trigger: Rect,
    pub tools_trigger: Rect,
}

impl StageLayout {
    pub fn compute(w: f32, h: f32) -> Self {
        // 标准窗口保持 1160 DIP 紧凑版心；宽屏/全屏（>1320 DIP）平滑扩展至最多 1680 DIP，避免底控过窄。
        let wide_extra = (w - 1320.).max(0.);
        let max_body = (1160. + wide_extra * 0.58).min(1680.);
        let body = (w - 136.).clamp(340., max_body);
        let body_left = (w - body) * 0.5;
        let body_right = body_left + body;

        // 底部零背景统一控制区：进度行 (h-86..h-64) + 三栏裸控行 (h-56..h-20)。
        let bottom_top = (h - 98.).max(140.);
        let progress_y = h - 86.;
        let time_w = 42.;
        let time_left = rect(body_left, progress_y, time_w, 22.);
        let progress_bar = rect(
            body_left + time_w + 8.,
            progress_y,
            (body - (time_w + 8.) * 2.).max(40.),
            22.,
        );
        let controls_y = h - 38.;
        let transport_cx = w * 0.5;
        let transport_step = (body * 0.056).clamp(46., 76.);
        let tools_trigger = rect(body_right - 36., controls_y - 18., 36., 36.);
        let volume_trigger = rect(body_right - 82., controls_y - 18., 36., 36.);

        // 上半舞台：标准窗口（<=1440 DIP）保持原样；超宽全屏同步放大歌词字号并收拢上栏视觉版心，
        // 使 [封面 + 栏距 + 歌词] 围绕画幅中轴对称平衡，避免右侧大面积空白。
        let avail_h = (bottom_top - 52.).max(140.);
        let ultra = ((w - 1440.) / 480.).clamp(0., 1.);
        let lyric_scale = 1.0 + 0.18 * ultra;
        let base_gap = (body * 0.056).clamp(40., 92.);
        let left_col = (body - base_gap) * 0.42;
        let max_side = (408. + wide_extra * 0.19).min(540.);
        let side = left_col
            .min(max_side)
            .min((avail_h - 76.).max(100.))
            .max(100.);
        let stage_w = if ultra > 0. {
            (body - ultra * 184.).max(1160.).min(body)
        } else {
            body
        };
        let stage_left = (w - stage_w) * 0.5;
        let stage_right = stage_left + stage_w;
        let gap = if ultra > 0. {
            (stage_w * 0.056).clamp(40., 76.)
        } else {
            base_gap
        };
        let meta_block_h = 54.;
        let cover_y = 52. + ((avail_h - side - 18. - meta_block_h) * 0.44).max(0.);
        let cover = rect(stage_left, cover_y, side, side);
        let x = cover.left;
        let right = cover.right;
        let span = side;
        let top = cover.bottom + 18.;

        let lx = stage_left + side + gap;
        let end_x = stage_right;
        let origin = 52. + avail_h * 0.42;
        let viewport = rect(lx - 12., 52., (end_x - lx + 12.).max(1.), avail_h.max(1.));

        Self {
            body_left,
            body_right,
            side,
            cover,
            span,
            x,
            right,
            top,
            lx,
            end_x,
            origin,
            viewport,
            lyric_scale,
            bottom_top,
            progress_y,
            time_left,
            progress_bar,
            controls_y,
            transport_cx,
            transport_step,
            volume_trigger,
            tools_trigger,
        }
    }

    /// 底部左侧音源/音质裸文字触发区，宽度自动受限于中央播控左缘，避免小窗挤压重叠。
    pub fn quality_trigger(&self, width: f32) -> Rect {
        let max_w = (self.transport_cx - self.transport_step - 32. - self.body_left).max(72.);
        let w = width.clamp(72., max_w);
        rect(self.body_left - 4., self.controls_y - 18., w, 36.)
    }

    /// 音质水珠浮层：宽 224 DIP，向上锚定在进度条时间戳上方 10 DIP；空间允许时让开封面底缘与曲名区。
    pub fn quality_popover(w: f32, h: f32, option_count: usize) -> Rect {
        let layout = Self::compute(w, h);
        let popover_w = 224.;
        let rows = option_count.clamp(1, 8) as f32;
        let anchor_bottom = layout.progress_y - 10.;
        let meta_bottom = layout.top + 54.;
        let clear_h = anchor_bottom - (meta_bottom + 8.);
        let max_h = if clear_h >= 136. {
            clear_h
        } else {
            (anchor_bottom - 16.).max(92.)
        };
        let popover_h = (46. + rows * 31.).min(max_h).max(92.);
        let left = layout.body_left.clamp(16., (w - popover_w - 16.).max(16.));
        let top = (anchor_bottom - popover_h).max(16.);
        rect(left, top, popover_w, popover_h)
    }

    /// 音量水珠浮层：52×152 垂直液柱胶囊，居中锚定在右侧音量图标正上方 12 DIP。
    pub fn volume_droplet(&self, w: f32, _h: f32) -> Rect {
        let pw = 52.;
        let ph = 152.;
        let vcx = (self.volume_trigger.left + self.volume_trigger.right) * 0.5;
        let left = (vcx - pw * 0.5).clamp(16., (w - pw - 16.).max(16.));
        let top = (self.volume_trigger.top - 12. - ph).max(16.);
        rect(left, top, pw, ph)
    }

    /// 聚合工具水珠浮层：288×132 双层胶囊，右对齐锚定在右侧「⋯」图标正上方 12 DIP。
    pub fn tools_droplet(&self, w: f32, _h: f32) -> Rect {
        let pw = 288.;
        let ph = 132.;
        let left = (self.tools_trigger.right - pw).clamp(16., (w - pw - 16.).max(16.));
        let top = (self.tools_trigger.top - 12. - ph).max(16.);
        rect(left, top, pw, ph)
    }

    /// 估算总时长右对齐区域，避免两位分钟数溢出右缘。
    pub fn duration_rect(&self, label: &str) -> Rect {
        let width = (label.len() as f32 * 6.8 + 4.).max(28.);
        rect(self.body_right - width, self.progress_y, width, 22.)
    }

    /// 右栏完整内容区域，底部干净止步于零背景进度条上方，确保内联队列/评论零重叠。
    pub fn right_column(&self, _h: f32) -> Rect {
        let left = self.lx - 12.;
        rect(
            left,
            52.,
            (self.end_x - left).max(1.),
            (self.bottom_top - 52.).max(1.),
        )
    }
}
