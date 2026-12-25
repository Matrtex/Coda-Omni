// 液态玻璃光学常量缓冲布局、半分辨率等效高斯核生成与 256×256 银盐微粒纹理构建。
use super::SAMPLE;
use crate::glass::{grain, Lens};
use windows::{
    core::{Error, Result},
    Win32::Graphics::{Direct3D11::*, Dxgi::Common::DXGI_FORMAT_R8G8_UNORM},
};

pub(super) const PAIRS: usize = 132;

#[repr(C)]
pub(super) struct Optics {
    pub lens: Lens,
    pub origin: [f32; 2],
    pub inverse_texture: [f32; 2],
    pub span: [f32; 2],
    pub color_pairs: u32,
    pub shadow_pairs: u32,
    pub blur_scale: [f32; 2],
    pub blur_span: [f32; 2],
    pub palette: [[f32; 4]; 13],
    pub weights: [[f32; 4]; PAIRS],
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

// 与 WPF BlurEffect 的整数设备半径一致，双线性采样把相邻两点合并为一次纹理读取。
#[cfg(test)]
fn kernel(weights: &mut [[f32; 4]; PAIRS], offset: usize, radius: f32) -> u32 {
    if radius <= 0.0 {
        return 0;
    }
    let r = (radius as usize).clamp(1, PAIRS - 1);
    let sigma = r as f32 / 3.0;
    fill_gaussian_pairs(weights, offset, r, sigma)
}

// 半分辨率 2×2 盒滤下采样后保留等效连续标准差的高斯卷积核，采样数减半且像素数减为 1/4。
pub(super) fn kernel_downsampled(
    weights: &mut [[f32; 4]; PAIRS],
    offset: usize,
    radius: f32,
) -> u32 {
    if radius <= 0.0 {
        return 0;
    }
    let r_full = (radius as usize).max(1) as f32;
    let sigma_full = r_full / 3.0;
    let var_half = (sigma_full * sigma_full - 0.25).max(0.04) * 0.25;
    let sigma = var_half.sqrt();
    let r = (sigma * 3.0).ceil().clamp(1.0, (PAIRS - 1) as f32) as usize;
    fill_gaussian_pairs(weights, offset, r, sigma)
}

fn fill_gaussian_pairs(
    weights: &mut [[f32; 4]; PAIRS],
    offset: usize,
    r: usize,
    sigma: f32,
) -> u32 {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optical_buffer_matches_shader_layout() {
        assert_eq!(std::mem::size_of::<Lens>(), 8 * 16);
        assert_eq!(std::mem::size_of::<Optics>(), (24 + PAIRS) * 16);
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
