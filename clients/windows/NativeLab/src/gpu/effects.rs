// 在 D2D 提交间隙按需惰性构建预编译 DXBC 着色器、银盐微粒与常量缓冲，零启动期编译抖动。
use super::{
    optics::{grain_map, Optics},
    Snapshot, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use std::{cell::OnceCell, mem::size_of};
use windows::{
    core::{Error, Result},
    Win32::Graphics::Direct3D11::*,
};

#[repr(C)]
#[derive(Default)]
pub(super) struct Effect {
    pub extent: [f32; 2],
    pub dip_per_pixel: f32,
    pub light: f32,
    pub center: [f32; 2],
    pub half_size: [f32; 2],
    pub radius: f32,
    pub fade: f32,
    pub backdrop_origin: [f32; 2],
    pub phase: [f32; 4],
    pub orb_rect: [f32; 4],
    pub orb_meta: [f32; 4],
}

impl Effect {
    pub fn wave(
        extent: [f32; 2],
        dip_per_pixel: f32,
        center: [f32; 2],
        k: f32,
        light: bool,
    ) -> Self {
        let [x, y] = center;
        let maximum = x.max(extent[0] - x).hypot(y.max(extent[1] - y)) + 160.0;
        let radius = ((1.0 - (1.0 - k).powf(2.45)) * maximum).max(2.0);
        let fade = (1.0 - k).powf(0.62) * (k * 14.0 + 0.35).min(1.0);
        let (s2, c2) = (0.780 * k * 2.8 + 0.55).sin_cos();
        let (s3, c3) = (0.780 * k * 3.6 + 1.65).sin_cos();
        let phase = [
            0.56 * 56.0 * c2,
            0.56 * 56.0 * s2,
            0.44 * 56.0 * c3,
            -0.44 * 56.0 * s3,
        ];
        Self {
            extent,
            dip_per_pixel,
            light: u8::from(light) as f32,
            center,
            radius,
            fade,
            phase,
            ..Default::default()
        }
    }
}

pub(super) enum Pass<'a> {
    Wave(&'a Snapshot),
    Prepare,
    Horizontal(&'a Snapshot),
    Vertical(&'a Snapshot),
    Glass(Option<&'a Snapshot>),
    GlassBlend {
        blur: &'a Snapshot,
        shadow: Option<&'a Snapshot>,
    },
    Chrome,
}

pub(super) struct Effects {
    device: ID3D11Device,
    prepare: OnceCell<ID3D11PixelShader>,
    horizontal: OnceCell<ID3D11PixelShader>,
    vertical: OnceCell<ID3D11PixelShader>,
    grain: OnceCell<ID3D11ShaderResourceView>,
    optics: ID3D11Buffer,
    triangle: OnceCell<ID3D11VertexShader>,
    glass: OnceCell<ID3D11PixelShader>,
    glass_blend: OnceCell<ID3D11PixelShader>,
    chrome: OnceCell<ID3D11PixelShader>,
    premul_blend: OnceCell<ID3D11BlendState>,
    layered: bool,
    wave: OnceCell<ID3D11PixelShader>,
    sampler: ID3D11SamplerState,
    constants: ID3D11Buffer,
}

impl Effects {
    pub fn new(device: &ID3D11Device, layered: bool) -> Result<Self> {
        unsafe {
            let desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                ComparisonFunc: D3D11_COMPARISON_NEVER,
                MaxAnisotropy: 1,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&desc, Some(&mut sampler))?;
            let buffer = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Effect>() as u32,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                ..Default::default()
            };
            let mut constants = None;
            device.CreateBuffer(&buffer, None, Some(&mut constants))?;
            let mut optics = None;
            device.CreateBuffer(
                &D3D11_BUFFER_DESC {
                    ByteWidth: size_of::<Optics>() as u32,
                    ..buffer
                },
                None,
                Some(&mut optics),
            )?;
            Ok(Self {
                device: device.clone(),
                layered,
                prepare: OnceCell::new(),
                horizontal: OnceCell::new(),
                vertical: OnceCell::new(),
                grain: OnceCell::new(),
                optics: optics.ok_or_else(Error::empty)?,
                triangle: OnceCell::new(),
                wave: OnceCell::new(),
                glass: OnceCell::new(),
                glass_blend: OnceCell::new(),
                chrome: OnceCell::new(),
                premul_blend: OnceCell::new(),
                sampler: sampler.ok_or_else(Error::empty)?,
                constants: constants.ok_or_else(Error::empty)?,
            })
        }
    }

    fn vertex_shader(&self) -> Result<&ID3D11VertexShader> {
        if let Some(vs) = self.triangle.get() {
            return Ok(vs);
        }
        let code = include_bytes!(concat!(env!("OUT_DIR"), "/screen.cso"));
        let mut vs = None;
        unsafe {
            self.device.CreateVertexShader(code, None, Some(&mut vs))?;
        }
        let vs = vs.ok_or_else(Error::empty)?;
        let _ = self.triangle.set(vs);
        Ok(self.triangle.get().expect("triangle shader initialized"))
    }

    fn pixel_shader<'a>(
        &'a self,
        slot: &'a OnceCell<ID3D11PixelShader>,
        code: &[u8],
    ) -> Result<&'a ID3D11PixelShader> {
        if let Some(ps) = slot.get() {
            return Ok(ps);
        }
        let mut ps = None;
        unsafe {
            self.device.CreatePixelShader(code, None, Some(&mut ps))?;
        }
        let ps = ps.ok_or_else(Error::empty)?;
        let _ = slot.set(ps);
        Ok(slot.get().expect("pixel shader initialized"))
    }

    fn grain_view(&self) -> Result<&ID3D11ShaderResourceView> {
        if let Some(g) = self.grain.get() {
            return Ok(g);
        }
        let g = grain_map(&self.device)?;
        let _ = self.grain.set(g);
        Ok(self.grain.get().expect("grain map initialized"))
    }

    fn blend_state(&self) -> Result<&ID3D11BlendState> {
        if let Some(b) = self.premul_blend.get() {
            return Ok(b);
        }
        let mut blend_desc = D3D11_BLEND_DESC::default();
        blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
            BlendEnable: true.into(),
            SrcBlend: D3D11_BLEND_ONE,
            DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
            BlendOp: D3D11_BLEND_OP_ADD,
            SrcBlendAlpha: D3D11_BLEND_ZERO,
            DestBlendAlpha: D3D11_BLEND_ONE,
            BlendOpAlpha: D3D11_BLEND_OP_ADD,
            RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
        };
        // 主窗口保留底图的 alpha，透明分层窗还要写入面板及阴影的覆盖率。
        if self.layered {
            blend_desc.RenderTarget[0].SrcBlendAlpha = D3D11_BLEND_ONE;
            blend_desc.RenderTarget[0].DestBlendAlpha = D3D11_BLEND_INV_SRC_ALPHA;
        }
        let mut state = None;
        unsafe {
            self.device.CreateBlendState(&blend_desc, Some(&mut state))?;
        }
        let state = state.ok_or_else(Error::empty)?;
        let _ = self.premul_blend.set(state);
        Ok(self.premul_blend.get().expect("blend state initialized"))
    }

    pub fn bind_optics(&self, ctx: &ID3D11DeviceContext, optics: &Optics) {
        unsafe {
            ctx.UpdateSubresource(
                &self.optics,
                0,
                None,
                std::ptr::from_ref(optics).cast(),
                0,
                0,
            );
        }
    }

    pub fn draw(
        &self,
        ctx: &ID3D11DeviceContext,
        target: &ID3D11RenderTargetView,
        scene: Option<&ID3D11ShaderResourceView>,
        pass: Pass,
        viewport: D3D11_VIEWPORT,
        effect: &Effect,
    ) -> Result<()> {
        let (shader, t0, t1, blended, need_grain) = match pass {
            Pass::Wave(old) => (
                self.pixel_shader(&self.wave, include_bytes!(concat!(env!("OUT_DIR"), "/wave.cso")))?,
                scene.cloned(),
                Some(old.view.clone()),
                false,
                false,
            ),
            Pass::Prepare => (
                self.pixel_shader(
                    &self.prepare,
                    include_bytes!(concat!(env!("OUT_DIR"), "/prepare.cso")),
                )?,
                scene.cloned(),
                None,
                false,
                false,
            ),
            Pass::Horizontal(texture) => (
                self.pixel_shader(
                    &self.horizontal,
                    include_bytes!(concat!(env!("OUT_DIR"), "/horizontal.cso")),
                )?,
                None,
                Some(texture.view.clone()),
                false,
                false,
            ),
            Pass::Vertical(texture) => (
                self.pixel_shader(
                    &self.vertical,
                    include_bytes!(concat!(env!("OUT_DIR"), "/vertical.cso")),
                )?,
                None,
                Some(texture.view.clone()),
                false,
                false,
            ),
            Pass::Glass(texture) => (
                self.pixel_shader(&self.glass, include_bytes!(concat!(env!("OUT_DIR"), "/glass.cso")))?,
                scene.cloned(),
                texture.map(|s| s.view.clone()),
                false,
                true,
            ),
            Pass::GlassBlend { blur, shadow } => (
                self.pixel_shader(
                    &self.glass_blend,
                    include_bytes!(concat!(env!("OUT_DIR"), "/glass_blend.cso")),
                )?,
                shadow.map(|s| s.view.clone()),
                Some(blur.view.clone()),
                true,
                true,
            ),
            Pass::Chrome => (
                self.pixel_shader(&self.chrome, include_bytes!(concat!(env!("OUT_DIR"), "/chrome.cso")))?,
                scene.cloned(),
                None,
                false,
                false,
            ),
        };
        let vs = self.vertex_shader()?;
        let t2 = if need_grain {
            Some(self.grain_view()?.clone())
        } else {
            None
        };
        let blend = if blended {
            Some(self.blend_state()?)
        } else {
            None
        };
        let views = [t0, t1, t2];
        unsafe {
            if matches!(
                pass,
                Pass::Prepare
                    | Pass::Wave(_)
                    | Pass::Glass(_)
                    | Pass::GlassBlend { .. }
                    | Pass::Chrome
            ) {
                ctx.UpdateSubresource(
                    &self.constants,
                    0,
                    None,
                    std::ptr::from_ref(effect).cast(),
                    0,
                    0,
                );
            }
            ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.VSSetShader(vs, None);
            ctx.PSSetShader(shader, None);
            ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            ctx.PSSetConstantBuffers(
                0,
                Some(&[Some(self.constants.clone()), Some(self.optics.clone())]),
            );
            ctx.PSSetShaderResources(0, Some(&views));
            ctx.RSSetViewports(Some(&[viewport]));
            ctx.OMSetBlendState(blend, None, 0xffff_ffff);
            ctx.OMSetRenderTargets(Some(&[Some(target.clone())]), None);
            ctx.Draw(3, 0);
            ctx.PSSetShaderResources(0, Some(&[None, None, None]));
            ctx.OMSetRenderTargets(None, None);
            if blended {
                ctx.OMSetBlendState(None, None, 0xffff_ffff);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wave_covers_corners_and_fades_out() {
        assert_eq!(size_of::<Effect>(), 96);
        assert_eq!(Effect::default().orb_meta, [0.0; 4]);
        for p in [[0.0, 0.0], [1300.0, 840.0], [1100.0, 25.0], [650.0, 420.0]] {
            let wave = |k| Effect::wave([1300.0, 840.0], 0.5, p, k, true);
            let end = wave(1.0);
            assert_eq!(end.fade, 0.0);
            for x in [0.0, 1300.0] {
                for y in [0.0, 840.0] {
                    assert!(end.radius > (p[0] - x).hypot(p[1] - y) + 56.0);
                }
            }
            for i in 1..=100 {
                assert!(wave(i as f32 / 100.0).radius >= wave((i - 1) as f32 / 100.0).radius);
            }
        }
    }
}
