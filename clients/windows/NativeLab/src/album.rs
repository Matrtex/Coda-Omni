// 上传本地封面和柔化取色纹理，限制驻留显存，渲染线程不访问磁盘。
mod bokeh;
use crate::{
    covers::{Covers, Pixels},
    model::Model,
    paint::Paint,
};
pub(crate) use bokeh::Sample;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};
use windows::{
    core::Result,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};

struct Entry {
    last_frame: u64,
    cover: ID2D1Bitmap1,
    sample: Option<std::sync::Arc<Sample>>,
    bytes: usize,
}
#[derive(Default)]
pub struct Albums {
    source: RefCell<Covers>,
    revision: u64,
    loaded_revision: u64,
    stage: bokeh::Stage,
    loaded: HashMap<usize, Entry>,
    frame: u64,
    wanted: RefCell<HashSet<usize>>,
    pin_log: RefCell<Option<Vec<usize>>>,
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
    // 专辑墙和详情页共用同一张纹理。只要仍然驻留就续用，避免每帧再查网络缓存。
    pub fn queue_remote(&self, online: &mut crate::online::Online, url: &str) -> usize {
        let mut hash = DefaultHasher::new();
        url.hash(&mut hash);
        let id = hash.finish() as usize | (1usize << (usize::BITS - 1));
        if !url.is_empty() && !self.albums.pin_if_loaded(id) {
            if let Some(path) = online.cover(url) {
                self.queue_path(id, &path);
            }
        }
        id
    }
    pub fn queue_path(&self, id: usize, path: &std::path::Path) {
        if let Some(log) = self.albums.pin_log.borrow_mut().as_mut() {
            log.push(id);
        }
        let mut wanted = self.albums.wanted.borrow_mut();
        if !wanted.insert(id) {
            return;
        }
        if !self.albums.loaded.contains_key(&id) {
            self.albums.source.borrow_mut().request(id, path);
        }
    }
    pub fn poll_covers(&mut self, m: &Model) -> Result<bool> {
        let mut any = false;
        for _ in 0..8 {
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
            let size = unsafe { cover.GetPixelSize() };
            let bytes = size.width as usize * size.height as usize * 4;
            self.albums.loaded.insert(
                id,
                Entry {
                    last_frame: self.albums.frame,
                    cover,
                    sample,
                    bytes,
                },
            );
            self.albums.loaded_revision = self.albums.loaded_revision.wrapping_add(1);
            any = true;
        }
        for &id in self.albums.wanted.get_mut().iter() {
            if let Some(track) = m.media.tracks.get(id) {
                if !track.path.as_os_str().is_empty() && !self.albums.loaded.contains_key(&id) {
                    self.albums.source.get_mut().request(id, &track.path);
                }
            }
        }
        if m.stage.open && !m.demo() {
            let id = m.display_index();
            let albums = &mut self.albums;
            let entry = albums.loaded.get(&id);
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
    pub fn loaded_revision(&self) -> u64 {
        self.loaded_revision
    }
    pub fn has_pending(&self) -> bool {
        self.source.borrow().has_pending() || self.stage.has_pending()
    }
    pub fn unavailable(&self, id: usize) -> bool {
        self.source.borrow().missing(id)
    }
    pub fn pin_if_loaded(&self, id: usize) -> bool {
        if !self.loaded.contains_key(&id) {
            return false;
        }
        if let Some(log) = self.pin_log.borrow_mut().as_mut() {
            log.push(id);
        }
        self.wanted.borrow_mut().insert(id);
        true
    }
    pub fn begin_pin_record(&self) {
        *self.pin_log.borrow_mut() = Some(Vec::new());
    }
    pub fn finish_pin_record(&self) -> Vec<usize> {
        let mut ids = self.pin_log.borrow_mut().take().unwrap_or_default();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
    pub fn pin_ids(&self, ids: &[usize]) {
        if ids.is_empty() {
            return;
        }
        let mut wanted = self.wanted.borrow_mut();
        for &id in ids {
            wanted.insert(id);
        }
    }
    pub fn begin(&mut self, revision: u64) {
        if self.revision != revision {
            // 按 URL 标识的纹理与本地曲库索引无关。增量刷新只撤销按曲目编号保存的旧图。
            self.loaded.retain(|id, _| *id >> (usize::BITS - 1) == 1);
            self.source = RefCell::default();
            self.stage = Default::default();
            self.revision = revision;
        }
        self.source.get_mut().begin();
        self.frame = self.frame.saturating_add(1);
        let previous = self.wanted.get_mut();
        // 扫码会话的位图不进入离屏封面缓存。
        self.loaded
            .retain(|id, _| *id >> 62 != 1 || previous.contains(id));
        // 屏内和 260 DIP 预取带不参与淘汰。离屏封面按最近可见顺序保留，最多 48 张、16 MiB。
        let mut count = 0;
        let mut bytes = 0;
        for (id, entry) in &mut self.loaded {
            if previous.contains(id) {
                entry.last_frame = self.frame;
            } else {
                count += 1;
                bytes += entry.bytes;
            }
        }
        if count > WARM || bytes > 16 << 20 {
            let mut offscreen: Vec<_> = self
                .loaded
                .iter()
                .filter(|(_, e)| e.last_frame != self.frame)
                .map(|(&id, e)| (e.last_frame, id, e.bytes))
                .collect();
            offscreen.sort_unstable();
            for (_, id, size) in offscreen {
                if count <= WARM && bytes <= 16 << 20 {
                    break;
                }
                self.loaded.remove(&id);
                count -= 1;
                bytes -= size;
            }
        }
        previous.clear();
    }
    pub fn bitmap(&self, id: usize, background: bool) -> Option<&ID2D1Bitmap1> {
        if background {
            return self.stage.bitmap(id);
        }
        self.loaded.get(&id).map(|e| &e.cover)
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
