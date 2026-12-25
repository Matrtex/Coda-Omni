// 按表面可见矩形复用中间纹理与区域模糊/固定阴影缓存，带外壳画布直读 SRV 并以预乘混合消除拷贝。
use super::{
    blur_cache::{BlurCacheKey, ShadowCacheKey},
    eco,
    optics::{kernel_downsampled, Optics, PAIRS},
    *,
};
use crate::glass::{backdrop, standalone, Lens, Variant};

struct Layer {
    texture: Snapshot,
    target: ID3D11RenderTargetView,
}

impl Layer {
    fn new(device: &ID3D11Device, w: u32, h: u32) -> Result<Self> {
        let texture = Snapshot::create(device, w, h, D3D11_BIND_RENDER_TARGET)?;
        let mut view = None;
        unsafe {
            device.CreateRenderTargetView(&texture.pixels, None, Some(&mut view))?;
        }
        Ok(Self {
            texture,
            target: view.ok_or_else(Error::empty)?,
        })
    }
}

pub(super) struct Scratch {
    width: u32,
    height: u32,
    first: Layer,
    second: Layer,
}

impl Scratch {
    fn fit(gpu: &mut Gpu, w: u32, h: u32) -> Result<()> {
        let (old_w, old_h) = gpu.scratch.as_ref().map_or((0, 0), |s| (s.width, s.height));
        if old_w < w || old_h < h {
            let max_w = gpu.width.div_ceil(2).max(w);
            let max_h = gpu.height.div_ceil(2).max(h);
            let width = w.next_multiple_of(64).max(old_w).min(max_w);
            let height = h.next_multiple_of(64).max(old_h).min(max_h);
            gpu.scratch = Some(Self {
                width,
                height,
                first: Layer::new(&gpu.device, width, height)?,
                second: Layer::new(&gpu.device, width, height)?,
            });
        }
        Ok(())
    }
}

pub(super) struct Backdrop {
    image: Snapshot,
    region: D3D11_BOX,
    capacity: [u32; 2],
    enabled: bool,
    used: bool,
}

impl Backdrop {
    fn covers(&self, area: &D3D11_BOX) -> bool {
        self.enabled
            && self.region.left <= area.left
            && self.region.right >= area.right
            && self.region.top <= area.top
            && self.region.bottom >= area.bottom
    }
}

impl Gpu {
    // 只冻结指定源中需要的部分。真实表面仍与此刻的屏幕混合，避免把前景内容错误回滚。
    pub fn capture_backdrop(&mut self, area: D2D_RECT_F) -> Result<()> {
        self.clear_backdrop();
        if self.eco_glass || area.left >= area.right || area.top >= area.bottom {
            return Ok(());
        }
        let region = self.crop(area, 36.0);
        let (w, h) = (region.right - region.left, region.bottom - region.top);
        if w == 0 || h == 0 {
            return Ok(());
        }
        if self
            .backdrop
            .as_ref()
            .is_none_or(|b| b.capacity[0] < w || b.capacity[1] < h)
        {
            let capacity = [
                w.next_multiple_of(64).min(self.width),
                h.next_multiple_of(64).min(self.height),
            ];
            let image = Snapshot::new(&self.device, capacity[0], capacity[1])?;
            self.backdrop = Some(Backdrop {
                image,
                region,
                capacity,
                enabled: false,
                used: false,
            });
        }
        let current = self.backdrop.as_mut().ok_or_else(Error::empty)?;
        current.region = region;
        current.enabled = true;
        current.used = true;
        unsafe {
            self.dc.EndDraw(None, None)?;
            self.in_d2d.set(false);
            if let Some(p) = &self.profiler { p.begin_stage(GpuStage::GlassPrepare, false); }
            self.commands.CopySubresourceRegion(
                &current.image.pixels,
                0,
                0,
                0,
                0,
                &self.back,
                0,
                Some(&region),
            );
            if let Some(p) = &self.profiler { p.end_stage(GpuStage::GlassPrepare, false); }
            self.dc.BeginDraw();
            self.in_d2d.set(true);
        }
        self.frame_stats.interop_boundaries += 1;
        self.frame_stats.regional_copies += 1;
        self.frame_stats.copy_bytes += u64::from(w) * u64::from(h) * 4;
        Ok(())
    }

    pub fn clear_backdrop(&mut self) {
        if let Some(b) = &mut self.backdrop {
            b.enabled = false;
        }
    }

    pub(super) fn end_backdrop_frame(&mut self) {
        if let Some(b) = &mut self.backdrop {
            if b.used {
                b.used = false;
                b.enabled = false;
            } else {
                self.backdrop = None;
            }
        }
    }

    pub(super) fn crop(&self, rect: D2D_RECT_F, pad: f32) -> D3D11_BOX {
        let x = |v: f32| (v * self.scale).clamp(0.0, self.width as f32);
        let y = |v: f32| (v * self.scale).clamp(0.0, self.height as f32);
        D3D11_BOX {
            left: x(rect.left - pad).floor() as u32,
            top: y(rect.top - pad).floor() as u32,
            right: x(rect.right + pad).ceil() as u32,
            bottom: y(rect.bottom + pad).ceil() as u32,
            front: 0,
            back: 1,
        }
    }

    // 和 D2D 的 BeginDraw/EndDraw 成对交接，调用点必须先平衡图层和剪裁栈。
    pub fn surface(
        &mut self,
        rect: D2D_RECT_F,
        radius: f32,
        light: bool,
        opacity: f32,
        variant: Variant,
        press: f32,
    ) -> Result<()> {
        self.render_surface(rect, radius, None, light, opacity, variant, press)
    }

    /// 单次局部模糊 + 统一深浅液态玻璃通道合成黏性水珠（主浮层 + 触发点凝结微珠 + 解析平滑液颈）。
    #[allow(clippy::too_many_arguments)]
    pub fn droplet_surface(
        &mut self,
        panel: D2D_RECT_F,
        panel_radius: f32,
        orb: D2D_RECT_F,
        orb_radius: f32,
        smooth_k: f32,
        light: bool,
        opacity: f32,
        variant: Variant,
        press: f32,
    ) -> Result<()> {
        let (ow, oh) = (orb.right - orb.left, orb.bottom - orb.top);
        if ow <= 0.0 || oh <= 0.0 {
            return self.surface(panel, panel_radius, light, opacity, variant, press);
        }
        let r = orb_radius.min(ow.min(oh) * 0.5).max(0.0);
        let orb_rect = [
            orb.left + ow * 0.5,
            orb.top + oh * 0.5,
            ow * 0.5,
            oh * 0.5,
        ];
        let orb_meta = [r, smooth_k.max(0.0), 1.0, 0.0];
        self.render_surface(
            panel,
            panel_radius,
            Some((orb, orb_rect, orb_meta)),
            light,
            opacity,
            variant,
            press,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_surface(
        &mut self,
        rect: D2D_RECT_F,
        radius: f32,
        droplet: Option<(D2D_RECT_F, [f32; 4], [f32; 4])>,
        light: bool,
        opacity: f32,
        variant: Variant,
        press: f32,
    ) -> Result<()> {
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if opacity <= 0.0 || w <= 0.0 || h <= 0.0 {
            return Ok(());
        }
        if self.eco_glass {
            self.profile_begin(GpuStage::GlassFinalBlend);
            if let Some((orb, _, orb_meta)) = droplet {
                eco::draw(&self.dc, orb, orb_meta[0], light, opacity, variant, press)?;
            }
            let r = eco::draw(&self.dc, rect, radius, light, opacity, variant, press);
            self.profile_end(GpuStage::GlassFinalBlend);
            return r;
        }
        let (bounds, orb_rect, orb_meta) = if let Some((orb, o_rect, o_meta)) = droplet {
            (
                D2D_RECT_F {
                    left: rect.left.min(orb.left),
                    top: rect.top.min(orb.top),
                    right: rect.right.max(orb.right),
                    bottom: rect.bottom.max(orb.bottom),
                },
                o_rect,
                o_meta,
            )
        } else {
            (rect, [0.0; 4], [0.0; 4])
        };
        let lens = Lens::new([w, h], radius, light, variant, press);
        let (blur, bleed) = backdrop(light, variant);
        let pad = bleed.max(lens.shadow[0] + lens.shadow[1] + 1.0);
        let mut source = self.crop(bounds, pad);
        if blur > 0.0 {
            source.left &= !1;
            source.top &= !1;
            source.right = source.right.next_multiple_of(2).min(self.width);
            source.bottom = source.bottom.next_multiple_of(2).min(self.height);
        }
        let width = source.right.saturating_sub(source.left);
        let height = source.bottom.saturating_sub(source.top);
        if width == 0 || height == 0 {
            return Ok(());
        }
        self.max_surface_right_px = self.max_surface_right_px.max(source.right);

        let origin = self
            .backdrop
            .as_ref()
            .filter(|b| droplet.is_none() && blur > 0.0 && b.covers(&source))
            .map_or([0., 0.], |b| [b.region.left as f32, b.region.top as f32]);
        let mut params = Effect {
            backdrop_origin: origin,
            extent: self.extent(),
            dip_per_pixel: self.scale.recip(),
            light: u8::from(light) as f32,
            center: [rect.left + w * 0.5, rect.top + h * 0.5],
            half_size: [w * 0.5, h * 0.5],
            radius: lens.params[5][0],
            fade: opacity.min(1.0),
            phase: [
                (bounds.left * self.scale).rem_euclid(1.),
                (bounds.top * self.scale).rem_euclid(1.),
                0.0,
                0.0,
            ],
            orb_rect,
            orb_meta,
        };
        let output = D3D11_VIEWPORT {
            TopLeftX: source.left as f32,
            TopLeftY: source.top as f32,
            Width: width as f32,
            Height: height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };

        // 无实时背景模糊的表面（Standalone / FeatheredNav）直接跳过三道离屏模糊，使用解析投影单通道合成。
        if blur <= 0.0 {
            let optics = Optics {
                origin: [source.left as f32, source.top as f32],
                inverse_texture: [1.0 / width as f32, 1.0 / height as f32],
                span: [width as f32, height as f32],
                color_pairs: 0,
                shadow_pairs: 0,
                blur_scale: [1.0, 1.0],
                blur_span: [width as f32, height as f32],
                palette: standalone(light).palette(),
                weights: [[0.0; 4]; PAIRS],
                lens,
            };
            unsafe {
                self.dc.EndDraw(None, None)?;
                self.in_d2d.set(false);
                self.profile_begin(GpuStage::GlassPrepare);
                self.commands.CopySubresourceRegion(
                    &self.scene.pixels,
                    0,
                    source.left,
                    source.top,
                    0,
                    &self.back,
                    0,
                    Some(&source),
                );
                self.profile_end(GpuStage::GlassPrepare);
            }
            self.frame_stats.interop_boundaries += 1;
            self.frame_stats.regional_copies += 1;
            self.frame_stats.copy_bytes += u64::from(width) * u64::from(height) * 4;
            self.profile_begin(GpuStage::GlassFinalBlend);
            self.effects.bind_optics(&self.commands, &optics);
            self.effects.draw(
                &self.commands,
                &self.target,
                Some(&self.scene.view),
                Pass::Glass(None),
                output,
                &params,
            )?;
            self.profile_end(GpuStage::GlassFinalBlend);
            self.frame_stats.d3d_draws += 1;
            unsafe {
                self.dc.BeginDraw();
                self.in_d2d.set(true);
            }
            return Ok(());
        }

        let blur_w = width.div_ceil(2).max(1);
        let blur_h = height.div_ceil(2).max(1);
        let shadow_radius = lens.shadow[0];
        let make_optics = |tex_w: u32,
                           tex_h: u32,
                           color_pairs: u32,
                           shadow_pairs: u32,
                           weights: [[f32; 4]; PAIRS]| Optics {
            origin: [source.left as f32, source.top as f32],
            inverse_texture: [1.0 / tex_w as f32, 1.0 / tex_h as f32],
            span: [width as f32, height as f32],
            color_pairs,
            shadow_pairs,
            blur_scale: [0.5, 0.5],
            blur_span: [blur_w as f32, blur_h as f32],
            palette: standalone(light).palette(),
            weights,
            lens,
        };
        let cache_key = droplet.is_none().then(|| {
            BlurCacheKey::new(
                self.backdrop_version,
                &source,
                &rect,
                radius,
                variant,
                light,
                self.eco_glass,
                origin,
            )
        });
        let shadow_key = droplet.is_none().then(|| {
            ShadowCacheKey::new(
                blur_w,
                blur_h,
                w,
                h,
                radius,
                rect.left * self.scale - source.left as f32,
                rect.top * self.scale - source.top as f32,
                variant,
                light,
                self.scale,
            )
        });
        let shadow_cached = shadow_key
            .as_ref()
            .is_some_and(|k| self.shadow_cache.peek(k).is_some());
        let cache_hit = cache_key.as_ref().is_some_and(|k| {
            self.blur_cache
                .peek(k)
                .is_some_and(|e| !e.uses_cached_shadow || shadow_cached)
        });
        let mut weights = [[0.0; 4]; PAIRS];
        let mut scratch_dims = (0u32, 0u32);
        let mut pairs = (0u32, 0u32);
        let mut allocated_key = None;
        if !cache_hit {
            Scratch::fit(self, blur_w, blur_h)?;
            pairs = (
                kernel_downsampled(&mut weights, 0, blur.floor() * self.scale),
                if shadow_cached {
                    0
                } else {
                    kernel_downsampled(&mut weights, 2, shadow_radius * self.scale)
                },
            );
            let s = self.scratch.as_ref().ok_or_else(Error::empty)?;
            scratch_dims = (s.width, s.height);
            if let Some(key) = cache_key {
                let _ = self
                    .blur_cache
                    .allocate(&self.device, key, blur_w, blur_h, shadow_cached)?;
                allocated_key = Some(key);
            }
        }
        let end_res = unsafe { self.dc.EndDraw(None, None) };
        self.in_d2d.set(false);
        if let Err(err) = end_res {
            if let Some(key) = allocated_key {
                self.blur_cache.pop_if_key(&key);
            }
            return Err(err);
        }
        self.frame_stats.interop_boundaries += 1;

        if cache_hit {
            if let Some(cached) = cache_key.as_ref().and_then(|k| self.blur_cache.get(k)) {
                let use_shadow = cached.uses_cached_shadow && shadow_cached;
                if use_shadow {
                    params.orb_meta[3] = 1.0;
                    self.shadow_cache.record_hit();
                    self.frame_stats.shadow_cache_hits += 1;
                }
                let shadow = use_shadow
                    .then(|| shadow_key.as_ref().and_then(|k| self.shadow_cache.peek(k)))
                    .flatten();
                let optics = make_optics(cached.width, cached.height, 1, 0, [[0.0; 4]; PAIRS]);
                if let Some(p) = &self.profiler { p.begin_stage(GpuStage::GlassFinalBlend, false); }
                self.effects.bind_optics(&self.commands, &optics);
                self.effects.draw(
                    &self.commands,
                    &self.target,
                    None,
                    Pass::GlassBlend { blur: &cached.texture, shadow },
                    output,
                    &params,
                )?;
                if let Some(p) = &self.profiler { p.end_stage(GpuStage::GlassFinalBlend, false); }
                self.frame_stats.blur_hits += 1;
                self.frame_stats.d3d_draws += 1;
            }
            unsafe { self.dc.BeginDraw(); self.in_d2d.set(true); }
            return Ok(());
        }

        let (scratch_w, scratch_h) = scratch_dims;
        let mut optics = make_optics(scratch_w, scratch_h, pairs.0, pairs.1, weights);
        let local = D3D11_VIEWPORT {
            Width: blur_w as f32,
            Height: blur_h as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        let use_backdrop = cache_key.is_some()
            && self
                .backdrop
                .as_ref()
                .is_some_and(|b| blur > 0.0 && b.covers(&source));
        if !use_backdrop && self.back_srv.is_none() {
            self.profile_begin(GpuStage::GlassPrepare);
            unsafe {
                self.commands.CopySubresourceRegion(
                    &self.scene.pixels,
                    0,
                    source.left,
                    source.top,
                    0,
                    &self.back,
                    0,
                    Some(&source),
                );
            }
            self.profile_end(GpuStage::GlassPrepare);
            self.frame_stats.regional_copies += 1;
            self.frame_stats.copy_bytes += u64::from(width) * u64::from(height) * 4;
        }
        let prepare_srv = if use_backdrop {
            self.backdrop.as_ref().map(|b| &b.image.view)
        } else if let Some(srv) = self.back_srv.as_ref() {
            Some(srv)
        } else {
            Some(&self.scene.view)
        };
        if let Some(scratch) = self.scratch.as_ref() {
            self.profile_begin(GpuStage::GlassPrepare);
            self.effects.bind_optics(&self.commands, &optics);
            self.effects.draw(
                &self.commands,
                &scratch.first.target,
                prepare_srv,
                Pass::Prepare,
                local,
                &params,
            )?;
            self.profile_end(GpuStage::GlassPrepare);
            self.profile_begin(GpuStage::GlassBlurH);
            self.effects.draw(
                &self.commands,
                &scratch.second.target,
                None,
                Pass::Horizontal(&scratch.first.texture),
                local,
                &params,
            )?;
            self.profile_end(GpuStage::GlassBlurH);
            self.profile_begin(GpuStage::GlassBlurV);
            let final_blur = if let Some(entry) =
                allocated_key.as_ref().and_then(|k| self.blur_cache.peek(k))
            {
                self.effects.draw(
                    &self.commands,
                    &entry.target,
                    None,
                    Pass::Vertical(&scratch.second.texture),
                    local,
                    &params,
                )?;
                if scratch_w != entry.width || scratch_h != entry.height {
                    optics.inverse_texture = [1.0 / entry.width as f32, 1.0 / entry.height as f32];
                    self.effects.bind_optics(&self.commands, &optics);
                }
                &entry.texture
            } else {
                self.effects.draw(
                    &self.commands,
                    &scratch.first.target,
                    None,
                    Pass::Vertical(&scratch.second.texture),
                    local,
                    &params,
                )?;
                &scratch.first.texture
            };
            self.profile_end(GpuStage::GlassBlurV);
            let shadow = if shadow_cached {
                params.orb_meta[3] = 1.0;
                self.shadow_cache.record_hit();
                self.frame_stats.shadow_cache_hits += 1;
                shadow_key.as_ref().and_then(|k| self.shadow_cache.peek(k))
            } else {
                if let Some(sk) = shadow_key {
                    let _ = self.shadow_cache.store_from(
                        &self.device,
                        &self.commands,
                        sk,
                        &final_blur.pixels,
                    );
                }
                None
            };
            self.profile_begin(GpuStage::GlassFinalBlend);
            self.effects.draw(
                &self.commands,
                &self.target,
                None,
                Pass::GlassBlend { blur: final_blur, shadow },
                output,
                &params,
            )?;
            self.profile_end(GpuStage::GlassFinalBlend);
            self.frame_stats.blur_misses += 1;
            self.frame_stats.d3d_draws += 4;
        }
        unsafe { self.dc.BeginDraw(); self.in_d2d.set(true); }
        Ok(())
    }
}
