// 按表面可见矩形复用中间纹理，将高斯取景和投影分别写入颜色与透明度通道。
use super::*;
use crate::glass::{backdrop, grain, standalone, Lens, Variant};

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
            let width = w.next_multiple_of(64).max(old_w).min(gpu.width);
            let height = h.next_multiple_of(64).max(old_h).min(gpu.height);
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

pub(super) fn grain_map(device: &ID3D11Device) -> Result<ID3D11ShaderResourceView> {
    let noise = grain();
    let desc = D3D11_TEXTURE2D_DESC {
        Width: 256,
        Height: 256,
        ArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT_R8G8_UNORM,
        SampleDesc: SAMPLE,
        Usage: D3D11_USAGE_IMMUTABLE,
        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
        ..Default::default()
    };
    let init = D3D11_SUBRESOURCE_DATA {
        pSysMem: noise.as_ptr().cast(),
        SysMemPitch: 512,
        SysMemSlicePitch: 0,
    };
    unsafe {
        let mut texture = None;
        device.CreateTexture2D(&desc, Some(&init), Some(&mut texture))?;
        let mut view = None;
        device.CreateShaderResourceView(
            &texture.ok_or_else(Error::empty)?,
            None,
            Some(&mut view),
        )?;
        view.ok_or_else(Error::empty)
    }
}

const PAIRS: usize = 132;

#[repr(C)]
pub(super) struct Optics {
    lens: Lens,
    origin: [f32; 2],
    inverse_texture: [f32; 2],
    span: [f32; 2],
    color_pairs: u32,
    shadow_pairs: u32,
    palette: [[f32; 4]; 13],
    weights: [[f32; 4]; PAIRS],
}

// 与 WPF BlurEffect 的整数设备半径一致，双线性采样把相邻两点合并为一次纹理读取。
fn kernel(weights: &mut [[f32; 4]; PAIRS], offset: usize, radius: f32) -> u32 {
    if radius <= 0.0 {
        return 0;
    }
    let r = (radius as usize).clamp(1, PAIRS - 1);
    kernel_with_sigma(weights, offset, r, r as f32 / 3.0)
}

// 半分辨率模糊按连续标准差建核，避免奇数半径除以 2 被整数截断后偏锐。
fn kernel_downsampled(weights: &mut [[f32; 4]; PAIRS], offset: usize, full_radius: f32, ds: f32) -> u32 {
    if full_radius <= 0.0 {
        return 0;
    }
    let scaled = full_radius / ds;
    let r = (scaled.ceil() as usize).clamp(1, PAIRS - 1);
    kernel_with_sigma(weights, offset, r, scaled / 3.0)
}

fn kernel_with_sigma(weights: &mut [[f32; 4]; PAIRS], offset: usize, r: usize, sigma: f32) -> u32 {
    let sample = |i: f32| (-0.5 * (i / sigma).powi(2)).exp();
    let mut sum = 0.0;
    for (i, pair) in weights[..=r].iter_mut().enumerate() {
        let x = (2 * i) as f32 - r as f32;
        let a = sample(x);
        let b = if i == r { 0.0 } else { sample(x + 1.0) };
        pair[offset] = x + b / (a + b);
        pair[offset + 1] = a + b;
        sum += a + b;
    }
    for pair in &mut weights[..=r] {
        pair[offset + 1] /= sum;
    }
    (r + 1) as u32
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
        if area.left >= area.right || area.top >= area.bottom {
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
            self.dc.BeginDraw();
        }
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

    fn crop(&self, rect: D2D_RECT_F, pad: f32) -> D3D11_BOX {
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
        let mut width = source.right - source.left;
        let mut height = source.bottom - source.top;
        if width == 0 || height == 0 {
            return Ok(());
        }
        let color_radius = blur.floor() * self.scale;
        let needs_blur = color_radius > 0.0;
        // 含背景模糊时尝试对齐偶数区域并降到半分辨率，减少约 8 倍模糊带宽；无背景模糊跳过离屏模糊。
        let mut downsample = 1u32;
        if needs_blur && width >= 2 && height >= 2 && self.width >= 2 && self.height >= 2 {
            let mut even = source;
            if width % 2 == 1 {
                if even.right < self.width {
                    even.right += 1;
                } else if even.left > 0 {
                    even.left -= 1;
                }
            }
            if height % 2 == 1 {
                if even.bottom < self.height {
                    even.bottom += 1;
                } else if even.top > 0 {
                    even.top -= 1;
                }
            }
            let (ew, eh) = (even.right - even.left, even.bottom - even.top);
            let covers_even = self
                .backdrop
                .as_ref()
                .filter(|b| b.covers(&source))
                .is_none_or(|b| b.covers(&even));
            if ew % 2 == 0 && eh % 2 == 0 && covers_even {
                source = even;
                width = ew;
                height = eh;
                downsample = 2;
            }
        }
        let (blur_w, blur_h) = (width / downsample, height / downsample);
        if needs_blur {
            Scratch::fit(self, blur_w, blur_h)?;
        }
        let (backdrop, origin) = self
            .backdrop
            .as_ref()
            .filter(|b| droplet.is_none() && needs_blur && b.covers(&source))
            .map_or((&self.scene, [0., 0.]), |b| {
                (&b.image, [b.region.left as f32, b.region.top as f32])
            });
        let shadow_sigma_dip = if lens.shadow[0] > 0.0 {
            (lens.shadow[0] * self.scale).floor().max(1.0) / 3.0 * self.scale.recip()
        } else {
            0.0
        };
        let params = Effect {
            backdrop_origin: origin,
            extent: self.extent(),
            dip_per_pixel: self.scale.recip(),
            light: u8::from(light) as f32,
            center: [rect.left + w * 0.5, rect.top + h * 0.5],
            half_size: [w * 0.5, h * 0.5],
            radius: lens.params[5][0],
            fade: opacity.min(1.0),
            // 先在控件自己的像素网格内取整，再投回窗口，保留居中布局的半像素。
            // phase.z 存模糊下采样倍率，phase.w 存解析阴影高斯标准差（DIP）。
            phase: [
                (bounds.left * self.scale).rem_euclid(1.),
                (bounds.top * self.scale).rem_euclid(1.),
                downsample as f32,
                shadow_sigma_dip,
            ],
            orb_rect,
            orb_meta,
        };
        let mut weights = [[0.0; 4]; PAIRS];
        let (color_pairs, shadow_pairs, inv_tex, span) = if needs_blur {
            let scratch = self.scratch.as_ref().ok_or_else(Error::empty)?;
            let ds = downsample as f32;
            let (cp, sp) = if downsample > 1 {
                (
                    kernel_downsampled(&mut weights, 0, color_radius, ds),
                    kernel_downsampled(&mut weights, 2, (lens.shadow[0] * self.scale).floor(), ds),
                )
            } else {
                (
                    kernel(&mut weights, 0, color_radius),
                    kernel(&mut weights, 2, lens.shadow[0] * self.scale),
                )
            };
            (
                cp,
                sp,
                [1.0 / scratch.width as f32, 1.0 / scratch.height as f32],
                [blur_w as f32, blur_h as f32],
            )
        } else {
            (0, 0, [1.0, 1.0], [width as f32, height as f32])
        };
        let optics = Optics {
            origin: [source.left as f32, source.top as f32],
            inverse_texture: inv_tex,
            span,
            color_pairs,
            shadow_pairs,
            palette: standalone(light).palette(),
            weights,
            lens,
        };
        let output = D3D11_VIEWPORT {
            TopLeftX: optics.origin[0],
            TopLeftY: optics.origin[1],
            Width: width as f32,
            Height: height as f32,
            MaxDepth: 1.0,
            ..Default::default()
        };
        // 背景截取在阴影绘制之前，避免玻璃把自身投影或上一帧的前景文字再次取样。
        unsafe {
            self.dc.EndDraw(None, None)?;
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
        self.effects.bind_optics(&self.commands, &optics);
        if needs_blur {
            let scratch = self.scratch.as_ref().ok_or_else(Error::empty)?;
            let local = D3D11_VIEWPORT {
                Width: blur_w as f32,
                Height: blur_h as f32,
                MaxDepth: 1.0,
                ..Default::default()
            };
            let draw = |target, pass, viewport| {
                let input = if matches!(pass, Pass::Prepare) {
                    backdrop
                } else {
                    &self.scene
                };
                self.effects
                    .draw(&self.commands, target, input, pass, viewport, &params)
            };
            draw(&scratch.first.target, Pass::Prepare, local);
            draw(
                &scratch.second.target,
                Pass::Horizontal(&scratch.first.texture),
                local,
            );
            draw(
                &scratch.first.target,
                Pass::Vertical(&scratch.second.texture),
                local,
            );
            draw(
                &self.target,
                Pass::Glass(Some(&scratch.first.texture)),
                output,
            );
        } else {
            self.effects.draw(
                &self.commands,
                &self.target,
                &self.scene,
                Pass::Glass(None),
                output,
                &params,
            );
        }
        unsafe {
            self.dc.BeginDraw();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optical_buffer_matches_shader_layout() {
        assert_eq!(std::mem::size_of::<Lens>(), 8 * 16);
        assert_eq!(std::mem::size_of::<Optics>(), (23 + PAIRS) * 16);
    }

    #[test]
    fn gaussian_matches_wpf_step_response() {
        // WPF RenderTargetBitmap 在 96 DPI 下的半平面白阶跃，依次取边界首像素及向内第 2、4、6 像素。
        for (radius, expected) in [
            (10.0, [143, 197, 233, 249]),
            (11.5, [141, 192, 227, 246]),
            (26.0, [133, 156, 178, 197]),
        ] {
            let mut weights = [[0.0; 4]; PAIRS];
            let count = kernel(&mut weights, 0, radius) as usize;
            for (index, value) in expected.into_iter().enumerate() {
                let real: f32 = weights[..count]
                    .iter()
                    .map(|[offset, weight, _, _]| {
                        weight * (index as f32 * 2.0 + offset + 1.0).clamp(0.0, 1.0)
                    })
                    .sum();
                assert!((real * 255.0 - value as f32).abs() < 1.1);
            }
        }
    }
}
