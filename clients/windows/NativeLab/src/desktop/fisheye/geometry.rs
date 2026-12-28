// 左侧鱼眼圆柱透视几何变换、窗口尺寸缩放度量、切行弹性过冲弹簧物理与静息收敛控制。

use crate::desktop::layout::{EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP};
use crate::shell::normalize_desktop_font_scale;
use windows::Win32::Foundation::{POINT, RECT, SIZE};
use windows_numerics::Matrix3x2;

/// 左侧鱼眼悬浮窗参考基准及最小/最大尺寸（DIP）。
pub const FISHEYE_WIDTH: f32 = 380.0;
pub const MIN_FISHEYE_WIDTH: f32 = 260.0;
pub const MAX_FISHEYE_WIDTH: f32 = 960.0;
pub const MIN_FISHEYE_HEIGHT: f32 = 190.0;
pub const MAX_FISHEYE_HEIGHT: f32 = 2400.0;
pub const LEFT_MARGIN: f32 = 20.0;
pub const TOOLBAR_HEIGHT: f32 = 40.0;

/// 当前行稳态略放大（参考大屏突出当前行的视觉层次），切行瞬时弹性过冲后回落至此。
pub const ACTIVE_REST_SCALE: f32 = 1.06;
pub const MIN_VISIBLE_HALF_ROWS: usize = 2;
pub const MAX_VISIBLE_HALF_ROWS: usize = 5;
const EDGE_FADE_MARGIN: f32 = 0.65;
const MAX_EDGE_ARC: f32 = 1.04;
#[cfg(test)]
pub const VISIBLE_DISTANCE: f32 = MIN_VISIBLE_HALF_ROWS as f32 + EDGE_FADE_MARGIN;

#[cfg(test)]
const CYLINDER_RADIUS_Y: f32 = 122.0;
const MAX_TILT_DEG: f32 = 14.5;
const SPRING_POS_EPS: f32 = 0.0005;
const SPRING_VEL_EPS: f32 = 0.002;

/// 根据窗口高度计算单侧可见行数（2~5，对应 5~11 行）：全高/大窗（>=700 DIP）展示 9~11 行，小窗自动缩回 5~7 行。
pub fn visible_half_rows_for_height(height: f32) -> usize {
    if height >= 900.0 {
        5
    } else if height >= 700.0 {
        4
    } else if height >= 430.0 {
        3
    } else {
        2
    }
}

/// 随窗口尺寸与用户字号档位自适应计算的左侧鱼眼布局度量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FisheyeMetrics {
    pub width: f32,
    pub height: f32,
    pub left_margin: f32,
    pub max_text_width: f32,
    pub center_y: f32,
    pub radius_y: f32,
    pub visible_half_rows: usize,
    pub visible_distance: f32,
    pub base_font: f32,
    pub min_font: f32,
    pub sub_font: f32,
    pub max_display_units: f32,
    pub font_scale: f32,
}

impl FisheyeMetrics {
    #[cfg(test)]
    pub fn visible_row_count(&self) -> usize {
        self.visible_half_rows * 2 + 1
    }

    pub fn compute(width: f32, height: f32, font_scale: f32) -> Self {
        let font_scale = normalize_desktop_font_scale(font_scale);
        let visible_half_rows =
            visible_half_rows_for_height(height).clamp(MIN_VISIBLE_HALF_ROWS, MAX_VISIBLE_HALF_ROWS);
        let half_f = visible_half_rows as f32;
        let visible_distance = half_f + EDGE_FADE_MARGIN;
        let usable_h = (height - TOOLBAR_HEIGHT - 12.0).max(120.0);
        let center_y = TOOLBAR_HEIGHT + 4.0 + usable_h * 0.5;
        let max_extent = (usable_h * 0.44).max(56.0);
        let sin_edge = MAX_EDGE_ARC.sin();
        let outer_ratio = (sin_edge - (MAX_EDGE_ARC * (half_f - 1.0) / half_f).sin()) / sin_edge;
        let center_ratio = (MAX_EDGE_ARC / half_f).sin() / sin_edge;
        // 按最窄行距与中心行距反推纵向字号上限，确保任意宽高比与字号档位下相邻行绝不重叠。
        let max_font_by_height = ((max_extent * outer_ratio) / 0.88)
            .min((max_extent * center_ratio) / 1.28)
            .max(12.0);

        // 字号主要由列宽主导并结合屏幕高度微调，全高窄列时保持饱满清晰且绝不超宽裁切。
        let width_scale = (width / FISHEYE_WIDTH).clamp(0.74, 1.80);
        let height_boost = (height / 640.0).clamp(0.82, 1.22);
        let box_scale = (width_scale * 0.78 + height_boost * 0.22).clamp(0.74, 1.78);
        let base_font = (27.5 * box_scale * font_scale)
            .clamp(16.0, 56.0)
            .min(max_font_by_height);
        let min_font = (19.0 * box_scale * font_scale)
            .clamp(12.0, 38.0)
            .min(base_font * 0.85);
        let sub_font = (13.0 * box_scale * font_scale)
            .clamp(10.0, 26.0)
            .min(base_font * 0.58);
        let left_margin = (LEFT_MARGIN * width_scale.clamp(0.85, 1.45)).round();
        let right_pad = (36.0 * box_scale.clamp(0.80, 1.30)).round();
        let max_text_width = (width - left_margin - right_pad).max(140.0);

        // 纵向滚动带半径随行数与字号自然延展，大窗撑开 9~11 行节奏感，小窗收紧至 5~7 行不拥挤。
        let min_extent = (base_font * 0.88 / outer_ratio).max(base_font * 1.28 / center_ratio);
        let ideal_extent = (base_font * half_f * 2.85).max(min_extent);
        let extent = ideal_extent.min(max_extent);
        let radius_y = (extent / sin_edge).max(60.0);
        let max_display_units = (max_text_width / (base_font * 0.67)).clamp(12.0, 22.0);
        Self {
            width,
            height,
            left_margin,
            max_text_width,
            center_y,
            radius_y,
            visible_half_rows,
            visible_distance,
            base_font,
            min_font,
            sub_font,
            max_display_units,
            font_scale,
        }
    }
}

/// 单行歌词在鱼眼圆柱透视中的二维仿射、透明度与外缘失焦柔化参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowTransform {
    pub dx: f32,
    pub dy: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    /// 旋转弧度：中心以上为负（向右上轻翘），中心为 0，中心以下为正（向右下轻倾）。
    pub tilt_rad: f32,
    pub opacity: f32,
    /// 距离中心越远越柔和的轻量失焦半径（DIP）：中心行严格 0.0，外缘逐级递增至约 2.0。
    pub blur: f32,
    pub visible: bool,
}

/// 计算距离中心 `distance` 行的轻量外缘失焦柔化半径（DIP）：中心行 0.0，|offset| >= 1 由近及远递增。
pub fn row_blur_dip(distance: f32, visible_half_rows: usize) -> f32 {
    if !distance.is_finite() {
        return 0.0;
    }
    let dist = distance.abs();
    if dist <= 0.65 {
        return 0.0;
    }
    let half_f = visible_half_rows.clamp(MIN_VISIBLE_HALF_ROWS, MAX_VISIBLE_HALF_ROWS) as f32;
    let ramp = ((dist - 0.65) / 0.35).clamp(0.0, 1.0);
    let edge_t = ((dist - 0.65) / (half_f - 0.65).max(1.0)).clamp(0.0, 1.0);
    (0.28 + 1.72 * edge_t.powf(1.15)) * ramp
}

/// 使用默认 5 行圆柱半径计算距离视觉中心 `distance` 行的鱼眼变换。
#[cfg(test)]
pub fn row_transform(distance: f32, is_active: bool, pop_scale: f32) -> RowTransform {
    row_transform_with_params(
        distance,
        is_active,
        pop_scale,
        CYLINDER_RADIUS_Y,
        MIN_VISIBLE_HALF_ROWS,
        27.5,
    )
}

/// 按当前窗口自适应度量计算距离视觉中心 `distance` 行的圆柱鱼眼变换（零额外 GPU pass，单矩阵直绘）。
pub fn row_transform_for_metrics(
    distance: f32,
    is_active: bool,
    pop_scale: f32,
    metrics: &FisheyeMetrics,
) -> RowTransform {
    row_transform_with_params(
        distance,
        is_active,
        pop_scale,
        metrics.radius_y,
        metrics.visible_half_rows,
        metrics.base_font,
    )
}

fn row_transform_with_params(
    distance: f32,
    is_active: bool,
    pop_scale: f32,
    radius_y: f32,
    visible_half_rows: usize,
    base_font: f32,
) -> RowTransform {
    let half_f = visible_half_rows.clamp(MIN_VISIBLE_HALF_ROWS, MAX_VISIBLE_HALF_ROWS) as f32;
    let visible_distance = half_f + EDGE_FADE_MARGIN;
    let dist = distance.abs();
    if !distance.is_finite() || dist >= visible_distance {
        return RowTransform {
            dx: 0.0,
            dy: 0.0,
            scale_x: 0.56,
            scale_y: 0.56,
            tilt_rad: 0.0,
            opacity: 0.0,
            blur: 2.0,
            visible: false,
        };
    }

    // 按当前动态单侧行数归一化距离 u，保证 5~11 行窗口两端均平滑过渡、绝不堆积重叠。
    let u = dist / half_f;
    let theta = (distance / half_f * MAX_EDGE_ARC).clamp(-1.32, 1.32);
    let cos_t = theta.cos();
    let dy = radius_y.max(40.0) * theta.sin();

    // 凸面鱼眼弧度：中心行略向前凸出，上下远行随圆柱弧面微收且绝不越出左侧边距。
    let arc_amp = (base_font * 0.42).clamp(9.0, 16.0);
    let pop_boost = if is_active {
        ((pop_scale - 1.0).max(0.0) * arc_amp * 2.4).min(7.0)
    } else {
        0.0
    };
    let dx = arc_amp * (cos_t - 0.56) + pop_boost;

    // 随归一化距离递增的柔和透视倾角，中心行严格水平。
    let tilt_deg =
        (distance.signum() * u.powf(1.12) * MAX_TILT_DEG).clamp(-MAX_TILT_DEG, MAX_TILT_DEG);
    let tilt_rad = tilt_deg.to_radians();

    // 当前行由弹性缩放主导；邻近行随距离平滑缩小并伴随轻微圆柱纵向透视压缩。
    let base_scale = (1.0 / (1.0 + 0.62 * u.powf(1.10))).clamp(0.56, 1.0);
    let active_weight = (1.0 - dist).clamp(0.0, 1.0);
    let pop_factor = if is_active {
        pop_scale.clamp(0.82, 1.26)
    } else {
        1.0 + (ACTIVE_REST_SCALE - 1.0) * active_weight * active_weight * 0.35
    };
    let scale_x = base_scale * pop_factor;
    let scale_y = scale_x * (0.86 + 0.14 * cos_t);

    // 中心行完全清晰，紧邻近行保持更高可读透明度下限，外缘沿滚动带平滑淡出归零。
    let base_alpha = (-1.38 * u.powf(1.22)).exp();
    let edge = ((visible_distance - dist) / 0.85).clamp(0.0, 1.0);
    let smooth_edge = edge * edge * (3.0 - 2.0 * edge);
    let opacity = if dist < 0.001 {
        1.0
    } else {
        (base_alpha * smooth_edge).clamp(0.0, 1.0)
    };
    let blur = if is_active && dist < 0.65 {
        0.0
    } else {
        row_blur_dip(distance, visible_half_rows)
    };

    RowTransform {
        dx,
        dy,
        scale_x,
        scale_y,
        tilt_rad,
        opacity,
        blur,
        visible: opacity > 0.005,
    }
}

/// 将局部坐标（原点在行左缘垂直中心）经缩放、旋转后平移到屏幕锚点。
pub fn row_matrix(anchor_x: f32, anchor_y: f32, xf: RowTransform) -> Matrix3x2 {
    let (sin_a, cos_a) = xf.tilt_rad.sin_cos();
    Matrix3x2 {
        M11: xf.scale_x * cos_a,
        M12: xf.scale_x * sin_a,
        M21: -xf.scale_y * sin_a,
        M22: xf.scale_y * cos_a,
        M31: anchor_x,
        M32: anchor_y,
    }
}

/// 二阶阻尼弹簧（支持欠阻尼轻微过冲弹性，并在收敛阈值内精确停稳以保证静息零重绘）。
#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    omega: f32,
    zeta: f32,
}

impl Spring {
    pub fn scroll(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            omega: 15.5,
            zeta: 0.78,
        }
    }

    pub fn pop() -> Self {
        Self {
            value: ACTIVE_REST_SCALE,
            velocity: 0.0,
            target: ACTIVE_REST_SCALE,
            omega: 15.0,
            zeta: 0.48,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        if target.is_finite() {
            self.target = target;
        }
    }

    pub fn snap(&mut self, value: f32) {
        if !value.is_finite() {
            return;
        }
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn trigger_pop(&mut self) {
        self.value = 0.88;
        self.velocity = 3.6;
        self.target = ACTIVE_REST_SCALE;
    }

    pub fn moving(&self) -> bool {
        if !self.value.is_finite() || !self.velocity.is_finite() || !self.target.is_finite() {
            return false;
        }
        (self.value - self.target).abs() >= SPRING_POS_EPS || self.velocity.abs() >= SPRING_VEL_EPS
    }

    pub fn step(&mut self, dt: f32) -> bool {
        if !self.target.is_finite() {
            self.target = if self.value.is_finite() { self.value } else { 0.0 };
        }
        if !self.value.is_finite() || !self.velocity.is_finite() {
            self.snap(self.target);
            return false;
        }
        if !self.moving() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = if dt.is_finite() {
            dt.clamp(0.001, 0.05)
        } else {
            0.016
        };
        let sub_steps = ((dt / 0.008).ceil() as u32).clamp(1, 8);
        let h = dt / sub_steps as f32;
        let k = self.omega * self.omega;
        let c = 2.0 * self.zeta * self.omega;
        for _ in 0..sub_steps {
            let accel = -k * (self.value - self.target) - c * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            if !self.value.is_finite() || !self.velocity.is_finite() {
                self.snap(self.target);
                return false;
            }
        }
        if !self.moving() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

pub fn quantize_scroll(scroll: f32) -> i32 {
    (scroll * 400.0).round() as i32
}

pub fn quantize_pop(pop: f32) -> u16 {
    (pop.clamp(0.5, 2.0) * 1000.0).round() as u16
}

/// 计算「贴左全高」沉浸尺寸（亦为首次打开左侧鱼眼模式的默认尺寸）：占满工作区完整高度，宽度紧凑适中不遮挡主区。
pub fn immersive_left_dimensions(work: RECT, dpi: u32) -> (f32, f32, SIZE) {
    let scale = dpi.max(96) as f32 / 96.0;
    let work_w = (work.right - work.left) as f32 / scale;
    let work_h = (work.bottom - work.top) as f32 / scale;
    let max_w = MAX_FISHEYE_WIDTH.min(work_w.max(240.0));
    let min_w = MIN_FISHEYE_WIDTH.min(max_w);
    // 宽度约占屏幕宽 24% 并收束在 320~420 DIP，紧凑贴左、不侵入屏幕主体工作区；高度 100% 占满工作区。
    let width = (work_w * 0.24).clamp(320.0_f32.min(max_w), 420.0_f32.min(max_w)).max(min_w).round();
    let height = work_h.clamp(MIN_FISHEYE_HEIGHT.min(work_h.max(190.0)), MAX_FISHEYE_HEIGHT);
    let size = SIZE {
        cx: (width * scale).ceil() as i32,
        cy: (work.bottom - work.top).max((height * scale).round() as i32),
    };
    (width, size.cy as f32 / scale, size)
}

/// 根据工作区、DPI 与用户持久化尺寸计算左侧鱼眼窗口的最终 DIP 与像素尺寸；未设置自定义尺寸时默认贴左占满屏幕高度。
pub fn resolve_fisheye_dimensions(
    work: RECT,
    dpi: u32,
    saved_size: Option<(u16, u16)>,
) -> (f32, f32, SIZE) {
    let Some((w, h)) = saved_size else {
        return immersive_left_dimensions(work, dpi);
    };
    let scale = dpi.max(96) as f32 / 96.0;
    let work_w = (work.right - work.left) as f32 / scale;
    let work_h = (work.bottom - work.top) as f32 / scale;
    let max_w = MAX_FISHEYE_WIDTH.min(work_w.max(240.0));
    let max_h = MAX_FISHEYE_HEIGHT.min(work_h.max(190.0));
    let min_w = MIN_FISHEYE_WIDTH.min(max_w);
    let min_h = MIN_FISHEYE_HEIGHT.min(max_h);
    let width = (w as f32).clamp(min_w, max_w).round();
    let height = (h as f32).clamp(min_h, max_h).round();
    let size = SIZE {
        cx: (width * scale).ceil() as i32,
        cy: (height * scale).ceil().min((work.bottom - work.top).max(1) as f32) as i32,
    };
    (width, height, size)
}

/// 左侧鱼眼零留白贴边钳制：允许窗口严格贴合屏幕最左、最顶与任务栏底边（0 像素间隙）。
pub fn clamp_fisheye(anchor: POINT, size: SIZE, work: RECT) -> POINT {
    let max_x = (work.right - size.cx).max(work.left);
    let max_y = (work.bottom - size.cy).max(work.top);
    POINT {
        x: anchor.x.saturating_sub(size.cx / 2).clamp(work.left, max_x),
        y: anchor.y.clamp(work.top, max_y),
    }
}

pub fn clamp_fisheye_anchor(anchor: POINT, size: SIZE, work: RECT) -> POINT {
    let min_x = work.left + size.cx / 2;
    let max_x = (work.right - size.cx / 2).max(min_x);
    let max_y = (work.bottom - size.cy).max(work.top);
    POINT {
        x: anchor.x.clamp(min_x, max_x),
        y: anchor.y.clamp(work.top, max_y),
    }
}

#[cfg(test)]
pub fn window_dimensions(work: RECT, dpi: u32) -> (f32, f32, SIZE) {
    immersive_left_dimensions(work, dpi)
}

/// 根据拖拽起始矩形、指针位移与命中边缘计算夹紧后的新像素矩形，保证对边不动、可贴合工作区边界且严格遵守最小/最大宽高。
pub fn compute_resized_rect(
    start_rect: RECT,
    start_pt: POINT,
    cur_pt: POINT,
    edge: u8,
    work: RECT,
    dpi: u32,
) -> RECT {
    let scale = dpi.max(96) as f32 / 96.0;
    let min_x = work.left;
    let max_x = work.right.max(min_x + 1);
    let min_y = work.top;
    let max_y = work.bottom.max(min_y + 1);
    let work_w = (max_x - min_x).max(1);
    let work_h = (max_y - min_y).max(1);
    let max_w = ((MAX_FISHEYE_WIDTH * scale).round() as i32).min(work_w);
    let max_h = ((MAX_FISHEYE_HEIGHT * scale).round() as i32).min(work_h);
    let min_w = ((MIN_FISHEYE_WIDTH * scale).round() as i32).min(max_w);
    let min_h = ((MIN_FISHEYE_HEIGHT * scale).round() as i32).min(max_h);

    let dx = cur_pt.x - start_pt.x;
    let dy = cur_pt.y - start_pt.y;
    let mut r = start_rect;
    if edge & EDGE_LEFT != 0 {
        let lo = (r.right - max_w).max(min_x);
        let hi = (r.right - min_w).max(lo);
        r.left = (start_rect.left + dx).clamp(lo, hi);
    } else if edge & EDGE_RIGHT != 0 {
        let lo = r.left + min_w;
        let hi = (r.left + max_w).min(max_x).max(lo);
        r.right = (start_rect.right + dx).clamp(lo, hi);
    }
    if edge & EDGE_TOP != 0 {
        let lo = (r.bottom - max_h).max(min_y);
        let hi = (r.bottom - min_h).max(lo);
        r.top = (start_rect.top + dy).clamp(lo, hi);
    } else if edge & EDGE_BOTTOM != 0 {
        let lo = r.top + min_h;
        let hi = (r.top + max_h).min(max_y).max(lo);
        r.bottom = (start_rect.bottom + dy).clamp(lo, hi);
    }
    r
}

pub fn dip_size_from_rect(r: RECT, dpi: u32) -> (u16, u16) {
    let scale = 96.0 / dpi.max(96) as f32;
    let w = ((r.right - r.left).max(1) as f32 * scale)
        .round()
        .clamp(MIN_FISHEYE_WIDTH, MAX_FISHEYE_WIDTH) as u16;
    let h = ((r.bottom - r.top).max(1) as f32 * scale)
        .round()
        .clamp(MIN_FISHEYE_HEIGHT, MAX_FISHEYE_HEIGHT) as u16;
    (w, h)
}

/// 左侧鱼眼模式默认落位：严格贴合当前显示器工作区最左侧边缘与顶部（占满完整高度）。
pub fn default_fisheye_anchor(work: RECT, _dpi: u32, size: SIZE) -> POINT {
    let x = work.left + size.cx / 2;
    let work_h = (work.bottom - work.top).max(size.cy);
    let y = work.top + ((work_h - size.cy) / 2).max(0);
    POINT {
        x: x.clamp(work.left, work.right),
        y: y.clamp(work.top, work.bottom),
    }
}
