// 单通道 D3D11 着色器将内容画布按正式版 24 DIP 连续圆角、解析高斯外阴影与暗色亚像素描边合成到透明交换链。
use super::effects::{Effect, Effects, Pass};
use crate::window_rect::FrameLayout;
use windows::{
    core::{Error, Result},
    Win32::Graphics::Direct3D11::*,
};

pub const SHADOW_PLATE_INSET: f32 = 2.5;
pub const SHADOW_PLATE_ALPHA: f32 = 22.0 / 255.0;
pub const SHADOW_BLUR_RADIUS: f32 = 26.0;
pub const SHADOW_DEPTH: f32 = 6.0;
// WPF DropShadowEffect 默认 Direction=315°，向右下各偏移 depth / sqrt(2)。
pub const SHADOW_OFFSET: f32 = SHADOW_DEPTH * std::f32::consts::FRAC_1_SQRT_2;
pub const SHADOW_OPACITY_LIGHT: f32 = 0.22;
pub const SHADOW_OPACITY_DARK: f32 = 0.38;
pub const STROKE_WIDTH: f32 = 0.75;
pub const DARK_EDGE_STOPS: [(f32, f32); 3] =
    [(0.0, 18.0 / 255.0), (0.5, 7.0 / 255.0), (1.0, 11.0 / 255.0)];

pub(super) struct Chrome {
    swap_back: ID3D11Texture2D,
    present_rtv: ID3D11RenderTargetView,
    layout: FrameLayout,
}

impl Chrome {
    pub fn new(
        device: &ID3D11Device,
        swap_back: ID3D11Texture2D,
        layout: FrameLayout,
    ) -> Result<Self> {
        unsafe {
            let mut present_rtv = None;
            device.CreateRenderTargetView(&swap_back, None, Some(&mut present_rtv))?;
            Ok(Self {
                swap_back,
                present_rtv: present_rtv.ok_or_else(Error::empty)?,
                layout,
            })
        }
    }

    pub fn swap_back(&self) -> &ID3D11Texture2D {
        &self.swap_back
    }

    pub fn composite(
        &self,
        commands: &ID3D11DeviceContext,
        effects: &Effects,
        canvas_srv: &ID3D11ShaderResourceView,
        light: bool,
    ) -> Result<()> {
        let shadow_opacity = SHADOW_PLATE_ALPHA
            * if light {
                SHADOW_OPACITY_LIGHT
            } else {
                SHADOW_OPACITY_DARK
            };
        let effect = Effect {
            extent: [
                self.layout.content_w_px as f32,
                self.layout.content_h_px as f32,
            ],
            dip_per_pixel: 96.0 / self.layout.dpi as f32,
            light: u8::from(light) as f32,
            center: [
                self.layout.inset_dip + self.layout.content_w_dip * 0.5,
                self.layout.inset_dip + self.layout.content_h_dip * 0.5,
            ],
            half_size: [
                self.layout.content_w_dip * 0.5,
                self.layout.content_h_dip * 0.5,
            ],
            radius: self.layout.radius_dip,
            fade: shadow_opacity,
            backdrop_origin: [self.layout.inset_px as f32, self.layout.inset_px as f32],
            phase: [
                STROKE_WIDTH,
                DARK_EDGE_STOPS[0].1,
                DARK_EDGE_STOPS[1].1,
                DARK_EDGE_STOPS[2].1,
            ],
            orb_rect: [
                SHADOW_OFFSET,
                SHADOW_OFFSET,
                SHADOW_PLATE_INSET,
                SHADOW_BLUR_RADIUS / 3.0,
            ],
            ..Default::default()
        };
        let viewport = D3D11_VIEWPORT {
            Width: self.layout.total_w_px as f32,
            Height: self.layout.total_h_px as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        effects.draw(
            commands,
            &self.present_rtv,
            Some(canvas_srv),
            Pass::Chrome,
            viewport,
            &effect,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_rect;

    #[test]
    fn chrome_recipe_matches_official_wpf_sources() {
        let main_xaml = include_str!("../../../CodaOmni.Windows/Views/MainWindow.xaml");
        let main_cs = include_str!("../../../CodaOmni.Windows/Views/MainWindow.xaml.cs");
        let dark_xaml = include_str!("../../../CodaOmni.Windows/Styles/CodaTheme.xaml");
        let light_xaml = include_str!("../../../CodaOmni.Windows/Styles/CodaThemeLight.xaml");
        let dwm_cs = include_str!("../../../CodaOmni.Windows/Services/Platform/DwmGlassHelper.cs");
        let grain_cs =
            include_str!("../../../CodaOmni.Windows/Services/Platform/FilmGrainHelper.cs");

        assert!(main_xaml.contains("WindowShadowHost\" Margin=\"10\""));
        assert_eq!(window_rect::SHADOW_MARGIN, 10.0);
        assert!(main_xaml.contains("WindowShadowBackdrop\""));
        assert!(main_xaml.contains("Margin=\"2.5\""));
        assert_eq!(SHADOW_PLATE_INSET, 2.5);
        assert!(main_xaml.contains("Background=\"#16000000\""));
        assert!((SHADOW_PLATE_ALPHA - 22.0 / 255.0).abs() < 1e-6);
        assert!(main_xaml.contains("BlurRadius=\"26\" ShadowDepth=\"6\""));
        assert_eq!(SHADOW_BLUR_RADIUS, 26.0);
        assert_eq!(SHADOW_DEPTH, 6.0);
        assert!(main_cs.contains("private const double OuterCornerRadius = 24.0;"));
        assert_eq!(window_rect::CORNER_RADIUS, 24.0);
        assert!(main_cs.contains("WindowOuterDropShadow.Opacity = light ? 0.22 : 0.38;"));
        assert_eq!(SHADOW_OPACITY_LIGHT, 0.22);
        assert_eq!(SHADOW_OPACITY_DARK, 0.38);
        assert!(main_xaml.contains("BorderThickness=\"0.75\""));
        assert_eq!(STROKE_WIDTH, 0.75);

        assert!(dark_xaml.contains("x:Key=\"AppBgBrush\" Color=\"#0B0B0D\""));
        assert!(dark_xaml.contains("x:Key=\"SidebarBgBrush\" Color=\"#111114\""));
        assert!(dark_xaml.contains("x:Key=\"WindowFrameEdgeBrush\""));
        assert!(dark_xaml.contains("Color=\"#12FFFFFF\" Offset=\"0.0\""));
        assert!(dark_xaml.contains("Color=\"#07FFFFFF\" Offset=\"0.5\""));
        assert!(dark_xaml.contains("Color=\"#0BFFFFFF\" Offset=\"1.0\""));

        assert!(light_xaml.contains("x:Key=\"AppBgBrush\" Color=\"#FAFAFB\""));
        assert!(light_xaml.contains("x:Key=\"SidebarBgBrush\" Color=\"#F3F3F5\""));
        assert!(light_xaml.contains("x:Key=\"WindowFrameEdgeBrush\" Color=\"#00FFFFFF\""));

        assert!(dwm_cs.contains("double resizeGripDip = 7.0"));
        assert!(dwm_cs.contains("const double outerSlack = 4.0;"));
        assert_eq!(window_rect::RESIZE_GRIP, 7.0);
        assert_eq!(window_rect::RESIZE_OUTER_SLACK, 4.0);

        assert!(grain_cs.contains("isSidebar ? 0.044 : 0.052"));
        assert!(grain_cs.contains("isSidebar ? 0.056 : 0.068"));
    }
}
