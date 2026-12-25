// 将内容画布按正式版 24 DIP 连续圆角、外投影和暗色亚像素描边合成到透明交换链。
use crate::{
    paint::{rect, rgba, squircle_inset, squircle_path, Rect},
    window_rect::FrameLayout,
};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        Direct3D11::ID3D11Texture2D,
        Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGISurface},
    },
};
use windows_numerics::{Matrix3x2, Vector2};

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
    present_target: ID2D1Bitmap1,
    canvas_brush: ID2D1BitmapBrush1,
    shadow_bitmap: ID2D1Bitmap1,
    clip_geometry: ID2D1Geometry,
    stroke_geometry: ID2D1Geometry,
    stroke_style: ID2D1StrokeStyle,
    stroke_brush: ID2D1LinearGradientBrush,
}

impl Chrome {
    pub fn new(
        dc: &ID2D1DeviceContext,
        swap_back: ID3D11Texture2D,
        canvas: &ID3D11Texture2D,
        layout: FrameLayout,
    ) -> Result<Self> {
        unsafe {
            let dpi = layout.dpi as f32;
            let swap_surface: IDXGISurface = swap_back.cast()?;
            let present_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let present_target =
                dc.CreateBitmapFromDxgiSurface(&swap_surface, Some(&present_props))?;

            let canvas_surface: IDXGISurface = canvas.cast()?;
            let canvas_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
                ..Default::default()
            };
            let canvas_bitmap =
                dc.CreateBitmapFromDxgiSurface(&canvas_surface, Some(&canvas_props))?;

            let factory = dc.GetFactory()?;
            let frame_rect = rect(
                layout.inset_dip,
                layout.inset_dip,
                layout.content_w_dip,
                layout.content_h_dip,
            );
            let canvas_bm: &ID2D1Bitmap = &canvas_bitmap;
            let brush_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            };
            let common_props = D2D1_BRUSH_PROPERTIES {
                opacity: 1.0,
                transform: Matrix3x2 {
                    M11: 1.0,
                    M22: 1.0,
                    M31: frame_rect.left,
                    M32: frame_rect.top,
                    ..Default::default()
                },
            };
            let canvas_brush = dc.CreateBitmapBrush(
                Some(canvas_bm),
                Some(&brush_props),
                Some(&common_props),
            )?;
            let clip_geometry = squircle_path(&factory, frame_rect, layout.radius_dip)?;
            let stroke_geometry =
                squircle_inset(&factory, frame_rect, layout.radius_dip, STROKE_WIDTH * 0.5)?;
            let stroke_style = factory.CreateStrokeStyle(
                &D2D1_STROKE_STYLE_PROPERTIES {
                    lineJoin: D2D1_LINE_JOIN_ROUND,
                    ..Default::default()
                },
                None,
            )?;

            let stops_data = DARK_EDGE_STOPS.map(|(position, alpha)| D2D1_GRADIENT_STOP {
                position,
                color: rgba(0xffffff, alpha),
            });
            let rt: &ID2D1RenderTarget = dc;
            let stops = rt.CreateGradientStopCollection(
                &stops_data,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let stroke_brush = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: frame_rect.left,
                        Y: frame_rect.top,
                    },
                    endPoint: Vector2 {
                        X: frame_rect.right,
                        Y: frame_rect.bottom,
                    },
                },
                None,
                &stops,
            )?;

            let shadow_bitmap = build_shadow(dc, &factory, frame_rect, layout)?;

            Ok(Self {
                swap_back,
                present_target,
                canvas_brush,
                shadow_bitmap,
                clip_geometry,
                stroke_geometry,
                stroke_style,
                stroke_brush,
            })
        }
    }

    pub fn swap_back(&self) -> &ID3D11Texture2D {
        &self.swap_back
    }

    pub fn composite(
        &self,
        dc: &ID2D1DeviceContext,
        canvas_target: &ID2D1Bitmap1,
        light: bool,
    ) -> Result<()> {
        unsafe {
            dc.SetTarget(&self.present_target);
            dc.SetTransform(&Matrix3x2::identity());
            dc.BeginDraw();
            dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let shadow_opacity = SHADOW_PLATE_ALPHA
                * if light {
                    SHADOW_OPACITY_LIGHT
                } else {
                    SHADOW_OPACITY_DARK
                };
            dc.DrawBitmap(
                &self.shadow_bitmap,
                None,
                shadow_opacity,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
                None,
            );

            // 直接以位图画刷填充连续圆角几何，消除全窗 PushLayer 离屏遮罩与额外合成开销。
            dc.FillGeometry(&self.clip_geometry, &self.canvas_brush, None);

            // 浅色主题 WindowFrameEdgeBrush 为 #00FFFFFF，零描边杜绝浅色窗黑边。
            if !light {
                dc.DrawGeometry(
                    &self.stroke_geometry,
                    &self.stroke_brush,
                    STROKE_WIDTH,
                    Some(&self.stroke_style),
                );
            }

            let ended = dc.EndDraw(None, None);
            dc.SetTarget(canvas_target);
            ended
        }
    }
}

// 预渲染满不透明度高斯外阴影缓存，帧间只乘主题系数，零逐帧模糊开销。
unsafe fn build_shadow(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory,
    frame_rect: Rect,
    layout: FrameLayout,
) -> Result<ID2D1Bitmap1> {
    let dpi = layout.dpi as f32;
    let size = D2D_SIZE_U {
        width: layout.total_w_px,
        height: layout.total_h_px,
    };
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
        ..Default::default()
    };
    let shadow_bitmap = dc.CreateBitmap(size, None, 0, &props)?;

    let plate_rect = Rect {
        left: frame_rect.left + SHADOW_PLATE_INSET,
        top: frame_rect.top + SHADOW_PLATE_INSET,
        right: (frame_rect.right - SHADOW_PLATE_INSET).max(frame_rect.left + SHADOW_PLATE_INSET),
        bottom: (frame_rect.bottom - SHADOW_PLATE_INSET).max(frame_rect.top + SHADOW_PLATE_INSET),
    };
    let plate_geo = squircle_path(factory, plate_rect, layout.radius_dip)?;
    let black = dc.CreateSolidColorBrush(&rgba(0x000000, 1.0), None)?;

    let previous = dc.GetTarget().ok();
    let commands = dc.CreateCommandList()?;
    dc.SetTarget(&commands);
    dc.SetTransform(&Matrix3x2::identity());
    dc.BeginDraw();
    dc.FillGeometry(&plate_geo, &black, None);
    dc.EndDraw(None, None)?;
    commands.Close()?;

    let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
    blur.SetInput(0, &commands, true);
    let sigma = SHADOW_BLUR_RADIUS / 3.0;
    blur.SetValue(
        D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
        D2D1_PROPERTY_TYPE_FLOAT,
        &sigma.to_ne_bytes(),
    )?;
    blur.SetValue(
        D2D1_GAUSSIANBLUR_PROP_BORDER_MODE.0 as u32,
        D2D1_PROPERTY_TYPE_ENUM,
        &(D2D1_BORDER_MODE_SOFT.0 as u32).to_ne_bytes(),
    )?;
    blur.SetValue(
        D2D1_GAUSSIANBLUR_PROP_OPTIMIZATION.0 as u32,
        D2D1_PROPERTY_TYPE_ENUM,
        &(D2D1_GAUSSIANBLUR_OPTIMIZATION_QUALITY.0 as u32).to_ne_bytes(),
    )?;
    let blurred = blur.GetOutput()?;

    let inv = 96.0 / dpi;
    let total_w_dip = layout.total_w_px as f32 * inv;
    let total_h_dip = layout.total_h_px as f32 * inv;
    // 显式指定源矩形以精确按 (+SHADOW_OFFSET, +SHADOW_OFFSET) 偏移模糊结果，避免 DrawImage(None) 重置到外扩边界左上角。
    let source = Rect {
        left: -SHADOW_OFFSET,
        top: -SHADOW_OFFSET,
        right: total_w_dip - SHADOW_OFFSET,
        bottom: total_h_dip - SHADOW_OFFSET,
    };
    dc.SetTarget(&shadow_bitmap);
    dc.SetTransform(&Matrix3x2::identity());
    dc.BeginDraw();
    dc.Clear(Some(&D2D1_COLOR_F {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: 0.0,
    }));
    dc.DrawImage(
        &blurred,
        Some(&Vector2 { X: 0.0, Y: 0.0 }),
        Some(&source),
        D2D1_INTERPOLATION_MODE_LINEAR,
        D2D1_COMPOSITE_MODE_SOURCE_OVER,
    );
    let ended = dc.EndDraw(None, None);
    if let Some(target) = previous {
        dc.SetTarget(&target);
    } else {
        dc.SetTarget(None);
    }
    ended?;
    Ok(shadow_bitmap)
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
