// 上传本地封面和柔化取色纹理，限制驻留显存，渲染线程不访问磁盘。
use crate::{
    covers::{Covers, Pixels},
    model::Model,
    paint::Paint,
};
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
    back: ID2D1Bitmap1,
}
#[derive(Default)]
pub struct Albums {
    source: RefCell<Covers>,
    revision: u64,
    loaded: VecDeque<Entry>,
    wanted: RefCell<Vec<usize>>,
}
const LIMIT: usize = 48;
impl Paint {
    pub fn queue_cover(&self, m: &Model, id: usize) {
        let Some(track) = m.media.tracks.get(id) else {
            return;
        };
        let mut wanted = self.albums.wanted.borrow_mut();
        if wanted.len() >= LIMIT || wanted.contains(&id) {
            return;
        }
        wanted.push(id);
        if self.albums.loaded.iter().all(|e| e.id != id) {
            self.albums.source.borrow_mut().request(id, &track.path);
        }
    }
    pub fn poll_covers(&mut self, m: &Model) -> Result<bool> {
        let mut any = false;
        for _ in 0..3 {
            let Some((id, pixels)) = self.albums.source.get_mut().poll() else {
                break;
            };
            let wanted = self.albums.wanted.get_mut();
            if !wanted.contains(&id) {
                continue;
            }
            let cover = upload(&self.dc, &pixels)?;
            let back = upload(&self.dc, &backdrop(&pixels))?;
            if self.albums.loaded.len() >= LIMIT {
                let n = self
                    .albums
                    .loaded
                    .iter()
                    .rposition(|v| !wanted.contains(&v.id))
                    .unwrap_or(LIMIT - 1);
                self.albums.loaded.remove(n);
            }
            self.albums.loaded.push_front(Entry { id, cover, back });
            any = true;
        }
        for &id in self.albums.wanted.get_mut().iter() {
            if let Some(track) = m.media.tracks.get(id) {
                if self.albums.loaded.iter().all(|e| e.id != id) {
                    self.albums.source.get_mut().request(id, &track.path);
                }
            }
        }
        Ok(any)
    }
}
impl Albums {
    pub fn begin(&mut self, revision: u64) {
        if self.revision != revision {
            *self = Self {
                revision,
                ..Default::default()
            };
        }
        self.source.borrow_mut().begin();
        self.wanted.borrow_mut().clear();
    }
    pub fn bitmap(&self, id: usize, background: bool) -> Option<&ID2D1Bitmap1> {
        let e = self.loaded.iter().find(|e| e.id == id)?;
        Some(if background { &e.back } else { &e.cover })
    }
}
fn upload(dc: &ID2D1DeviceContext, p: &Pixels) -> Result<ID2D1Bitmap1> {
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
// 用低频色块替代逐帧全屏模糊，限制亮度以保证浅色文字的可读性。
fn backdrop(p: &Pixels) -> Pixels {
    let mut sums = [[0u32; 4]; 16];
    let (w, h) = (p.width as usize, p.height as usize);
    for (i, pixel) in p.bgra.as_chunks::<4>().0.iter().enumerate() {
        let bucket = (i % w) * 4 / w + 4 * ((i / w) * 4 / h);
        for k in 0..3 {
            sums[bucket][k] += u32::from(pixel[k]);
        }
        sums[bucket][3] += 1;
    }
    let mut bgra = Vec::with_capacity(64);
    for [b, g, r, n] in sums {
        let tone = |v: u32| (v / n.max(1) * 36 / 100 + 7) as u8;
        bgra.extend_from_slice(&[tone(b), tone(g), tone(r), 255]);
    }
    Pixels {
        width: 4,
        height: 4,
        bgra,
    }
}
