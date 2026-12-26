// 将悬浮栏歌曲信息单独录入绘制列表，沿用原版磨砂半径、缩放与水平羽化。
use crate::paint::{rgba, transform, Paint, Rect};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::Vector2;

impl Paint {
    pub fn frost_info(
        &self,
        r: Rect,
        light: bool,
        k: f32,
        draw: impl FnOnce() -> Result<()>,
    ) -> Result<()> {
        if k <= 0.001 {
            return draw();
        }
        let dc = &self.dc;
        unsafe {
            let commands = dc.CreateCommandList()?;
            let target = dc.GetTarget()?;
            dc.SetTarget(&commands);
            let captured = draw();
            dc.SetTarget(&target);
            commands.Close()?;
            captured?;
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            blur.SetInput(0, &commands, true);
            let sigma = 11. * k / 3.;
            blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &sigma.to_ne_bytes(),
            )?;
            let opacity = dc.CreateEffect(&CLSID_D2D1Opacity)?;
            opacity.SetInput(0, &blur.GetOutput()?, true);
            opacity.SetValue(
                D2D1_OPACITY_PROP_OPACITY.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(1. - 0.44 * k).to_ne_bytes(),
            )?;
            let softened = opacity.GetOutput()?;
            let mut old = Default::default();
            dc.GetTransform(&mut old);
            let cx = (r.left + r.right) / 2.;
            let cy = (r.top + r.bottom) / 2.;
            let shrink = 0.035 * k;
            dc.SetTransform(&(transform(1. - shrink, cx * shrink, cy * shrink - 3. * k) * old));
            let source = Rect {
                left: r.left - 8.,
                top: r.top - 3.,
                right: r.right + 8.,
                bottom: r.bottom + 2.,
            };
            dc.DrawImage(
                &softened,
                Some(&Vector2 {
                    X: source.left,
                    Y: source.top,
                }),
                Some(&source),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            dc.SetTransform(&old);
            let (ink, alpha) = if light {
                (0xf7f9fc, 52.)
            } else {
                (0x0a0c12, 34.)
            };
            let gradient = [(0., 0.), (0.16, 1.), (0.84, 1.), (1., 0.)].map(|(position, v)| {
                D2D1_GRADIENT_STOP {
                    position,
                    color: rgba(ink, alpha / 255. * v * k),
                }
            });
            let rt: &ID2D1RenderTarget = dc;
            let stops =
                rt.CreateGradientStopCollection(&gradient, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let veil = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: source.left,
                        Y: cy,
                    },
                    endPoint: Vector2 {
                        X: source.right,
                        Y: cy,
                    },
                },
                None,
                &stops,
            )?;
            dc.FillRectangle(&source, &veil);
        }
        Ok(())
    }
}
