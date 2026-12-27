// 按需读回截图或分层窗静态面板，逐行剔除 GPU 对齐填充。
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
    read_pixels(device, ctx, buffer, desc, &mut bmp)?;
    Ok(bmp)
}

fn read_pixels(
    device: &ID3D11Device,
    ctx: &ID3D11DeviceContext,
    buffer: &ID3D11Texture2D,
    mut desc: D3D11_TEXTURE2D_DESC,
    bytes: &mut Vec<u8>,
) -> Result<()> {
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    let stride = desc.Width * 4;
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
            bytes.extend_from_slice(std::slice::from_raw_parts(row, stride as usize));
        }
        ctx.Unmap(&staging, 0);
    }
    Ok(())
}

impl super::Gpu {
    pub(crate) fn layered_panel(
        width: u32,
        height: u32,
        dpi: u32,
        rect: crate::paint::Rect,
        radius: f32,
        light: bool,
    ) -> Result<Vec<u8>> {
        use crate::{
            glass::Variant,
            paint::{rgba, workspace_color},
            window_rect::FrameLayout,
        };

        // 独立窗没有宿主内容，冻结主界面的空白工作区作为取景源，保留透明圆角和真实投影。
        let layout = FrameLayout::new(width, height, dpi, true, true);
        let mut gpu = Self::with_target(None, layout)?;
        gpu.set_theme(light);
        gpu.begin();
        unsafe { gpu.dc.Clear(Some(&rgba(workspace_color(light), 1.))) };
        gpu.capture_backdrop(rect)?;
        unsafe { gpu.dc.Clear(Some(&rgba(0, 0.))) };
        gpu.surface(rect, radius, light, 1., Variant::Panel, 0.)?;
        unsafe { gpu.dc.EndDraw(None, None)? };
        gpu.in_d2d.set(false);
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { gpu.back.GetDesc(&mut desc) };
        let mut bytes = Vec::with_capacity((width * height * 4) as usize);
        read_pixels(&gpu.device, &gpu.commands, &gpu.back, desc, &mut bytes)?;
        Ok(bytes)
    }
}
