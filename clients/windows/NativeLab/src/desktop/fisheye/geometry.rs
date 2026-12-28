// 左侧鱼眼圆柱透视几何变换、切行弹性过冲弹簧物理与静息态收敛控制。

use windows::Win32::Foundation::{POINT, RECT, SIZE};
use windows_numerics::Matrix3x2;

/// 左侧鱼眼悬浮窗默认尺寸（DIP）。
pub const FISHEYE_WIDTH: f32 = 380.0;
pub const FISHEYE_HEIGHT: f32 = 276.0;
pub const LEFT_MARGIN: f32 = 24.0;
pub const TOOLBAR_HEIGHT: f32 = 36.0;
pub const CENTER_Y: f32 = 156.0;

/// 当前行稳态略放大（参考大屏突出当前行的视觉层次），切行瞬时弹性过冲后回落至此。
pub const ACTIVE_REST_SCALE: f32 = 1.06;
pub const VISIBLE_DISTANCE: f32 = 2.75;

const CYLINDER_ANGLE_STEP: f32 = 0.40;
const CYLINDER_RADIUS_Y: f32 = 122.0;
const MAX_TILT_DEG: f32 = 14.5;
const SPRING_POS_EPS: f32 = 0.0005;
const SPRING_VEL_EPS: f32 = 0.002;

/// 单行歌词在鱼眼圆柱透视中的二维仿射与透明度参数。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowTransform {
    pub dx: f32,
    pub dy: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    /// 旋转弧度：中心以上为负（向右上轻翘），中心为 0，中心以下为正（向右下轻倾）。
    pub tilt_rad: f32,
    pub opacity: f32,
    pub visible: bool,
}

/// 计算距离视觉中心 `distance` 行的圆柱鱼眼变换（零额外 GPU pass，单矩阵直绘）。
pub fn row_transform(distance: f32, is_active: bool, pop_scale: f32) -> RowTransform {
    let dist = distance.abs();
    if !distance.is_finite() || dist >= VISIBLE_DISTANCE {
        return RowTransform {
            dx: 0.0,
            dy: 0.0,
            scale_x: 0.6,
            scale_y: 0.6,
            tilt_rad: 0.0,
            opacity: 0.0,
            visible: false,
        };
    }

    let theta = (distance * CYLINDER_ANGLE_STEP).clamp(-1.35, 1.35);
    let cos_t = theta.cos();
    let dy = CYLINDER_RADIUS_Y * theta.sin();

    // 凸面鱼眼弧度：中心行略微向前凸出，上下远行随圆柱弧面微收。
    let pop_boost = if is_active {
        ((pop_scale - 1.0).max(0.0) * 32.0).min(5.0)
    } else {
        0.0
    };
    let dx = 10.0 * (cos_t - 0.70) + pop_boost;

    // 随距离递增的柔和透视倾角，中心行严格水平。
    let tilt_deg = (distance.signum() * dist.powf(1.12) * 5.6).clamp(-MAX_TILT_DEG, MAX_TILT_DEG);
    let tilt_rad = tilt_deg.to_radians();

    // 当前行由弹性缩放主导；邻近行随距离平缓缩小并伴随轻微圆柱纵向透视压缩。
    let base_scale = (1.0 / (1.0 + 0.16 * dist.powf(1.15))).clamp(0.62, 1.0);
    let active_weight = (1.0 - dist).clamp(0.0, 1.0);
    let pop_factor = if is_active {
        pop_scale.clamp(0.85, 1.25)
    } else {
        1.0 + (ACTIVE_REST_SCALE - 1.0) * active_weight * active_weight * 0.35
    };
    let scale_x = base_scale * pop_factor;
    let scale_y = scale_x * (0.86 + 0.14 * cos_t);

    // 中心行完全清晰，上下行指数淡出并在视口边缘平滑归零。
    let base_alpha = (-0.54 * dist * dist.max(0.0001).powf(0.25)).exp();
    let edge = ((VISIBLE_DISTANCE - dist) / 0.75).clamp(0.0, 1.0);
    let smooth_edge = edge * edge * (3.0 - 2.0 * edge);
    let opacity = if dist < 0.001 {
        1.0
    } else {
        (base_alpha * smooth_edge).clamp(0.0, 1.0)
    };

    RowTransform {
        dx,
        dy,
        scale_x,
        scale_y,
        tilt_rad,
        opacity,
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
    /// 切行滚动弹簧：轻微弹性过冲后稳落目标行。
    pub fn scroll(initial: f32) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            omega: 15.5,
            zeta: 0.78,
        }
    }

    /// 当前行切行弹出放大弹簧：欠阻尼（zeta=0.58）营造“略微弹出来再落稳”的手感。
    pub fn pop() -> Self {
        Self {
            value: ACTIVE_REST_SCALE,
            velocity: 0.0,
            target: ACTIVE_REST_SCALE,
            omega: 20.0,
            zeta: 0.58,
        }
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// 切行瞬间触发弹性弹出脉冲：从略收紧态上冲至 ~1.12x 后回弹稳落至 1.06x。
    pub fn trigger_pop(&mut self) {
        self.value = 0.94;
        self.velocity = 3.2;
        self.target = ACTIVE_REST_SCALE;
    }

    pub fn moving(&self) -> bool {
        (self.value - self.target).abs() >= SPRING_POS_EPS || self.velocity.abs() >= SPRING_VEL_EPS
    }

    /// 推进弹簧状态（内部子步保证高帧率与低帧率数值一致），返回是否仍在运动。
    pub fn step(&mut self, dt: f32) -> bool {
        if !self.moving() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let dt = dt.clamp(0.001, 0.05);
        let sub_steps = ((dt / 0.008).ceil() as u32).clamp(1, 8);
        let h = dt / sub_steps as f32;
        let k = self.omega * self.omega;
        let c = 2.0 * self.zeta * self.omega;
        for _ in 0..sub_steps {
            let accel = -k * (self.value - self.target) - c * self.velocity;
            self.velocity += accel * h;
            self.value += self.velocity * h;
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

/// 根据当前屏幕工作区与 DPI 计算左侧鱼眼窗口尺寸（DIP 与像素）。
pub fn window_dimensions(work: RECT, dpi: u32) -> (f32, f32, SIZE) {
    let scale = dpi.max(96) as f32 / 96.0;
    let work_w = (work.right - work.left) as f32 / scale;
    let work_h = (work.bottom - work.top) as f32 / scale;
    let width = FISHEYE_WIDTH.min((work_w - 24.0).max(240.0));
    let height = FISHEYE_HEIGHT.min((work_h - 24.0).max(200.0));
    let size = SIZE {
        cx: (width * scale).ceil() as i32,
        cy: (height * scale).ceil() as i32,
    };
    (width, height, size)
}

/// 左侧鱼眼模式默认落位：贴近工作区左侧、垂直偏中上方。
pub fn default_fisheye_anchor(work: RECT, dpi: u32, size: SIZE) -> POINT {
    let scale = dpi.max(96) as f32 / 96.0;
    let left_pad = (28.0 * scale).round() as i32;
    let x = work.left + left_pad + size.cx / 2;
    let work_h = (work.bottom - work.top).max(size.cy);
    let y = work.top + ((work_h - size.cy) as f32 * 0.42).round() as i32;
    POINT {
        x: x.clamp(work.left, work.right),
        y: y.clamp(work.top, work.bottom),
    }
}
