// 缓存统一面板的预乘像素，分层窗只在主题或 DPI 变化时重新取景。
use super::*;
use crate::gpu::Gpu;
use std::cell::RefCell;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;

struct Panel {
    dpi: u32,
    light: bool,
    size: SIZE,
    bytes: Vec<u8>,
}

thread_local! {
    static LAST_PANEL: RefCell<Option<Panel>> = const { RefCell::new(None) };
}

impl Renderer {
    pub(super) fn prepare_panel(&mut self, light: bool) -> Result<()> {
        if self.panel.as_ref().is_some_and(|p| p.0 == light) {
            return Ok(());
        }
        let width = self.size.cx as u32;
        let height = self.size.cy as u32;
        let dpi = self.dpi;
        let bounds = self.layout.card.rect();
        let bitmap = LAST_PANEL.with_borrow_mut(|slot| -> Result<_> {
            let panel = match slot {
                Some(panel)
                    if panel.dpi == dpi && panel.light == light && panel.size == self.size =>
                {
                    panel
                }
                _ => slot.insert(Panel {
                    dpi,
                    light,
                    size: self.size,
                    bytes: Gpu::layered_panel(width, height, dpi, bounds, CARD_RADIUS, light)?,
                }),
            };
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi as f32,
                dpiY: dpi as f32,
            };
            unsafe {
                self.canvas.target.CreateBitmap(
                    D2D_SIZE_U { width, height },
                    Some(panel.bytes.as_ptr().cast()),
                    width * 4,
                    &props,
                )
            }
        })?;
        self.panel = Some((light, bitmap));
        Ok(())
    }
}
