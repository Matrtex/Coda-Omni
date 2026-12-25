// 交换链目标绑定、原地缩放 ResizeBuffers 与静态离屏画布缓存操作。
use super::*;

pub(super) struct StaticSurface {
    pixels: ID3D11Texture2D,
    key: u64,
}

pub(super) type BoundTargets = (
    ID3D11Texture2D,
    Option<ID3D11ShaderResourceView>,
    Option<chrome::Chrome>,
    ID3D11RenderTargetView,
    ID2D1Bitmap1,
);

pub(super) unsafe fn bind_targets(
    device: &ID3D11Device,
    dc: &ID2D1DeviceContext,
    swap: &IDXGISwapChain1,
    layout: FrameLayout,
) -> Result<BoundTargets> {
    let width = layout.content_w_px;
    let height = layout.content_h_px;
    let dpi = layout.dpi;
    dc.SetDpi(dpi as f32, dpi as f32);
    let swap_back: ID3D11Texture2D = swap.GetBuffer(0)?;
    let (back, back_srv, chrome, canvas_alpha) = if layout.has_chrome() {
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
        let mut srv = None;
        device.CreateShaderResourceView(&canvas, None, Some(&mut srv))?;
        let chrome = chrome::Chrome::new(dc, swap_back, &canvas, layout)?;
        (canvas, srv, Some(chrome), D2D1_ALPHA_MODE_IGNORE)
    } else if layout.framed {
        (swap_back, None, None, D2D1_ALPHA_MODE_PREMULTIPLIED)
    } else {
        (swap_back, None, None, D2D1_ALPHA_MODE_IGNORE)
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
    Ok((
        back,
        back_srv,
        chrome,
        target.ok_or_else(Error::empty)?,
        canvas_target,
    ))
}

impl Gpu {
    /// 原地调整交换链与渲染目标尺寸，保留 D3D11/D2D/DirectComposition 树，杜绝缩放空帧闪烁。
    pub fn resize(&mut self, layout: FrameLayout) -> Result<()> {
        if layout.total_w_px == 0
            || layout.total_h_px == 0
            || layout.dpi == 0
            || layout.framed != self.framed
        {
            return Err(E_INVALIDARG.into());
        }
        unsafe {
            self.chrome = None;
            self.back_srv = None;
            self.dc.SetTarget(None);
            self.scratch = None;
            self.backdrop = None;
            self.blur_cache.clear();
            self.shadow_cache.clear();
            self.static_cache = None;
            self.frozen = None;
            self.transition = None;
            self.ready = false;

            // 先用临时 1×1 纹理占位释放对旧交换链后备缓冲的 COM 引用，再调用 ResizeBuffers。
            let dummy = Snapshot::create(&self.device, 1, 1, D3D11_BIND_RENDER_TARGET)?;
            let mut dummy_rtv = None;
            self.device
                .CreateRenderTargetView(&dummy.pixels, None, Some(&mut dummy_rtv))?;
            let dummy_surface: IDXGISurface = dummy.pixels.cast()?;
            let dummy_props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: FORMAT,
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            };
            self.canvas_target = self
                .dc
                .CreateBitmapFromDxgiSurface(&dummy_surface, Some(&dummy_props))?;
            self.target = dummy_rtv.ok_or_else(Error::empty)?;
            self.back = dummy.pixels;
            self.commands.ClearState();
            self.commands.Flush();

            self.swap.ResizeBuffers(
                2,
                layout.total_w_px,
                layout.total_h_px,
                FORMAT,
                DXGI_SWAP_CHAIN_FLAG(SWAP_FLAGS as i32),
            )?;
            let (back, back_srv, chrome, target, canvas_target) =
                bind_targets(&self.device, &self.dc, &self.swap, layout)?;
            let scene = Snapshot::new(&self.device, layout.content_w_px, layout.content_h_px)?;
            let latest = Snapshot::new(&self.device, layout.content_w_px, layout.content_h_px)?;
            self.back = back;
            self.back_srv = back_srv;
            self.chrome = chrome;
            self.target = target;
            self.canvas_target = canvas_target;
            self.width = layout.content_w_px;
            self.height = layout.content_h_px;
            self.dpi = layout.dpi;
            self.scale = layout.dpi as f32 / 96.0;
            self.scene = scene;
            self.latest = latest;
            self.backdrop_version = self.backdrop_version.wrapping_add(1);
            if self.composition.is_some() {
                self.pending_commit = true;
            }
        }
        Ok(())
    }

    pub fn static_cache_matches(&self, key: u64) -> bool {
        self.static_cache.as_ref().is_some_and(|c| c.key == key)
    }

    pub fn invalidate_static_cache(&mut self) {
        self.static_cache = None;
    }

    /// 在 D2D BeginDraw..EndDraw 期间抓拍不含进度条/声波的静态底层画布。
    pub fn capture_static_cache(&mut self, key: u64) -> Result<()> {
        if self.static_cache.is_none() {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: self.width,
                Height: self.height,
                MipLevels: 1,
                ArraySize: 1,
                Format: FORMAT,
                SampleDesc: SAMPLE,
                BindFlags: 0,
                ..Default::default()
            };
            let mut texture = None;
            unsafe {
                self.device
                    .CreateTexture2D(&desc, None, Some(&mut texture))?;
            }
            self.static_cache = Some(StaticSurface {
                pixels: texture.ok_or_else(Error::empty)?,
                key,
            });
        }
        let cache = self.static_cache.as_mut().ok_or_else(Error::empty)?;
        cache.key = key;
        unsafe {
            self.dc.EndDraw(None, None)?;
            self.in_d2d.set(false);
            self.commands.CopyResource(&cache.pixels, &self.back);
            self.dc.BeginDraw();
            self.in_d2d.set(true);
        }
        Ok(())
    }

    /// 稳态播放增量更新前恢复静态底图：独立画布仅拷贝脏矩形，最大化直出交换链整帧 GPU 拷贝。
    pub fn restore_static_regions(&mut self, dirty_rects: &[D2D_RECT_F]) -> Result<()> {
        let Some(cache) = &self.static_cache else {
            return Err(E_INVALIDARG.into());
        };
        unsafe {
            if self.chrome.is_some() && self.ready {
                for &r in dirty_rects {
                    let b = self.crop(r, 2.0);
                    if b.right > b.left && b.bottom > b.top {
                        self.commands.CopySubresourceRegion(
                            &self.back,
                            0,
                            b.left,
                            b.top,
                            0,
                            &cache.pixels,
                            0,
                            Some(&b),
                        );
                    }
                }
            } else {
                self.commands.CopyResource(&self.back, &cache.pixels);
            }
        }
        Ok(())
    }
}
