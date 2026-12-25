// 仅应显式截图请求读回目标纹理，逐行剔除 GPU 对齐填充并保存为自上而下的 BMP。
use windows::{
    core::{Error, Result},
    Win32::Graphics::Direct3D11::*,
};

pub(super) fn bmp(
    device: &ID3D11Device,
    ctx: &ID3D11DeviceContext,
    buffer: &ID3D11Texture2D,
) -> Result<Vec<u8>> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { buffer.GetDesc(&mut desc) };
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;

    let stride = desc.Width * 4;
    let size = stride * desc.Height;
    let mut bmp = Vec::with_capacity(54 + size as usize);
    bmp.extend_from_slice(b"BM");
    for value in [
        54 + size,
        0,
        54,
        40,
        desc.Width,
        desc.Height.wrapping_neg(),
        (32 << 16) | 1,
        0,
        size,
        0,
        0,
        0,
        0,
    ] {
        bmp.extend_from_slice(&value.to_le_bytes());
    }
    unsafe {
        let mut staging = None;
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
        let staging = staging.ok_or_else(Error::empty)?;
        ctx.CopyResource(&staging, buffer);
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
        // 成功映射的 BGRA 纹理在 Unmap 前有效，每行至少宽度乘以四字节。
        for y in 0..desc.Height {
            let row = mapped
                .pData
                .cast::<u8>()
                .add(y as usize * mapped.RowPitch as usize);
            bmp.extend_from_slice(std::slice::from_raw_parts(row, stride as usize));
        }
        ctx.Unmap(&staging, 0);
    }
    Ok(bmp)
}
