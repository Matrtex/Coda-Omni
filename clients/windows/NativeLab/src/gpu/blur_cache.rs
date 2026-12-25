// 液态玻璃模糊结果脏标记缓存，按背景版本、像素区域与材质键复用离屏模糊纹理。
use super::Snapshot;
use crate::glass::Variant;
use std::collections::VecDeque;
use windows::{
    core::{Error, Result},
    Win32::Graphics::Direct3D11::*,
};

const MAX_ENTRIES: usize = 6;
const MAX_PIXELS: usize = 1_500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct BlurCacheKey {
    pub backdrop_version: u64,
    pub rect_px: [u32; 4],
    pub bounds_bits: [u32; 4],
    pub radius_bits: u32,
    pub variant: u8,
    pub light: bool,
    pub eco_mode: bool,
    pub backdrop_origin: [u32; 2],
}

impl BlurCacheKey {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        backdrop_version: u64,
        source: &D3D11_BOX,
        rect: &windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F,
        radius: f32,
        variant: Variant,
        light: bool,
        eco_mode: bool,
        backdrop_origin: [f32; 2],
    ) -> Self {
        Self {
            backdrop_version,
            rect_px: [source.left, source.top, source.right, source.bottom],
            bounds_bits: [
                rect.left.to_bits(),
                rect.top.to_bits(),
                rect.right.to_bits(),
                rect.bottom.to_bits(),
            ],
            radius_bits: radius.to_bits(),
            variant: match variant {
                Variant::Pill => 0,
                Variant::Panel => 1,
                Variant::Standalone => 2,
                Variant::FeatheredNav => 3,
            },
            light,
            eco_mode,
            backdrop_origin: [backdrop_origin[0].to_bits(), backdrop_origin[1].to_bits()],
        }
    }
}

pub(super) struct CachedBlur {
    pub key: BlurCacheKey,
    pub width: u32,
    pub height: u32,
    pub texture: Snapshot,
    pub target: ID3D11RenderTargetView,
}

#[derive(Default)]
pub(super) struct BlurCache {
    entries: VecDeque<CachedBlur>,
    total_pixels: usize,
    pub hits: u64,
    pub misses: u64,
}

impl BlurCache {
    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_pixels = 0;
    }

    pub fn contains(&self, key: &BlurCacheKey) -> bool {
        self.entries.iter().any(|e| e.key == *key)
    }

    pub fn peek(&self, key: &BlurCacheKey) -> Option<&CachedBlur> {
        self.entries.iter().rev().find(|e| e.key == *key)
    }

    pub fn pop_if_key(&mut self, key: &BlurCacheKey) {
        if let Some(pos) = self.entries.iter().position(|e| e.key == *key) {
            if let Some(old) = self.entries.remove(pos) {
                self.total_pixels = self
                    .total_pixels
                    .saturating_sub(old.width as usize * old.height as usize);
            }
        }
    }

    pub fn get(&mut self, key: &BlurCacheKey) -> Option<&CachedBlur> {
        let pos = self.entries.iter().position(|e| e.key == *key)?;
        let item = self.entries.remove(pos)?;
        self.entries.push_back(item);
        self.hits = self.hits.saturating_add(1);
        self.entries.back()
    }

    pub fn allocate(
        &mut self,
        device: &ID3D11Device,
        key: BlurCacheKey,
        width: u32,
        height: u32,
    ) -> Result<&CachedBlur> {
        self.misses = self.misses.saturating_add(1);
        let needed = width as usize * height as usize;
        // 优先复用已有同尺寸过期槽位，避免频繁新建纹理。
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.key.backdrop_version != key.backdrop_version && e.width == width && e.height == height)
        {
            let mut reused = self.entries.remove(pos).ok_or_else(Error::empty)?;
            reused.key = key;
            self.entries.push_back(reused);
            return self.entries.back().ok_or_else(Error::empty);
        }
        while !self.entries.is_empty()
            && (self.entries.len() >= MAX_ENTRIES || self.total_pixels + needed > MAX_PIXELS)
        {
            if let Some(old) = self.entries.pop_front() {
                self.total_pixels = self
                    .total_pixels
                    .saturating_sub(old.width as usize * old.height as usize);
            }
        }
        let texture = Snapshot::create(device, width, height, D3D11_BIND_RENDER_TARGET)?;
        let mut target = None;
        unsafe {
            device.CreateRenderTargetView(&texture.pixels, None, Some(&mut target))?;
        }
        self.total_pixels += needed;
        self.entries.push_back(CachedBlur {
            key,
            width,
            height,
            texture,
            target: target.ok_or_else(Error::empty)?,
        });
        self.entries.back().ok_or_else(Error::empty)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

    #[test]
    fn blur_cache_key_distinguishes_version_rect_variant_theme_and_eco() {
        let box_a = D3D11_BOX {
            left: 10,
            top: 20,
            right: 210,
            bottom: 72,
            front: 0,
            back: 1,
        };
        let r = D2D_RECT_F {
            left: 10.,
            top: 20.,
            right: 210.,
            bottom: 72.,
        };
        let base = BlurCacheKey::new(1, &box_a, &r, 26., Variant::Pill, false, false, [0., 0.]);
        let same = BlurCacheKey::new(1, &box_a, &r, 26., Variant::Pill, false, false, [0., 0.]);
        assert_eq!(base, same);
        assert_ne!(
            base,
            BlurCacheKey::new(2, &box_a, &r, 26., Variant::Pill, false, false, [0., 0.])
        );
        assert_ne!(
            base,
            BlurCacheKey::new(1, &box_a, &r, 26., Variant::Panel, false, false, [0., 0.])
        );
        assert_ne!(
            base,
            BlurCacheKey::new(1, &box_a, &r, 26., Variant::Pill, true, false, [0., 0.])
        );
        assert_ne!(
            base,
            BlurCacheKey::new(1, &box_a, &r, 26., Variant::Pill, false, true, [0., 0.])
        );
    }
}
