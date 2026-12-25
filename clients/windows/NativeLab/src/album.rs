// 上传本地封面和柔化取色纹理，限制驻留显存，渲染线程不访问磁盘。
mod bokeh;
use crate::{
    covers::{Covers, Pixels},
    model::Model,
    paint::Paint,
};
pub(crate) use bokeh::Sample;
use std::{cell::RefCell, collections::VecDeque};
use windows::{
    core::Result,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};

struct Entry {
    id: usize,
    cover: ID2D1Bitmap1,
    sample: Option<std::sync::Arc<Sample>>,
}
#[derive(Default)]
pub struct Albums {
    source: RefCell<Covers>,
    revision: u64,
    stage: bokeh::Stage,
    loaded: VecDeque<Entry>,
    wanted: RefCell<Vec<usize>>,
}
// 仅限制离屏保留，视口内每张封面都应排到。大视口降低缩略图分辨率。
const WARM: usize = 48;
impl Paint {
    pub fn queue_cover(&self, m: &Model, id: usize) {
        let Some(track) = m.media.tracks.get(id) else {
            return;
        };
        if !track.path.as_os_str().is_empty() {
            self.queue_path(id, &track.path);
        }
    }
    pub fn queue_path(&self, id: usize, path: &std::path::Path) {
        let mut wanted = self.albums.wanted.borrow_mut();
        if wanted.contains(&id) {
            return;
        }
        wanted.push(id);
        if self.albums.loaded.iter().all(|e| e.id != id) {
            self.albums.source.borrow_mut().request(id, path);
        }
    }
    pub fn poll_covers(&mut self, m: &Model) -> Result<bool> {
        let mut any = false;
        for _ in 0..3 {
            let Some((id, crate::covers::Decoded { pixels, sample })) =
                self.albums.source.get_mut().poll()
            else {
                break;
            };
            let wanted = self.albums.wanted.get_mut();
            if !wanted.contains(&id) {
                continue;
            }
            let reduction = if id == m.index() || (id >> 62) == 1 {
                1
            } else {
                let n = wanted.len().max(1);
                ((n as f32 / 48.).sqrt().ceil() as u32).clamp(1, 8)
            };
            let preview = reduce(&pixels, reduction);
            let cover = upload(&self.dc, preview.as_ref().unwrap_or(&pixels))?;
            while self.albums.loaded.len() >= wanted.len().max(WARM) {
                let n = self
                    .albums
                    .loaded
                    .iter()
                    .rposition(|v| !wanted.contains(&v.id))
                    .unwrap_or(self.albums.loaded.len() - 1);
                self.albums.loaded.remove(n);
            }
            self.albums.loaded.push_front(Entry { id, cover, sample });
            any = true;
        }
        for &id in self.albums.wanted.get_mut().iter() {
            if let Some(track) = m.media.tracks.get(id) {
                if !track.path.as_os_str().is_empty()
                    && self.albums.loaded.iter().all(|e| e.id != id)
                {
                    self.albums.source.get_mut().request(id, &track.path);
                }
            }
        }
        if m.stage.open && !m.demo() {
            let id = m.display_index();
            let albums = &mut self.albums;
            let entry = albums.loaded.iter().find(|e| e.id == id);
            let sample = entry.and_then(|e| e.sample.as_ref());
            any |= albums.stage.poll(
                &self.dc,
                id,
                sample,
                id == usize::MAX
                    || (entry.is_some() && sample.is_none())
                    || albums.source.get_mut().missing(id),
            )?;
        }
        Ok(any)
    }
}
impl Albums {
    #[cfg(test)]
    pub fn coverage(&self) -> (usize, usize) {
        let wanted = self.wanted.borrow();
        (
            wanted.len(),
            wanted
                .iter()
                .filter(|&&i| self.bitmap(i, false).is_some())
                .count(),
        )
    }
    pub fn begin(&mut self, revision: u64) {
        if self.revision != revision {
            *self = Self {
                revision,
                ..Default::default()
            };
        }
        self.source.borrow_mut().begin();
        let previous = self.wanted.get_mut();
        if self.loaded.len() > previous.len().max(WARM) {
            self.loaded.retain(|entry| previous.contains(&entry.id));
        }
        previous.clear();
    }
    pub fn bitmap(&self, id: usize, background: bool) -> Option<&ID2D1Bitmap1> {
        if background {
            return self.stage.bitmap(id);
        }
        self.loaded.iter().find(|e| e.id == id).map(|e| &e.cover)
    }
    pub fn stage_light(&self, id: usize) -> bool {
        self.stage_luminance(id) >= 0.62
    }
    pub fn stage_luminance(&self, id: usize) -> f32 {
        self.stage.luminance(id)
    }
    pub fn render_backdrop(&self, dc: &ID2D1DeviceContext, area: D2D_RECT_F) {
        self.stage.draw(dc, area);
    }
}
fn reduce(p: &Pixels, ratio: u32) -> Option<Pixels> {
    let max_side = (512 / ratio.max(1)).max(1);
    if ratio <= 1 || (p.width <= max_side && p.height <= max_side) {
        return None;
    }
    let (width, height) = if p.width >= p.height {
        let w = max_side;
        let h = ((p.height as u64 * w as u64 + p.width as u64 / 2) / p.width as u64).max(1) as u32;
        (w, h)
    } else {
        let h = max_side;
        let w = ((p.width as u64 * h as u64 + p.height as u64 / 2) / p.height as u64).max(1) as u32;
        (w, h)
    };
    let mut bgra = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        let row = ((2 * y + 1) * p.height / (2 * height)) * p.width;
        for x in 0..width {
            let i = ((row + (2 * x + 1) * p.width / (2 * width)) * 4) as usize;
            bgra.extend_from_slice(&p.bgra[i..i + 4]);
        }
    }
    Some(Pixels {
        width,
        height,
        bgra,
    })
}

pub(crate) fn upload(dc: &ID2D1DeviceContext, p: &Pixels) -> Result<ID2D1Bitmap1> {
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
        ..Default::default()
    };
    let size = D2D_SIZE_U {
        width: p.width,
        height: p.height,
    };
    assert!(p.width > 0 && p.height > 0 && p.width <= 512 && p.height <= 512);
    assert_eq!(p.bgra.len(), (p.width * p.height * 4) as usize);
    unsafe { dc.CreateBitmap(size, Some(p.bgra.as_ptr().cast()), p.width * 4, &props) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduce_preserves_aspect_ratio_for_non_square_artwork() {
        let landscape = Pixels {
            width: 512,
            height: 256,
            bgra: vec![0x80; 512 * 256 * 4],
        };
        let reduced = reduce(&landscape, 2).unwrap();
        assert_eq!((reduced.width, reduced.height), (256, 128));
        assert_eq!(reduced.bgra.len(), (256 * 128 * 4) as usize);

        let portrait = Pixels {
            width: 200,
            height: 400,
            bgra: vec![0x40; 200 * 400 * 4],
        };
        let reduced_p = reduce(&portrait, 2).unwrap();
        assert_eq!((reduced_p.width, reduced_p.height), (128, 256));

        let small = Pixels {
            width: 128,
            height: 96,
            bgra: vec![0x20; 128 * 96 * 4],
        };
        assert!(reduce(&small, 2).is_none());
    }
}
