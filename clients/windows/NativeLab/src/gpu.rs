// 在同一 D3D11 设备上交替提交 Direct2D 图层、玻璃、离屏静态缓存、原地缩放与透明圆角窗口外壳。
mod blur_cache;
mod capture;
mod chrome;
mod composition;
mod eco;
mod effects;
mod optics;
mod pacing;
pub mod profile;
mod surface;
mod targets;
#[cfg(test)]
mod tests;

pub use pacing::{pace_frame, wait_pacing, AnimationFps, FramePacer, WaitOutcome};
pub use profile::GpuStage;

use crate::window_rect::FrameLayout;
use effects::{Effect, Effects, Pass};
use std::{cell::Cell, path::Path};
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
const SAMPLE: DXGI_SAMPLE_DESC = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
const SWAP_FLAGS: u32 = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32;

/// 交互帧提交结果：区分实际呈帧、静态缓存跳过与 GPU 忙（WAS_STILL_DRAWING）需立即重绘。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameOutcome {
    Presented,
    SkippedStatic,
    BusyRetry,
}

impl FrameOutcome {
    pub fn presented(self) -> bool {
        matches!(self, Self::Presented)
    }
}

pub(crate) fn classify_present_hr(non_blocking: bool, hr: windows::core::HRESULT) -> Result<FrameOutcome> {
    if non_blocking && hr == DXGI_ERROR_WAS_STILL_DRAWING {
        return Ok(FrameOutcome::BusyRetry);
    }
    hr.ok()?;
    Ok(FrameOutcome::Presented)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
    pub d3d_draws: u32,
    pub regional_copies: u32,
    pub copy_bytes: u64,
    pub latest_copy_bytes: u64,
    pub blur_misses: u32,
    pub blur_hits: u32,
    pub shadow_cache_hits: u32,
    pub interop_boundaries: u32,
}

pub struct Gpu {
    dc: ID2D1DeviceContext,
    canvas_target: ID2D1Bitmap1,
    target: ID3D11RenderTargetView,
    back: ID3D11Texture2D,
    back_srv: Option<ID3D11ShaderResourceView>,
    chrome: Option<chrome::Chrome>,
    swap: IDXGISwapChain1,
    frame_waitable: pacing::WaitableHandle,
    last_wait: Cell<WaitOutcome>,
    composition: Option<composition::Composition>,
    pending_commit: bool,
    device: ID3D11Device,
    commands: ID3D11DeviceContext,
    effects: Effects,
    scratch: Option<surface::Scratch>,
    backdrop: Option<surface::Backdrop>,
    blur_cache: blur_cache::BlurCache,
    shadow_cache: blur_cache::ShadowCache,
    static_cache: Option<targets::StaticSurface>,
    scene: Snapshot,
    latest: Snapshot,
    frozen: Option<Snapshot>,
    transition: Option<(bool, [f32; 2], f32)>,
    ready: bool,
    adapter: String,
    width: u32,
    height: u32,
    dpi: u32,
    scale: f32,
    light: bool,
    eco_glass: bool,
    backdrop_version: u64,
    framed: bool,
    max_surface_right_px: u32,
    frame_stats: FrameStats,
    in_d2d: Cell<bool>,
    frame_push_layers: Cell<u32>,
    sync_interval: u32,
    profiler: Option<Box<profile::GpuProfiler>>,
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
                Flags: SWAP_FLAGS,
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
            let (back, back_srv, chrome, target, canvas_target) =
                targets::bind_targets(&device, &dc, &swap, layout)?;
            let frame_waitable = swap
                .cast::<IDXGISwapChain2>()
                .and_then(|s2| {
                    s2.SetMaximumFrameLatency(1)?;
                    Ok(pacing::WaitableHandle::new(
                        s2.GetFrameLatencyWaitableObject(),
                    ))
                })
                .unwrap_or_default();
            Ok(Self {
                dc,
                canvas_target,
                target,
                back,
                back_srv,
                chrome,
                swap,
                frame_waitable,
                last_wait: Cell::new(WaitOutcome::Skipped),
                pending_commit: composition.is_some(),
                composition,
                device,
                commands,
                effects,
                scratch: None,
                backdrop: None,
                blur_cache: blur_cache::BlurCache::default(),
                shadow_cache: blur_cache::ShadowCache::default(),
                static_cache: None,
                scene,
                latest,
                frozen: None,
                transition: None,
                ready: false,
                adapter,
                width,
                height,
                dpi,
                scale: dpi as f32 / 96.0,
                light: false,
                eco_glass: false,
                backdrop_version: 1,
                framed: layout.framed,
                max_surface_right_px: 0,
                frame_stats: FrameStats::default(),
                in_d2d: Cell::new(false),
                frame_push_layers: Cell::new(0),
                sync_interval: 1,
                profiler: None,
            })
        }
    }

    pub fn context(&self) -> &ID2D1DeviceContext { &self.dc }
    pub fn adapter(&self) -> &str { &self.adapter }
    pub fn dpi(&self) -> u32 { self.dpi }
    pub fn scale(&self) -> f32 { self.scale }
    pub fn eco_glass(&self) -> bool { self.eco_glass }
    pub fn set_sync_interval(&mut self, interval: u32) { self.sync_interval = interval.clamp(1, 4); }
    pub fn is_ready(&self) -> bool { self.ready }
    pub fn has_chrome(&self) -> bool { self.chrome.is_some() }
    pub fn frame_stats(&self) -> FrameStats { self.frame_stats }
    pub fn reset_surface_right_probe(&mut self) { self.max_surface_right_px = 0; }
    pub fn max_surface_right_dip(&self) -> f32 { self.max_surface_right_px as f32 / self.scale }

    pub fn invalidate_blur_region(&mut self, area: D2D_RECT_F, pad: f32) {
        let region = self.crop(area, pad);
        self.blur_cache.invalidate_region(&region);
    }

    pub fn invalidate_blur_all(&mut self) {
        self.blur_cache.invalidate_all();
    }

    /// 非独立画布模式（如最大化直出交换链）在保留侧栏前从 latest 恢复侧栏窄带；带外壳独立画布零拷贝。
    pub fn restore_sidebar_strip(&mut self, width_dip: f32) -> Result<()> {
        if self.chrome.is_some() || !self.ready {
            return Ok(());
        }
        let right = (width_dip * self.scale).ceil().min(self.width as f32) as u32;
        if right == 0 || self.height == 0 {
            return Ok(());
        }
        let region = D3D11_BOX {
            left: 0,
            top: 0,
            right,
            bottom: self.height,
            front: 0,
            back: 1,
        };
        self.profile_begin(GpuStage::SidebarRetainBlit);
        unsafe {
            self.commands.CopySubresourceRegion(
                &self.back,
                0,
                0,
                0,
                0,
                &self.latest.pixels,
                0,
                Some(&region),
            );
        }
        self.profile_end(GpuStage::SidebarRetainBlit);
        self.frame_stats.regional_copies += 1;
        self.frame_stats.copy_bytes += u64::from(right) * u64::from(self.height) * 4;
        Ok(())
    }

    pub fn set_eco_glass(&mut self, eco: bool) {
        if self.eco_glass != eco {
            self.eco_glass = eco;
            self.blur_cache.clear();
            self.shadow_cache.clear();
            self.static_cache = None;
            if eco {
                self.scratch = None;
                self.backdrop = None;
            }
        }
    }

    pub fn reset_wait_outcome(&self) {
        self.last_wait.set(WaitOutcome::Skipped);
    }

    pub fn last_wait(&self) -> WaitOutcome {
        self.last_wait.get()
    }

    pub fn wait_frame(&self, timeout_ms: u32) -> WaitOutcome {
        let outcome = pacing::wait_frame(&self.frame_waitable, timeout_ms);
        self.last_wait.set(outcome);
        outcome
    }

    // 浮层可因封面明暗单独换色，主题波纹只取窗口的全局主题。
    pub fn set_theme(&mut self, light: bool) {
        self.light = light;
    }

    pub fn begin(&mut self) {
        // 默认每帧推进背景版本号，显式调用 begin_with_version 的场景可跨帧复用玻璃模糊。
        self.backdrop_version = self.backdrop_version.wrapping_add(1);
        self.frame_stats = FrameStats::default();
        self.profile_begin_frame();
        unsafe { self.dc.BeginDraw() };
        self.in_d2d.set(true);
    }

    pub fn begin_with_version(&mut self, backdrop_version: u64) {
        self.backdrop_version = backdrop_version;
        self.frame_stats = FrameStats::default();
        self.profile_begin_frame();
        unsafe { self.dc.BeginDraw() };
        self.in_d2d.set(true);
    }

    /// 带外壳独立画布在 Present 后持久保留上一帧，仅在波纹启动首帧按需锁存，省去每帧全屏复制。
    pub fn prepare_wave(&mut self, wave: Option<(f32, f32, f32)>) {
        if self.chrome.is_some() && self.ready && wave.is_some() && self.transition.is_none() {
            unsafe {
                self.commands.CopyResource(&self.latest.pixels, &self.back);
            }
        }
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
                    Some(&self.scene.view),
                    Pass::Wave(frozen),
                    viewport,
                    &params,
                )?;
            }
        }
        Ok(())
    }

    pub fn finish(
        &mut self,
        wave: Option<(f32, f32, f32)>,
        capture: Option<&Path>,
        keep_frame: bool,
    ) -> Result<FrameOutcome> {
        self.finish_with_overlay(wave, capture, keep_frame, None)
    }

    pub fn finish_with_overlay(
        &mut self,
        wave: Option<(f32, f32, f32)>,
        capture: Option<&Path>,
        keep_frame: bool,
        overlay: Option<&dyn Fn() -> Result<()>>,
    ) -> Result<FrameOutcome> {
        let (outcome, bmp) =
            self.finish_inner(wave, capture.is_some(), keep_frame, self.sync_interval, overlay)?;
        if let (Some(path), Some(bytes)) = (capture, bmp) {
            std::fs::write(path, bytes)?;
        }
        Ok(outcome)
    }

    /// 同步缩放首帧立即呈现并在 Present 之后原子提交 DirectComposition，避免白屏或瞬时消失。
    pub fn finish_sync(&mut self, keep_frame: bool) -> Result<FrameOutcome> {
        let (outcome, _) = self.finish_inner(None, false, keep_frame, 0, None)?;
        Ok(outcome)
    }

    #[cfg(test)]
    pub(super) fn finish_and_readback(
        &mut self,
        wave: Option<(f32, f32, f32)>,
        keep_frame: bool,
    ) -> Result<Vec<u8>> {
        self.finish_inner(wave, true, keep_frame, 1, None)?
            .1
            .ok_or_else(Error::empty)
    }

    #[cfg(test)]
    pub(super) fn blur_cache_stats(&self) -> (u64, u64) {
        (self.blur_cache.hits, self.blur_cache.misses)
    }

    fn finish_inner(
        &mut self,
        wave: Option<(f32, f32, f32)>,
        readback: bool,
        keep_frame: bool,
        sync_interval: u32,
        overlay: Option<&dyn Fn() -> Result<()>>,
    ) -> Result<(FrameOutcome, Option<Vec<u8>>)> {
        unsafe { self.dc.EndDraw(None, None)? };
        self.in_d2d.set(false);
        if let Some((x, y, k)) = wave.filter(|_| self.ready) {
            self.composite_wave(x, y, k)?;
        } else {
            self.transition = None;
            self.frozen = None;
        }
        if let Some(draw) = overlay {
            unsafe { self.dc.BeginDraw() };
            let result = draw();
            unsafe { self.dc.EndDraw(None, None)? };
            result?;
        }
        let has_chrome = self.chrome.is_some();
        let remember = keep_frame || readback || wave.is_some();
        // 带外壳的独立画布在 Present 后仍保留内容，常规帧跳过全屏复制；最大化/无外壳或波纹帧按需更新 latest。
        let copy_latest = if has_chrome { wave.is_some() } else { remember };
        if copy_latest {
            self.profile_begin(GpuStage::LatestCopy);
            unsafe { self.commands.CopyResource(&self.latest.pixels, &self.back) };
            self.profile_end(GpuStage::LatestCopy);
            self.frame_stats.latest_copy_bytes += u64::from(self.width) * u64::from(self.height) * 4;
        }
        if let (Some(chrome), Some(canvas_srv)) = (&self.chrome, &self.back_srv) {
            self.profile_begin(GpuStage::ChromeComposite);
            chrome.composite(&self.commands, &self.effects, canvas_srv, self.light)?;
            self.profile_end(GpuStage::ChromeComposite);
        }
        let bytes = if readback {
            let source = self.chrome.as_ref().map_or(&self.back, |c| c.swap_back());
            Some(capture::bmp(&self.device, &self.commands, source)?)
        } else {
            None
        };
        self.profile_end(GpuStage::FrameTotal);
        self.profile_begin(GpuStage::Present);
        let present_start = std::time::Instant::now();
        // 等待未干净信号（超时/无效句柄/失败）时强制非阻塞 Present，防止驱动/DWM 死等拖死 UI 线程。
        let non_blocking = matches!(
            self.last_wait.get(),
            WaitOutcome::TimedOut(_) | WaitOutcome::InvalidHandle | WaitOutcome::Failed
        );
        let (interval, flags) = if non_blocking {
            (0, DXGI_PRESENT_DO_NOT_WAIT)
        } else {
            (sync_interval, DXGI_PRESENT(0))
        };
        crate::watchdog::set_phase(crate::watchdog::Phase::FramePresent);
        let present_hr = unsafe { self.swap.Present(interval, flags) };
        if matches!(classify_present_hr(non_blocking, present_hr)?, FrameOutcome::BusyRetry) {
            self.profile_end(GpuStage::Present);
            self.end_backdrop_frame();
            return Ok((FrameOutcome::BusyRetry, None));
        }
        let cpu_present_us = present_start.elapsed().as_secs_f64() * 1_000_000.0;
        self.profile_end(GpuStage::Present);
        if let Some(p) = &self.profiler {
            p.end_frame(cpu_present_us, self.frame_stats, self.frame_push_layers.get());
        }
        if self.pending_commit {
            crate::watchdog::set_phase(crate::watchdog::Phase::DCompCommit);
            if let Some(comp) = &self.composition {
                comp.commit()?;
            }
            self.pending_commit = false;
        }
        self.ready = remember;
        self.end_backdrop_frame();
        Ok((FrameOutcome::Presented, bytes))
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        self.chrome = None;
        self.back_srv = None;
        self.static_cache = None;
        self.blur_cache.clear();
        self.shadow_cache.clear();
        unsafe {
            self.dc.SetTarget(None);
            self.commands.ClearState();
            self.commands.Flush();
        }
        self.frame_waitable = pacing::WaitableHandle::default();
    }
}
