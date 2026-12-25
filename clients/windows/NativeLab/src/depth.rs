// 用独立的预乘透明字形位图和高斯模糊构建歌词景深，保留外层图层与坐标变换。

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::IDWriteTextLayout,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
use windows_numerics::Vector2;

const MAX_ROWS: usize = 32;
const MAX_PIXELS: u64 = 6 * 1024 * 1024;
const WHITE: D2D1_COLOR_F = D2D1_COLOR_F {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

struct Row {
    layout: IDWriteTextLayout,
    bitmap: ID2D1Bitmap,
    pixels: u64,
}

pub struct Depth {
    dc: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    light: Cell<Option<bool>>,
    blur: ID2D1Effect,
    fade: ID2D1Effect,
    output: ID2D1Image,
    rows: RefCell<VecDeque<Row>>,
}

impl Depth {
    pub fn new(dc: &ID2D1DeviceContext) -> Result<Self> {
        unsafe {
            let blur = dc.CreateEffect(&CLSID_D2D1GaussianBlur)?;
            let fade = dc.CreateEffect(&CLSID_D2D1Opacity)?;
            fade.SetInput(0, &blur.GetOutput()?, true);
            Ok(Self {
                dc: dc.clone(),
                brush: dc.CreateSolidColorBrush(&WHITE, None)?,
                light: Cell::default(),
                blur,
                output: fade.GetOutput()?,
                fade,
                rows: RefCell::default(),
            })
        }
    }

    // 切换明暗时逐字笔刷与离屏景深同步换色，旧色的模糊字形不能跨极性复用。
    pub fn palette(&self, light: bool, ramp: &[ID2D1SolidColorBrush]) {
        if self.light.replace(Some(light)) == Some(light) {
            return;
        }
        self.rows.borrow_mut().clear();
        let (color, min, max) = if light {
            (0x3a3a3c, 78., 220.)
        } else {
            (0xffffff, 104., 255.)
        };
        unsafe {
            self.brush.SetColor(&crate::paint::rgba(
                if light { 0x525257 } else { 0xffffff },
                1.,
            ));
            for (i, brush) in ramp.iter().enumerate() {
                let k = i as f32 / (ramp.len() - 1).max(1) as f32;
                brush.SetColor(&crate::paint::rgba(color, (min + (max - min) * k) / 255.));
            }
        }
    }

    fn bitmap(&self, layout: &IDWriteTextLayout) -> Result<ID2D1Bitmap> {
        let mut rows = self.rows.borrow_mut();
        // 强引用布局对象，防止外部字形缓存清空后旧地址被另一行文本复用。
        if let Some(row) = rows
            .iter()
            .position(|row| row.layout.as_raw() == layout.as_raw())
            .and_then(|i| rows.remove(i))
        {
            let bitmap = row.bitmap.clone();
            rows.push_front(row);
            return Ok(bitmap);
        }
        unsafe {
            let mut x = 0.0;
            let mut y = 0.0;
            self.dc.GetDpi(&mut x, &mut y);
            let extent = D2D_SIZE_U {
                width: (layout.GetMaxWidth() * x / 96.0).ceil().max(1.0) as u32,
                height: (layout.GetMaxHeight() * y / 96.0).ceil().max(1.0) as u32,
            };
            let format = D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            };
            let target = self.dc.CreateCompatibleRenderTarget(
                None,
                Some(&extent),
                Some(&format),
                D2D1_COMPATIBLE_RENDER_TARGET_OPTIONS_NONE,
            )?;
            target.SetDpi(x, y);
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let ink = target.CreateSolidColorBrush(&self.brush.GetColor(), None)?;
            target.BeginDraw();
            target.Clear(None);
            target.DrawTextLayout(
                Vector2::default(),
                layout,
                &ink,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            target.EndDraw(None, None)?;
            let bitmap = target.GetBitmap()?;
            let pixels = extent.width as u64 * extent.height as u64;
            if pixels <= MAX_PIXELS {
                let mut total = pixels + rows.iter().map(|row| row.pixels).sum::<u64>();
                while rows.len() >= MAX_ROWS || total > MAX_PIXELS {
                    let Some(old) = rows.pop_back() else {
                        break;
                    };
                    total -= old.pixels;
                }
                rows.push_front(Row {
                    layout: layout.clone(),
                    bitmap: bitmap.clone(),
                    pixels,
                });
            }
            Ok(bitmap)
        }
    }

    pub fn draw(
        &self,
        layout: &IDWriteTextLayout,
        rect: D2D_RECT_F,
        opacity: f32,
        radius: f32,
    ) -> Result<()> {
        if rect.right <= rect.left || rect.bottom <= rect.top || opacity <= 0.0 {
            return Ok(());
        }
        let alpha = opacity.clamp(0.0, 1.0);
        let origin = Vector2 {
            X: rect.left,
            Y: rect.top,
        };
        unsafe {
            if radius <= 0.08 {
                self.brush.SetOpacity(alpha);
                self.dc
                    .DrawTextLayout(origin, layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_NONE);
                return Ok(());
            }
            self.blur.SetInput(0, &self.bitmap(layout)?, true);
            // 原景深参数为模糊覆盖半径，Direct2D 使用标准差。
            self.blur.SetValue(
                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &(radius / 3.0).to_ne_bytes(),
            )?;
            self.fade.SetValue(
                D2D1_OPACITY_PROP_OPACITY.0 as u32,
                D2D1_PROPERTY_TYPE_FLOAT,
                &alpha.to_ne_bytes(),
            )?;
            // 显式指定图像原点，避免软边扩张时歌词位置跟随模糊半径跳动。
            let origin = Vector2 {
                X: rect.left - radius,
                Y: rect.top - radius,
            };
            let source = D2D_RECT_F {
                left: -radius,
                top: -radius,
                right: rect.right - rect.left + radius,
                bottom: rect.bottom - rect.top + radius,
            };
            self.dc.DrawImage(
                &self.output,
                Some(&origin),
                Some(&source),
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
        }
        Ok(())
    }
}

#[test]
#[ignore = "需要 Direct3D 11 WARP 与 DirectWrite"]
fn warp_depth_preserves_alpha_and_position() -> Result<()> {
    use windows::{
        core::w,
        Win32::{
            Foundation::HMODULE,
            Graphics::{Direct3D::*, Direct3D11::*, DirectWrite::*, Dxgi::IDXGIDevice},
        },
    };
    use windows_numerics::Matrix3x2;

    unsafe {
        let mut device = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
        let dxgi: IDXGIDevice = device.unwrap().cast()?;
        let dc =
            D2D1CreateDevice(&dxgi, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let font = factory.CreateTextFormat(
            w!("Segoe UI"),
            None,
            DWRITE_FONT_WEIGHT_BOLD,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            26.0,
            w!("en-US"),
        )?;
        let layout = factory.CreateTextLayout(
            &"HHIII".encode_utf16().collect::<Vec<_>>(),
            &font,
            126.0,
            44.0,
        )?;
        let bounds = D2D_RECT_F {
            left: 18.0,
            top: 12.0,
            right: 144.0,
            bottom: 56.0,
        };
        let size = D2D_SIZE_U {
            width: 360,
            height: 160,
        };
        let bitmap = |flags| {
            dc.CreateBitmap(
                size,
                None,
                0,
                &D2D1_BITMAP_PROPERTIES1 {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.0,
                    dpiY: 96.0,
                    bitmapOptions: flags,
                    ..Default::default()
                },
            )
        };
        let target = bitmap(D2D1_BITMAP_OPTIONS_TARGET)?;
        let staging = bitmap(D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW)?;
        dc.SetTarget(&target);
        dc.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
        let transform = Matrix3x2 {
            M31: 7.0,
            M32: 3.0,
            ..Matrix3x2::identity()
        };
        dc.SetTransform(&transform);
        for dpi in [96.0, 144.0, 192.0] {
            dc.SetDpi(dpi, dpi);
            let depth = Depth::new(&dc)?;
            let render = |radius, alpha| -> Result<(f64, f64, u8)> {
                dc.BeginDraw();
                dc.Clear(None);
                dc.PushLayer(
                    &D2D1_LAYER_PARAMETERS1 {
                        contentBounds: bounds,
                        opacity: 1.0,
                        maskTransform: Matrix3x2::identity(),
                        ..Default::default()
                    },
                    None,
                );
                depth.draw(&layout, bounds, alpha, radius)?;
                dc.PopLayer();
                dc.EndDraw(None, None)?;
                staging.CopyFromBitmap(None, &target, None)?;
                let map = staging.Map(D2D1_MAP_OPTIONS_READ)?;
                let mut mass = 0.0;
                let mut moment = 0.0;
                let mut peak = 0;
                for y in 0..size.height {
                    // 每行只访问已映射的有效 BGRA 像素，忽略尾部对齐区。
                    let row = std::slice::from_raw_parts(
                        map.bits.add((y * map.pitch) as usize),
                        size.width as usize * 4,
                    );
                    for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
                        assert!(px[0].abs_diff(px[3]) <= 1);
                        mass += px[3] as f64;
                        moment += x as f64 * px[3] as f64;
                        peak = peak.max(px[3]);
                    }
                }
                staging.Unmap()?;
                Ok((mass, moment / mass, peak))
            };
            let sharp = render(0.0, 1.0)?;
            let blurred = render(7.5, 1.0)?;
            let half = render(7.5, 0.5)?;
            assert!(blurred.0 > 0.0 && blurred.2 < sharp.2);
            assert!(
                (blurred.1 - sharp.1).abs() < 1.0,
                "{dpi}: {blurred:?} / {sharp:?}"
            );
            assert!((half.0 / blurred.0 - 0.5).abs() < 0.02);
            assert_eq!(depth.rows.borrow().len(), 1);
            for i in 0..MAX_ROWS + 1 {
                let line = factory.CreateTextLayout(&[65 + i as u16], &font, 126.0, 44.0)?;
                let _ = depth.bitmap(&line)?;
            }
            assert_eq!(depth.rows.borrow().len(), MAX_ROWS);
        }
        Ok(())
    }
}
