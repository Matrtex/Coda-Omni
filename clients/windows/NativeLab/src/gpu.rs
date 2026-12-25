// 在同一 D3D11 设备上交替提交 Direct2D 图层、玻璃和主题波纹。
mod capture;
mod effects;
mod surface;
#[cfg(test)]
mod tests;

use effects::{Effect, Effects, Pass};
use std::path::Path;
use windows::{
    core::{Error, Interface, Result},
    Win32::{
        Foundation::{E_INVALIDARG, HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
};

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const SAMPLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC {
    Count: 1,
    Quality: 0,
};

pub struct Gpu {
    dc: ID2D1DeviceContext,
    target: ID3D11RenderTargetView,
    back: ID3D11Texture2D,
    swap: IDXGISwapChain1,
    device: ID3D11Device,
    commands: ID3D11DeviceContext,
    effects: Effects,
    scratch: Option<surface::Scratch>,
    backdrop: Option<surface::Backdrop>,
    scene: Snapshot,
    latest: Snapshot,
    frozen: Option<Snapshot>,
    transition: Option<(bool, [f32; 2], f32)>,
    ready: bool,
    adapter: String,
    width: u32,
    height: u32,
    scale: f32,
    light: bool,
}

struct Snapshot {
    pixels: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
}

impl Snapshot {
    fn new(device: &ID3D11Device, width: u32, height: u32) -> Result<Self> {
        Self::create(device, width, height, D3D11_BIND_FLAG(0))
    }

    fn create(
        device: &ID3D11Device,
        width: u32,
        height: u32,
        flags: D3D11_BIND_FLAG,
    ) -> Result<Self> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: FORMAT,
            SampleDesc: SAMPLE,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | flags.0) as u32,
            ..Default::default()
        };
        unsafe {
            let mut texture = None;
            device.CreateTexture2D(&desc, None, Some(&mut texture))?;
            let pixels = texture.ok_or_else(Error::empty)?;
            let mut view = None;
            device.CreateShaderResourceView(&pixels, None, Some(&mut view))?;
            Ok(Self {
                pixels,
                view: view.ok_or_else(Error::empty)?,
            })
        }
    }
}

impl Gpu {
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi: u32) -> Result<Self> {
        if width == 0 || height == 0 || dpi == 0 || hwnd.is_invalid() {
            return Err(E_INVALIDARG.into());
        }
        let create = |driver| Self::create(hwnd, width, height, dpi, driver);
        if std::env::var_os("CODA_LAB_WARP").is_some() {
            return create(D3D_DRIVER_TYPE_WARP);
        }
        create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))
    }

    fn create(
        hwnd: HWND,
        width: u32,
        height: u32,
        dpi: u32,
        driver: D3D_DRIVER_TYPE,
    ) -> Result<Self> {
        unsafe {
            let mut device = None;
            let mut commands = None;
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
                Some(&mut commands),
            )?;
            let device = device.ok_or_else(Error::empty)?;
            let commands = commands.ok_or_else(Error::empty)?;
            let dxgi: IDXGIDevice1 = device.cast()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let adapter = dxgi.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let name = adapter.GetDesc()?.Description;
            let kind = if driver == D3D_DRIVER_TYPE_WARP {
                "WARP"
            } else {
                "Hardware"
            };
            let adapter = format!(
                "{} / {}",
                kind,
                String::from_utf16_lossy(&name).trim_end_matches('\0')
            );

            let dc = D2D1CreateDevice(&dxgi, None)?
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            let effects = Effects::new(&device)?;
            let scene = Snapshot::new(&device, width, height)?;
            let latest = Snapshot::new(&device, width, height)?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: FORMAT,
                SampleDesc: SAMPLE,
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                ..Default::default()
            };
            let swap = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
            let back: ID3D11Texture2D = swap.GetBuffer(0)?;
            let mut target = None;
            device.CreateRenderTargetView(&back, None, Some(&mut target))?;
            let surface: IDXGISurface = back.cast()?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: FORMAT,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            dc.SetTarget(&dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?);
            dc.SetDpi(dpi as f32, dpi as f32);
            Ok(Self {
                dc,
                target: target.ok_or_else(Error::empty)?,
                back,
                swap,
                device,
                commands,
                effects,
                scratch: None,
                backdrop: None,
                scene,
                latest,
                frozen: None,
                transition: None,
                ready: false,
                adapter,
                width,
                height,
                scale: dpi as f32 / 96.0,
                light: false,
            })
        }
    }

    pub fn context(&self) -> &ID2D1DeviceContext {
        &self.dc
    }

    pub fn adapter(&self) -> &str {
        &self.adapter
    }

    // 浮层可因封面明暗单独换色，主题波纹只取窗口的全局主题。
    pub fn set_theme(&mut self, light: bool) {
        self.light = light;
    }

    pub fn begin(&self) {
        unsafe { self.dc.BeginDraw() };
    }

    fn extent(&self) -> [f32; 2] {
        [
            self.width as f32 / self.scale,
            self.height as f32 / self.scale,
        ]
    }

    fn composite_wave(&mut self, x: f32, y: f32, progress: f32) -> Result<()> {
        let k = progress.clamp(0.0, 1.0);
        // 首帧锁存上次真正提交的图像，连点时直接以当前混合帧为新起点。
        if self
            .transition
            .is_none_or(|(light, center, last)| self.light != light || center != [x, y] || k < last)
        {
            if self.frozen.is_none() {
                self.frozen = Some(Snapshot::new(&self.device, self.width, self.height)?);
            }
            if let Some(old) = &mut self.frozen {
                std::mem::swap(old, &mut self.latest);
            }
        }
        self.transition = Some((self.light, [x, y], k));
        let frozen = self.frozen.as_ref().ok_or_else(Error::empty)?;
        unsafe {
            if k <= 0.0 {
                self.commands.CopyResource(&self.back, &frozen.pixels);
            } else if k < 1.0 {
                self.commands.CopyResource(&self.scene.pixels, &self.back);
                let params = Effect::wave(self.extent(), 1.0 / self.scale, [x, y], k, self.light);
                let viewport = D3D11_VIEWPORT {
                    Width: self.width as f32,
                    Height: self.height as f32,
                    MaxDepth: 1.0,
                    ..Default::default()
                };
                self.effects.draw(
                    &self.commands,
                    &self.target,
                    &self.scene,
                    Pass::Wave(frozen),
                    viewport,
                    &params,
                );
            }
        }
        Ok(())
    }

    pub fn finish(
        &mut self,
        wave: Option<(f32, f32, f32)>,
        capture: Option<&Path>,
        keep_frame: bool,
    ) -> Result<()> {
        unsafe { self.dc.EndDraw(None, None)? };
        if let Some((x, y, k)) = wave.filter(|_| self.ready) {
            self.composite_wave(x, y, k)?;
        } else {
            self.transition = None;
            self.frozen = None;
        }
        // 播放舞台内没有主题入口，稳定播放时省去每帧全屏复制。
        let remember = keep_frame || capture.is_some() || wave.is_some();
        if remember {
            unsafe { self.commands.CopyResource(&self.latest.pixels, &self.back) };
        }
        if let Some(path) = capture {
            let bmp = capture::bmp(&self.device, &self.commands, &self.latest.pixels)?;
            std::fs::write(path, bmp)?;
        }
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok()? };
        self.ready = remember;
        self.end_backdrop_frame();
        Ok(())
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // 释放窗口表面引用，使缩放后可为同一个 HWND 重新创建翻转链。
        unsafe {
            self.dc.SetTarget(None);
            self.commands.ClearState();
            self.commands.Flush();
        }
    }
}
