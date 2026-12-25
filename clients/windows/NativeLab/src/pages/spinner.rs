// 统一环形加载动画与紧凑行内加载提示，对齐正式端 CodaLoadingIndicator 视觉规范。
use crate::{
    paint::{rect, rgba, Font::*, Paint, Rect},
    view::ink,
};
use std::f32::consts::TAU;
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::Vector2;

/// 按当前加载相位计算环形加载弧线的起止坐标，供绘制与单测复用。
pub(crate) fn spinner_arc_endpoints(
    cx: f32,
    cy: f32,
    radius: f32,
    phase: f32,
) -> (Vector2, Vector2) {
    let start = phase.rem_euclid(1.) * TAU - std::f32::consts::FRAC_PI_2;
    let end = start + TAU * 0.75;
    (
        Vector2 {
            X: cx + radius * start.cos(),
            Y: cy + radius * start.sin(),
        },
        Vector2 {
            X: cx + radius * end.cos(),
            Y: cy + radius * end.sin(),
        },
    )
}

impl Paint {
    /// 绘制全站统一的 270° 旋转细环，复用页面动画相位，零额外后台线程开销。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spinner(
        &self,
        cx: f32,
        cy: f32,
        diameter: f32,
        stroke: f32,
        phase: f32,
        light: bool,
        alpha: f32,
    ) -> Result<()> {
        let radius = (diameter - stroke).max(2.) * 0.5;
        let track_col = if light { 0x000000 } else { 0xffffff };
        let track_a = if light { 10. / 255. } else { 20. / 255. } * alpha;
        let arc_col = if light { 0x1a1b1f } else { 0xffffff };
        let arc_a = (158. / 255.) * alpha;
        let (start, end) = spinner_arc_endpoints(cx, cy, radius, phase);
        unsafe {
            let factory = self.dc.GetFactory()?;
            let track = self
                .dc
                .CreateSolidColorBrush(&rgba(track_col, track_a), None)?;
            self.dc.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: radius,
                    radiusY: radius,
                },
                &track,
                stroke,
                None,
            );
            let path = factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: end,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_LARGE,
            });
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            let style = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    startCap: D2D1_CAP_STYLE_ROUND,
                    endCap: D2D1_CAP_STYLE_ROUND,
                    ..Default::default()
                },
                None,
            )?;
            let brush = self.dc.CreateSolidColorBrush(&rgba(arc_col, arc_a), None)?;
            self.dc.DrawGeometry(&path, &brush, stroke, Some(&style));
        }
        Ok(())
    }

    /// 紧凑行内环形加载条（流式补全、增量分页页脚与翻转卡内加载）。
    pub(crate) fn loading_compact(
        &self,
        m: &crate::model::Model,
        area: Rect,
        text: &str,
        centered: bool,
        alpha: f32,
    ) -> Result<()> {
        let c = ink(m);
        let text_w =
            (text.chars().count() as f32 * 12.2).min((area.right - area.left - 24.).max(20.));
        let total = 15. + 8. + text_w;
        let x = if centered {
            (area.left + area.right - total) * 0.5
        } else {
            area.left
        };
        let cy = (area.top + area.bottom) * 0.5;
        self.spinner(x + 7.5, cy, 15., 1.8, m.loading, m.light, alpha)?;
        self.text(
            text,
            rect(
                x + 23.,
                area.top,
                (area.right - x - 23.).max(1.),
                area.bottom - area.top,
            ),
            12.,
            Text,
            c,
            0.62 * alpha,
        )
    }

    /// 标准居中环形加载提示（专辑墙首屏、搜索首屏、封面流与详情首屏）。
    pub(crate) fn loading_full(
        &self,
        m: &crate::model::Model,
        area: Rect,
        text: &str,
        sub: &str,
    ) -> Result<()> {
        let c = ink(m);
        let cx = (area.left + area.right) * 0.5;
        let has_sub = !sub.is_empty();
        let block_h = if has_sub { 76. } else { 54. };
        let top = (area.top + area.bottom - block_h) * 0.5;
        self.spinner(cx, top + 13., 26., 2.2, m.loading, m.light, 1.)?;
        self.text(
            text,
            rect(
                area.left + 12.,
                top + 34.,
                (area.right - area.left - 24.).max(1.),
                22.,
            ),
            14.,
            Center,
            c,
            0.94,
        )?;
        if has_sub {
            self.text(
                sub,
                rect(
                    area.left + 12.,
                    top + 58.,
                    (area.right - area.left - 24.).max(1.),
                    18.,
                ),
                12.,
                Center,
                c,
                0.58,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spinner_endpoints_keep_radius_and_three_quarter_sweep() {
        for phase in [0.0, 0.25, 0.5, 0.875, 1.25] {
            let (a, b) = spinner_arc_endpoints(100., 50., 12., phase);
            let da = (a.X - 100.).hypot(a.Y - 50.);
            let db = (b.X - 100.).hypot(b.Y - 50.);
            assert!((da - 12.).abs() < 0.001);
            assert!((db - 12.).abs() < 0.001);
            // 270° 弧的两端点夹角为 90°，弦长应为 sqrt(2) * r。
            let chord = (b.X - a.X).hypot(b.Y - a.Y);
            assert!((chord - 12. * std::f32::consts::SQRT_2).abs() < 0.01);
        }
    }
}
