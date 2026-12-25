// 为独立插件登录窗提供与主窗口一致的 24 DIP 连续圆角、高斯投影和暗色亚像素描边外壳。
use crate::{
    paint::{rect, rgba, squircle_inset, squircle_path, Rect},
    window_rect::{CORNER_RADIUS, SHADOW_MARGIN},
};
use std::mem::ManuallyDrop;
use windows::{
    core::{Error, Interface, Result},
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            DirectComposition::{
                DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget,
                IDCompositionVisual,
            },
            Dxgi::{Common::*, *},
        },
    },
};
use windows_numerics::{Matrix3x2, Vector2};

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const SAMPLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC {
    Count: 1,
    Quality: 0,
};
const SHADOW_PLATE_INSET: f32 = 2.5;
const SHADOW_PLATE_ALPHA: f32 = 22.0 / 255.0;
const SHADOW_BLUR_RADIUS: f32 = 26.0;
const SHADOW_DEPTH: f32 = 6.0;
const SHADOW_OFFSET: f32 = SHADOW_DEPTH * std::f32::consts::FRAC_1_SQRT_2;
const SHADOW_OPACITY_LIGHT: f32 = 0.22;
const SHADOW_OPACITY_DARK: f32 = 0.38;
const STROKE_WIDTH: f32 = 0.75;
const DARK_EDGE_STOPS: [(f32, f32); 3] =
    [(0.0, 18.0 / 255.0), (0.5, 7.0 / 255.0), (1.0, 11.0 / 255.0)];

pub(super) struct ChromeSurface {
    dc: ID2D1DeviceContext,
    factory: ID2D1Factory,
    target: ID2D1Bitmap1,
    shadow: ID2D1Bitmap1,
    clip: ID2D1Geometry,
    stroke: ID2D1Geometry,
    stroke_style: ID2D1StrokeStyle,
    stroke_brush: ID2D1LinearGradientBrush,
    card: Rect,
    swap: IDXGISwapChain1,
    visual: IDCompositionVisual,
    comp_target: IDCompositionTarget,
    comp_device: IDCompositionDevice,
}

impl Drop for ChromeSurface {
    fn drop(&mut self) {
        unsafe {
            self.dc.SetTarget(None);
            let _ = self.visual.SetContent(None::<&windows::core::IUnknown>);
            let _ = self.comp_target.SetRoot(None::<&IDCompositionVisual>);
            let _ = self.comp_device.Commit();
        }
    }
}

impl ChromeSurface {
    pub fn new(hwnd: HWND, total_w_px: u32, total_h_px: u32, dpi: u32) -> Result<Self> {
        let create = |driver| Self::create(hwnd, total_w_px, total_h_px, dpi, driver);
        if std::env::var_os("CODA_LAB_WARP").is_some() {
            return create(D3D_DRIVER_TYPE_WARP);
        }
        create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))
    }

    fn create(
        hwnd: HWND,
        total_w_px: u32,
        total_h_px: u32,
        dpi: u32,
        driver: D3D_DRIVER_TYPE,
    ) -> Result<Self> {
        unsafe {
            let mut device = None;
            D3D11CreateDevice(
                None,
                driver,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[
                    D3D_FEATURE_LEVEL_11_0,
                    D3D_FEATURE_LEVEL_10_1,
                    D3D_FEATURE_LEVEL_10_0,
                ]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device = device.ok_or_else(Error::empty)?;
            let dxgi: IDXGIDevice1 = device.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let adapter = dxgi.GetAdapter()?;
            let dxgi_factory: IDXGIFactory2 = adapter.GetParent()?;

            let dc = D2D1CreateDevice(&dxgi, None)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let dpi_f = dpi.max(96) as f32;
            dc.SetDpi(dpi_f, dpi_f);
            dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: total_w_px.max(1),
                Height: total_h_px.max(1),
                Format: FORMAT,
                SampleDesc: SAMPLE,
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swap = dxgi_factory.CreateSwapChainForComposition(&device, &desc, None)?;
            let comp_device: IDCompositionDevice =
                DCompositionCreateDevice(&dxgi.cast::<IDXGIDevice>()?)?;
            let comp_target = comp_device.CreateTargetForHwnd(hwnd, false)?;
            let visual = comp_device.CreateVisual()?;
            visual.SetContent(&swap)?;
            comp_target.SetRoot(&visual)?;
            comp_device.Commit()?;

            let back: ID3D11Texture2D = swap.GetBuffer(0)?;
            let surface: IDXGISurface = back.cast()?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: FORMAT,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi_f,
                dpiY: dpi_f,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let target = dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            let factory = dc.GetFactory()?;

            let inv = 96.0 / dpi_f;
            let total_w_dip = total_w_px as f32 * inv;
            let total_h_dip = total_h_px as f32 * inv;
            let inset_dip = SHADOW_MARGIN;
            let card = rect(
                inset_dip,
                inset_dip,
                (total_w_dip - inset_dip * 2.0).max(1.0),
                (total_h_dip - inset_dip * 2.0).max(1.0),
            );
            let clip = squircle_path(&factory, card, CORNER_RADIUS)?;
            let stroke = squircle_inset(&factory, card, CORNER_RADIUS, STROKE_WIDTH * 0.5)?;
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
            let rt: &ID2D1RenderTarget = &dc;
            let stops = rt.CreateGradientStopCollection(
                &stops_data,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let stroke_brush = dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: card.left,
                        Y: card.top,
                    },
                    endPoint: Vector2 {
                        X: card.right,
                        Y: card.bottom,
                    },
                },
                None,
                &stops,
            )?;
            let shadow = build_shadow(&dc, &factory, card, total_w_px, total_h_px, dpi_f)?;
            dc.SetTarget(&target);
            Ok(Self {
                dc,
                factory,
                target,
                shadow,
                clip,
                stroke,
                stroke_style,
                stroke_brush,
                card,
                swap,
                visual,
                comp_target,
                comp_device,
            })
        }
    }

    pub unsafe fn render(
        &self,
        bg: u32,
        light: bool,
        draw: impl FnOnce(&ID2D1RenderTarget, &ID2D1Factory, Rect) -> Result<()>,
    ) -> Result<()> {
        let dc = &self.dc;
        dc.SetTarget(&self.target);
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
            &self.shadow,
            None,
            shadow_opacity,
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            None,
            None,
        );
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: self.card,
            geometricMask: ManuallyDrop::new(Some(self.clip.clone())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            ..Default::default()
        };
        dc.PushLayer(&params, None);
        ManuallyDrop::drop(&mut params.geometricMask);
        let fill = dc.CreateSolidColorBrush(&rgba(bg, 1.0), None)?;
        dc.FillRectangle(&self.card, &fill);
        let rt: &ID2D1RenderTarget = dc;
        let result = draw(rt, &self.factory, self.card);
        dc.PopLayer();
        if !light {
            dc.DrawGeometry(
                &self.stroke,
                &self.stroke_brush,
                STROKE_WIDTH,
                Some(&self.stroke_style),
            );
        }
        let ended = dc.EndDraw(None, None);
        result?;
        ended?;
        self.swap.Present(1, DXGI_PRESENT(0)).ok()
    }
}

unsafe fn build_shadow(
    dc: &ID2D1DeviceContext,
    factory: &ID2D1Factory,
    card: Rect,
    total_w_px: u32,
    total_h_px: u32,
    dpi: f32,
) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: FORMAT,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
        ..Default::default()
    };
    let shadow = dc.CreateBitmap(
        D2D_SIZE_U {
            width: total_w_px.max(1),
            height: total_h_px.max(1),
        },
        None,
        0,
        &props,
    )?;
    let plate = Rect {
        left: card.left + SHADOW_PLATE_INSET,
        top: card.top + SHADOW_PLATE_INSET,
        right: (card.right - SHADOW_PLATE_INSET).max(card.left + SHADOW_PLATE_INSET),
        bottom: (card.bottom - SHADOW_PLATE_INSET).max(card.top + SHADOW_PLATE_INSET),
    };
    let geo = squircle_path(factory, plate, CORNER_RADIUS)?;
    let black = dc.CreateSolidColorBrush(&rgba(0x000000, 1.0), None)?;
    let cmds = dc.CreateCommandList()?;
    dc.SetTarget(&cmds);
    dc.SetTransform(&Matrix3x2::identity());
    dc.BeginDraw();
    dc.FillGeometry(&geo, &black, None);
    dc.EndDraw(None, None)?;
    cmds.Close()?;

    let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
    blur.SetInput(0, &cmds, true);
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
    let source = Rect {
        left: -SHADOW_OFFSET,
        top: -SHADOW_OFFSET,
        right: total_w_px as f32 * inv - SHADOW_OFFSET,
        bottom: total_h_px as f32 * inv - SHADOW_OFFSET,
    };
    dc.SetTarget(&shadow);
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
    dc.EndDraw(None, None)?;
    dc.SetTarget(None);
    Ok(shadow)
}
