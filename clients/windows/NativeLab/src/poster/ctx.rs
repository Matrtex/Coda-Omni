// Direct2D 海报艺术字渲染上下文、画刷工厂与 2D 仿射变换矩阵辅助。
use super::{
    fonts::PosterFontBank,
    geometry::{contours_to_d2d_geometry, Contour},
};
use crate::paint::{rgba, Rect};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug)]
pub struct WordmarkRenderPalette {
    pub primary_ink: u32,
    pub secondary_ink: u32,
    pub accent_color: u32,
    pub canvas_backdrop: u32,
    pub is_bright_backdrop: bool,
    pub accent_linked: bool,
}

pub struct RenderCtx<'a> {
    pub dc: &'a ID2D1DeviceContext,
    pub d2d_factory: &'a ID2D1Factory,
    pub fonts: &'a PosterFontBank,
}

impl<'a> RenderCtx<'a> {
    pub fn solid(&self, rgb: u32, alpha: f32) -> Result<ID2D1SolidColorBrush> {
        unsafe { self.dc.CreateSolidColorBrush(&rgba(rgb, alpha), None) }
    }

    pub fn linear_grad(
        &self,
        start: Vector2,
        end: Vector2,
        stops: &[(f32, u32, f32)],
    ) -> Result<ID2D1LinearGradientBrush> {
        let d2d_stops: Vec<D2D1_GRADIENT_STOP> = stops
            .iter()
            .map(|&(position, rgb, alpha)| D2D1_GRADIENT_STOP {
                position,
                color: rgba(rgb, alpha),
            })
            .collect();
        unsafe {
            let rt: &ID2D1RenderTarget = self.dc;
            let coll = rt.CreateGradientStopCollection(
                &d2d_stops,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            self.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: start,
                    endPoint: end,
                },
                None,
                &coll,
            )
        }
    }

    pub fn miter_stroke(&self) -> Result<ID2D1StrokeStyle> {
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_FLAT,
            endCap: D2D1_CAP_STYLE_FLAT,
            lineJoin: D2D1_LINE_JOIN_MITER,
            miterLimit: 6.0,
            ..Default::default()
        };
        unsafe { self.d2d_factory.CreateStrokeStyle(&props, None) }
    }

    pub fn round_stroke(&self) -> Result<ID2D1StrokeStyle> {
        let props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        unsafe { self.d2d_factory.CreateStrokeStyle(&props, None) }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_line(
        &self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        rgb: u32,
        a: f32,
        w: f32,
    ) -> Result<()> {
        let b = self.solid(rgb, a)?;
        unsafe {
            self.dc
                .DrawLine(Vector2 { X: x0, Y: y0 }, Vector2 { X: x1, Y: y1 }, &b, w, None);
        }
        Ok(())
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, rgb: u32, a: f32) -> Result<()> {
        let b = self.solid(rgb, a)?;
        unsafe {
            self.dc.FillEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: cx, Y: cy },
                    radiusX: r,
                    radiusY: r,
                },
                &b,
            );
        }
        Ok(())
    }

    pub fn fill_rect(&self, r: Rect, rgb: u32, a: f32) -> Result<()> {
        let b = self.solid(rgb, a)?;
        unsafe {
            self.dc.FillRectangle(&r, &b);
        }
        Ok(())
    }

    pub fn fill_polygon(&self, pts: &[[f32; 2]], rgb: u32, a: f32) -> Result<()> {
        let geo = contours_to_d2d_geometry(
            self.d2d_factory,
            &[Contour {
                points: pts.to_vec(),
                closed: true,
            }],
        )?;
        let b = self.solid(rgb, a)?;
        unsafe {
            self.dc.FillGeometry(&geo, &b, None);
        }
        Ok(())
    }

    pub fn with_transform<F>(&self, local: Matrix3x2, f: F) -> Result<()>
    where
        F: FnOnce() -> Result<()>,
    {
        let mut old = Matrix3x2::identity();
        unsafe {
            self.dc.GetTransform(&mut old);
            self.dc.SetTransform(&(local * old));
        }
        let res = f();
        unsafe {
            self.dc.SetTransform(&old);
        }
        res
    }
}

pub fn translate_matrix(dx: f32, dy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: 1.0,
        M22: 1.0,
        M31: dx,
        M32: dy,
        ..Default::default()
    }
}

pub fn scale_matrix(sx: f32, sy: f32) -> Matrix3x2 {
    Matrix3x2 {
        M11: sx,
        M22: sy,
        ..Default::default()
    }
}

pub fn rotate_matrix(rad: f32) -> Matrix3x2 {
    let (s, c) = rad.sin_cos();
    Matrix3x2 {
        M11: c,
        M12: s,
        M21: -s,
        M22: c,
        ..Default::default()
    }
}
