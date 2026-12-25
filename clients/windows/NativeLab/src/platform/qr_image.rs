// 用户点击后只复制当前二维码的位图，标记为不进入系统剪贴板历史。
use super::*;
use windows::Win32::{
    Graphics::Imaging::CLSID_WICImagingFactory,
    System::{DataExchange::*, Memory::*},
};

struct Transfer(HGLOBAL);
impl Drop for Transfer {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalFree(Some(self.0));
        }
    }
}

impl Transfer {
    unsafe fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let block = Self(GlobalAlloc(GMEM_MOVEABLE, bytes.len()).ok()?);
        let dst = GlobalLock(block.0);
        if dst.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), dst.cast(), bytes.len());
        let _ = GlobalUnlock(block.0);
        Some(block)
    }
    unsafe fn send(self, format: u32) -> Option<()> {
        SetClipboardData(format, Some(HANDLE(self.0 .0))).ok()?;
        std::mem::forget(self);
        Some(())
    }
}

fn dib(pixels: crate::covers::Pixels) -> Option<Vec<u8>> {
    let size = pixels.width;
    if size == 0
        || size > 512
        || pixels.height != size
        || pixels.bgra.len() != (size * size * 4) as usize
    {
        return None;
    }
    // CF_DIB 使用自上而下的 32 位 BGR 位图，透明区域铺白，保留二维码静区。
    let mut bytes = vec![0u8; 40];
    bytes[0..4].copy_from_slice(&40u32.to_le_bytes());
    bytes[4..8].copy_from_slice(&size.to_le_bytes());
    bytes[8..12].copy_from_slice(&(-(size as i32)).to_le_bytes());
    bytes[12..14].copy_from_slice(&1u16.to_le_bytes());
    bytes[14..16].copy_from_slice(&32u16.to_le_bytes());
    bytes.reserve_exact(pixels.bgra.len());
    for px in pixels.bgra.as_chunks::<4>().0 {
        let add = 255 - px[3];
        bytes.extend_from_slice(&[
            px[0].saturating_add(add),
            px[1].saturating_add(add),
            px[2].saturating_add(add),
            255,
        ]);
    }
    Some(bytes)
}

pub(super) unsafe fn copy(hwnd: HWND, path: &std::path::Path) -> Option<()> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 1024 * 1024 || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let factory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let data = Transfer::from_bytes(&dib(crate::covers::decode(&factory, &bytes)?)?)?;
    let exclude = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
    if exclude == 0 {
        return None;
    }
    let marker = Transfer::from_bytes(&1u32.to_le_bytes())?;
    OpenClipboard(Some(hwnd)).ok()?;
    let sent = EmptyClipboard()
        .ok()
        .and_then(|_| marker.send(exclude))
        .and_then(|_| data.send(8));
    let _ = CloseClipboard();
    sent
}

#[test]
fn dib_order_and_transparent_border() {
    let sample = crate::covers::Pixels {
        width: 2,
        height: 2,
        bgra: vec![0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 0],
    };
    let data = dib(sample).unwrap();
    assert_eq!(&data[8..12], &(-2i32).to_le_bytes());
    assert_eq!(&data[40..48], &[255, 255, 255, 255, 0, 0, 0, 255]);
    assert_eq!(data.len(), 56);
}
