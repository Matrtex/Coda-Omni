// 在同一 D3D11 设备上交替提交 Direct2D 图层、玻璃、主题波纹与透明圆角窗口外壳。
mod capture;
mod chrome;
mod composition;
mod effects;
mod surface;
#[cfg(test)]
mod tests;

use crate::window_rect::FrameLayout;
use effects::{Effect, Effects, Pass};
use std::{path::Path, time::Instant};
use windows::{
    core::{Error, Interface, Result},
    Win32::{
        Foundation::{CloseHandle, E_INVALIDARG, HANDLE, HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        System::Threading::WaitForSingleObjectEx,
        UI::WindowsAndMessaging::{MsgWaitForMultipleObjectsEx, MWMO_INPUTAVAILABLE, QS_ALLINPUT},
    },
};

const FORMAT: DXGI_FORMAT = DXGI_FORMAT_B8G8R8A8_UNORM;
const SAMPLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC {
    Count: 1,
    Quality: 0,
};

pub struct Gpu {
    dc: ID2D1DeviceContext,
    canvas_target: ID2D1Bitmap1,
    target: ID3D11RenderTargetView,
    back: ID3D11Texture2D,
    chrome: Option<chrome::Chrome>,
    swap: IDXGISwapChain1,
    frame_waitable: Option<HANDLE>,
    _composition: Option<composition::Composition>,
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
    canvas_valid: bool,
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

thread_local! { static SOFTWARE:std::cell::Cell<bool>=const{std::cell::Cell::new(false)}; }

pub fn recover_on_software() {
    SOFTWARE.set(true);
}

// 活动动画按目标帧预算让出 CPU，同时保留对新窗口输入消息的即时唤醒。
pub fn pace_frame(since: Instant, budget_ms: u32) {
    let elapsed_ms = since.elapsed().as_millis();
    let remaining = u64::from(budget_ms).saturating_sub(elapsed_ms as u64);
    if remaining > 0 {
        unsafe {
            let _ = MsgWaitForMultipleObjectsEx(
                None,
                remaining as u32,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }
    }
}

impl Gpu {
    #[cfg(test)]
    pub fn new(hwnd: HWND, width: u32, height: u32, dpi: u32) -> Result<Self> {
        Self::new_framed(hwnd, FrameLayout::plain(width, height, dpi))
    }

    pub fn new_framed(hwnd: HWND, layout: FrameLayout) -> Result<Self> {
        if layout.total_w_px == 0 || layout.total_h_px == 0 || layout.dpi == 0 || hwnd.is_invalid()
        {
            return Err(E_INVALIDARG.into());
        }
        let create = |driver| Self::create(hwnd, layout, driver);
        if SOFTWARE.get() || std::env::var_os("CODA_LAB_WARP").is_some() {
            return create(D3D_DRIVER_TYPE_WARP);
        }
        create(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| create(D3D_DRIVER_TYPE_WARP))
    }

    fn create(hwnd: HWND, layout: FrameLayout, driver: D3D_DRIVER_TYPE) -> Result<Self> {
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
            let width = layout.content_w_px;
            let height = layout.content_h_px;
            let dpi = layout.dpi;
            dc.SetDpi(dpi as f32, dpi as f32);
            let scene = Snapshot::new(&device, width, height)?;
            let latest = Snapshot::new(&device, width, height)?;
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: layout.total_w_px,
                Height: layout.total_h_px,
                Format: FORMAT,
                SampleDesc: SAMPLE,
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: if layout.framed {
                    DXGI_ALPHA_MODE_PREMULTIPLIED
                } else {
                    DXGI_ALPHA_MODE_IGNORE
                },
                Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
                ..Default::default()
            };
            let (swap, composition) = if layout.framed {
                let swap = factory.CreateSwapChainForComposition(&device, &desc, None)?;
                let comp = composition::Composition::attach(&dxgi, hwnd, &swap)?;
                (swap, Some(comp))
            } else {
                let swap = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;
                factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
                (swap, None)
            };
            let frame_waitable = swap.cast::<IDXGISwapChain2>().ok().and_then(|swap2| {
                let _ = swap2.SetMaximumFrameLatency(1);
                let handle = swap2.GetFrameLatencyWaitableObject();
                (!handle.is_invalid()).then_some(handle)
            });
            let swap_back: ID3D11Texture2D = swap.GetBuffer(0)?;
            let (back, chrome, canvas_alpha) = if layout.has_chrome() {
                let canvas_desc = D3D11_TEXTURE2D_DESC {
                    Width: width,
                    Height: height,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: FORMAT,
                    SampleDesc: SAMPLE,
                    BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                    ..Default::default()
                };
                let mut canvas_tex = None;
                device.CreateTexture2D(&canvas_desc, None, Some(&mut canvas_tex))?;
                let canvas = canvas_tex.ok_or_else(Error::empty)?;
                let chrome = chrome::Chrome::new(&dc, swap_back, &canvas, layout)?;
                (canvas, Some(chrome), D2D1_ALPHA_MODE_IGNORE)
            } else if layout.framed {
                (swap_back, None, D2D1_ALPHA_MODE_PREMULTIPLIED)
            } else {
                (swap_back, None, D2D1_ALPHA_MODE_IGNORE)
            };
            let mut target = None;
            device.CreateRenderTargetView(&back, None, Some(&mut target))?;
            let surface: IDXGISurface = back.cast()?;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: FORMAT,
                    alphaMode: canvas_alpha,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            let canvas_target = dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            dc.SetTarget(&canvas_target);
            Ok(Self {
                dc,
                canvas_target,
                target: target.ok_or_else(Error::empty)?,
                back,
                chrome,
                swap,
                frame_waitable,
                _composition: composition,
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
                canvas_valid: false,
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

    // 独立画布在 FLIP_DISCARD Present 后仍保留上一帧，仅在波纹真正启动时按需锁存。
    pub fn prepare_wave(&mut self, wave: Option<(f32, f32, f32)>) {
        if wave.is_some() && !self.ready && self.canvas_valid && self.chrome.is_some() {
            unsafe { self.commands.CopyResource(&self.latest.pixels, &self.back) };
            self.ready = true;
        }
    }

    // 与 Present 1:1 配对等待交换链帧延迟信号，防止高刷屏或合成链无限堆积未呈现帧。
    pub fn wait_frame(&self, timeout_ms: u32) {
        if let Some(handle) = self.frame_waitable {
            unsafe {
                let _ = WaitForSingleObjectEx(handle, timeout_ms, false);
            }
        }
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
        let bmp = self.finish_inner(wave, capture.is_some(), keep_frame)?;
        if let (Some(path), Some(bytes)) = (capture, bmp) {
            std::fs::write(path, bytes)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub(super) fn finish_and_readback(
        &mut self,
        wave: Option<(f32, f32, f32)>,
        keep_frame: bool,
    ) -> Result<Vec<u8>> {
        self.finish_inner(wave, true, keep_frame)?
            .ok_or_else(Error::empty)
    }

    fn finish_inner(
        &mut self,
        wave: Option<(f32, f32, f32)>,
        readback: bool,
        keep_frame: bool,
    ) -> Result<Option<Vec<u8>>> {
        unsafe { self.dc.EndDraw(None, None)? };
        if let Some((x, y, k)) = wave.filter(|_| self.ready) {
            self.composite_wave(x, y, k)?;
        } else {
            self.transition = None;
            self.frozen = None;
        }
        // 独立离屏画布跨帧保留内容，常规浏览免去每帧全屏复制；最大化/测试无外壳时保留快照。
        let remember = readback || wave.is_some() || (keep_frame && self.chrome.is_none());
        if remember {
            unsafe { self.commands.CopyResource(&self.latest.pixels, &self.back) };
        }
        if let Some(chrome) = &self.chrome {
            chrome.composite(&self.dc, &self.canvas_target, self.light)?;
        }
        // 在 FLIP_DISCARD Present 之前读回呈现表面，避免呈现后后台缓冲内容被丢弃。
        let bytes = if readback {
            let source = self
                .chrome
                .as_ref()
                .map_or(&self.latest.pixels, |c| c.swap_back());
            Some(capture::bmp(&self.device, &self.commands, source)?)
        } else {
            None
        };
        unsafe { self.swap.Present(1, DXGI_PRESENT(0)).ok()? };
        self.ready = remember;
        self.canvas_valid = keep_frame && self.chrome.is_some();
        self.end_backdrop_frame();
        Ok(bytes)
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        // 释放窗口表面引用，使缩放与切换最大化后可为同一个 HWND 重新创建交换链。
        self.chrome = None;
        if let Some(handle) = self.frame_waitable.take() {
            unsafe {
                let _ = CloseHandle(handle);
            }
        }
        unsafe {
            self.dc.SetTarget(None);
            self.commands.ClearState();
            self.commands.Flush();
        }
    }
}
