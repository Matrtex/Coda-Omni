// 上传本地封面和柔化取色纹理，限制驻留显存，渲染线程不访问磁盘。
mod bokeh;
use crate::{
    covers::{Covers, Pixels},
    model::Model,
    paint::Paint,
};
pub(crate) use bokeh::Sample;
use std::{
    cell::{Cell, RefCell},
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
    mood_grid: Option<std::sync::Arc<crate::poster::CoverGrid>>,
    bytes: usize,
    path_hash: u64,
    hi_res: bool,
}
#[derive(Default)]
pub struct Albums {
    source: RefCell<Covers>,
    revision: u64,
    loaded_revision: u64,
    stage: bokeh::Stage,
    loaded: HashMap<usize, Entry>,
    custom_covers: RefCell<HashMap<u64, (ID2D1Bitmap1, Option<std::sync::Arc<crate::poster::CoverGrid>>)>>,
    pending_meta: RefCell<HashMap<usize, (u64, bool)>>,
    frame: u64,
    wanted: RefCell<HashSet<usize>>,
    pin_log: RefCell<Option<Vec<usize>>>,
    pending_remote_log: RefCell<Option<Vec<String>>>,
    first_frame_slice: Cell<bool>,
    blur_budget: Cell<u8>,
    deferred_blur: Cell<bool>,
    blur_upgrade_pending: Cell<bool>,
    sliced_uploads_ready: Cell<bool>,
    uploaded_this_tick: Cell<bool>,
}
// 仅限制离屏保留，视口内每张封面都应排到。大视口降低缩略图分辨率。
const WARM: usize = 48;
/// 冷启动前 12 帧按每帧最多 2 张切片上传封面纹理，消除首屏后第 2~3 帧 GPU/CPU 尖峰。
const STARTUP_SLICE_FRAMES: u64 = 12;
const STARTUP_UPLOAD_BUDGET: usize = 2;
const STEADY_UPLOAD_BUDGET: usize = 6;
impl Paint {
    pub fn custom_cover_bitmap(
        &self,
        cover: &crate::media::playlist_cover::PlaylistCoverImage,
    ) -> Option<ID2D1Bitmap1> {
        self.custom_cover_entry(cover).map(|(bm, _)| bm)
    }

    pub fn custom_cover_grid(
        &self,
        cover: &crate::media::playlist_cover::PlaylistCoverImage,
    ) -> Option<std::sync::Arc<crate::poster::CoverGrid>> {
        self.custom_cover_entry(cover).and_then(|(_, grid)| grid)
    }

    fn custom_cover_entry(
        &self,
        cover: &crate::media::playlist_cover::PlaylistCoverImage,
    ) -> Option<(ID2D1Bitmap1, Option<std::sync::Arc<crate::poster::CoverGrid>>)> {
        let mut h = DefaultHasher::new();
        cover.mime_type.hash(&mut h);
        cover.data_base64.hash(&mut h);
        let key = h.finish();
        if let Some((bm, grid)) = self.albums.custom_covers.borrow().get(&key) {
            return Some((bm.clone(), grid.clone()));
        }
        let pixels = crate::media::playlist_cover::decode_cover_pixels(cover)?;
        let grid = crate::poster::CoverGrid::from_pixels(&pixels).map(std::sync::Arc::new);
        let bm = upload(&self.dc, &pixels).ok()?;
        let mut map = self.albums.custom_covers.borrow_mut();
        if map.len() >= 64 {
            map.clear();
        }
        map.insert(key, (bm.clone(), grid.clone()));
        Some((bm, grid))
    }

    pub fn queue_cover(&self, m: &Model, id: usize) {
        self.queue_cover_inner(m, id, false);
    }
    pub fn queue_cover_priority(&self, m: &Model, id: usize) {
        self.queue_cover_inner(m, id, true);
    }
    fn queue_cover_inner(&self, m: &Model, id: usize, priority: bool) {
        let Some(track) = m.media.tracks.get(id) else {
            return;
        };
        if !track.path.as_os_str().is_empty() {
            if priority {
                self.queue_path_priority(id, &track.path);
            } else {
                self.queue_path(id, &track.path);
            }
        }
    }
    // 专辑墙和详情页共用同一张纹理。只要仍然驻留且清晰度满足就续用，避免每帧再查网络缓存。
    pub fn queue_remote(&self, online: &mut crate::online::Online, url: &str) -> usize {
        self.queue_remote_inner(online, url, crate::online::CoverSize::Full, false, false)
    }
    /// 歌手/专题宽幅 Hero 专用队列：强制高清原图、保留原始横竖比（最高 1024px）且与列表缩略图键隔离。
    pub fn queue_remote_hero(&self, online: &mut crate::online::Online, url: &str) -> usize {
        self.queue_remote_inner(online, url, crate::online::CoverSize::Full, true, true)
    }
    pub fn queue_remote_sized(
        &self,
        online: &mut crate::online::Online,
        url: &str,
        size: crate::online::CoverSize,
    ) -> usize {
        self.queue_remote_inner(online, url, size, false, false)
    }
    pub fn queue_remote_sized_priority(
        &self,
        online: &mut crate::online::Online,
        url: &str,
        size: crate::online::CoverSize,
    ) -> usize {
        self.queue_remote_inner(online, url, size, true, false)
    }
    fn queue_remote_inner(
        &self,
        online: &mut crate::online::Online,
        url: &str,
        size: crate::online::CoverSize,
        priority: bool,
        hero: bool,
    ) -> usize {
        let mut hash = DefaultHasher::new();
        if hero {
            "hero\0".hash(&mut hash);
        }
        url.hash(&mut hash);
        let id = hash.finish() as usize | (1usize << (usize::BITS - 1));
        if !url.is_empty() && !self.albums.pin_if_loaded_for(id, size.is_full()) {
            let path = if priority {
                online.cover_sized_priority(url, size)
            } else {
                online.cover_sized(url, size)
            };
            if let Some(path) = path {
                self.queue_path_mode(id, &path, priority, size.is_full(), hero);
            } else if let Some(pending) = self.albums.pending_remote_log.borrow_mut().as_mut() {
                pending.push(url.to_string());
            }
        }
        id
    }
    pub fn queue_path(&self, id: usize, path: &std::path::Path) {
        self.queue_path_mode(id, path, false, true, false);
    }
    pub fn queue_path_priority(&self, id: usize, path: &std::path::Path) {
        self.queue_path_mode(id, path, true, true, false);
    }
    pub fn queue_path_sized(&self, id: usize, path: &std::path::Path, hi_res: bool) {
        self.queue_path_mode(id, path, false, hi_res, false);
    }
    fn queue_path_mode(
        &self,
        id: usize,
        path: &std::path::Path,
        priority: bool,
        hi_res: bool,
        hero: bool,
    ) {
        if let Some(log) = self.albums.pin_log.borrow_mut().as_mut() {
            log.push(id);
        }
        let mut wanted = self.albums.wanted.borrow_mut();
        let inserted = wanted.insert(id);
        let path_hash = hash_path(path);
        if let Some(existing) = self.albums.loaded.get(&id) {
            // 已缓存缩略图但当前需要高清原图（舞台/Hero/Cover Flow）时，原地无闪烁升级。
            if hi_res && !existing.hi_res && existing.path_hash != path_hash {
                self.albums
                    .pending_meta
                    .borrow_mut()
                    .insert(id, (path_hash, true));
                self.albums
                    .source
                    .borrow_mut()
                    .request_upgrade_mode(id, path, priority, hero);
            }
            return;
        }
        if !inserted && !priority {
            return;
        }
        self.albums
            .pending_meta
            .borrow_mut()
            .insert(id, (path_hash, hi_res));
        let mut src = self.albums.source.borrow_mut();
        if hero {
            src.request_hero(id, path);
        } else if priority {
            src.request_priority(id, path);
        } else {
            src.request(id, path);
        }
    }
    pub fn poll_covers(&mut self, m: &mut Model) -> Result<bool> {
        let budget = if self.albums.frame <= STARTUP_SLICE_FRAMES {
            STARTUP_UPLOAD_BUDGET
        } else {
            STEADY_UPLOAD_BUDGET
        };
        let mut uploaded = 0usize;
        let mut any = false;
        while let Some((id, missing_path)) = self.albums.source.get_mut().take_not_found() {
            if m.online.invalidate_missing_cache_path(&missing_path) {
                // 远程磁盘缓存文件被淘汰或外删：剔除陈旧索引并推进加载版本号，触发侧栏与画布重下，绝不拉黑。
                self.albums.pending_meta.get_mut().remove(&id);
                self.albums.loaded_revision = self.albums.loaded_revision.wrapping_add(1);
                any = true;
            } else {
                self.albums.source.get_mut().mark_missing(id);
            }
        }
        while uploaded < budget {
            let Some((
                id,
                crate::covers::Decoded {
                    pixels,
                    sample,
                    mood_grid,
                },
            )) = self.albums.source.get_mut().poll()
            else {
                break;
            };
            let wanted = self.albums.wanted.get_mut();
            if !wanted.contains(&id) {
                continue;
            }
            let (path_hash, hi_res) = self
                .albums
                .pending_meta
                .get_mut()
                .remove(&id)
                .unwrap_or((0, true));
            let reduction = if hi_res || id == m.index() || (id >> 62) == 1 {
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
                    mood_grid,
                    bytes,
                    path_hash,
                    hi_res,
                },
            );
            self.albums.loaded_revision = self.albums.loaded_revision.wrapping_add(1);
            uploaded += 1;
            any = true;
        }
        let more_ready = self.albums.source.get_mut().has_ready();
        self.albums.sliced_uploads_ready.set(more_ready);
        self.albums.uploaded_this_tick.set(uploaded > 0);
        if more_ready {
            crate::window_loop::notify_async_ready();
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
        } else {
            self.albums.stage.drain_closed();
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
    pub fn stage_backdrop_revision(&self) -> u64 {
        self.stage.revision()
    }
    pub fn stage_backdrop_fading(&self) -> bool {
        self.stage.is_fading()
    }
    /// 当前视图是否仍有未完成的封面解码、首帧柔焦升级或舞台光幕任务。
    pub fn has_pending_for_view(&self, m: &Model) -> bool {
        self.blur_upgrade_pending.get()
            || self.source.borrow().has_pending()
            || (m.stage.open && !m.demo() && self.stage.has_pending())
    }
    pub fn in_startup_window(&self) -> bool {
        self.frame <= STARTUP_SLICE_FRAMES
    }
    pub fn is_first_frame(&self) -> bool {
        self.frame == 1
    }
    pub fn set_first_frame_slice(&self, active: bool) {
        self.first_frame_slice.set(active);
        if !active {
            self.deferred_blur.set(false);
        }
    }
    pub fn set_startup_blur_budget(&self, budget: u8) {
        self.blur_budget.set(budget);
    }
    pub fn startup_hydrating_covers(&self, m: &Model) -> bool {
        self.in_startup_window()
            && (self.uploaded_this_tick.get()
                || self.source.borrow().has_pending()
                || m.online.loading_images()
                || m.online.has_deferred_covers())
    }
    pub fn should_defer_carousel_blur(&self, strip_hit: bool) -> bool {
        if strip_hit {
            return false;
        }
        if self.first_frame_slice.get() {
            self.deferred_blur.set(true);
            return true;
        }
        let rem = self.blur_budget.get();
        if rem == 0 {
            self.deferred_blur.set(true);
            return true;
        }
        if rem < u8::MAX {
            self.blur_budget.set(rem - 1);
        }
        false
    }
    pub fn take_deferred_blur(&self) -> bool {
        let deferred = self.deferred_blur.replace(false);
        self.blur_upgrade_pending.set(deferred);
        deferred
    }
    pub fn needs_hydration_frame(&self) -> bool {
        self.blur_upgrade_pending.get() || self.sliced_uploads_ready.get()
    }
    pub fn unavailable(&self, id: usize) -> bool {
        self.source.borrow().missing(id)
    }
    pub fn pin_if_loaded(&self, id: usize) -> bool {
        self.pin_if_loaded_for(id, false)
    }
    pub fn pin_if_loaded_for(&self, id: usize, require_hi_res: bool) -> bool {
        let Some(entry) = self.loaded.get(&id) else {
            return false;
        };
        if let Some(log) = self.pin_log.borrow_mut().as_mut() {
            log.push(id);
        }
        self.wanted.borrow_mut().insert(id);
        !require_hi_res || entry.hi_res
    }
    pub fn begin_pin_record(&self) {
        *self.pin_log.borrow_mut() = Some(Vec::new());
        *self.pending_remote_log.borrow_mut() = Some(Vec::new());
    }
    pub fn finish_pin_record(&self) -> Vec<usize> {
        let _ = self.pending_remote_log.borrow_mut().take();
        let mut ids = self.pin_log.borrow_mut().take().unwrap_or_default();
        ids.sort_unstable();
        ids.dedup();
        ids
    }
    pub fn finish_sidebar_record(&self) -> (Vec<usize>, Vec<String>) {
        let mut ids = self.pin_log.borrow_mut().take().unwrap_or_default();
        ids.sort_unstable();
        ids.dedup();
        let mut urls = self
            .pending_remote_log
            .borrow_mut()
            .take()
            .unwrap_or_default();
        urls.sort_unstable();
        urls.dedup();
        (ids, urls)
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
        self.blur_upgrade_pending.set(false);
        self.deferred_blur.set(false);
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
    pub fn cover_grid(&self, id: usize) -> Option<&crate::poster::CoverGrid> {
        self.loaded.get(&id).and_then(|e| e.mood_grid.as_deref())
    }
    pub fn stage_light(&self, id: usize) -> bool {
        crate::stage::bright_surface(self.stage_luminance(id))
    }
    pub fn stage_luminance(&self, id: usize) -> f32 {
        self.stage.luminance(id)
    }
    pub fn render_backdrop(&self, dc: &ID2D1DeviceContext, area: D2D_RECT_F) {
        self.stage.draw(dc, area);
    }
}
fn hash_path(path: &std::path::Path) -> u64 {
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    h.finish()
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
    assert!(p.width > 0 && p.height > 0 && p.width <= 1024 && p.height <= 1024);
    assert_eq!(p.bgra.len(), (p.width * p.height * 4) as usize);
    unsafe { dc.CreateBitmap(size, Some(p.bgra.as_ptr().cast()), p.width * 4, &props) }
}

#[cfg(test)]
#[path = "album/tests.rs"]
mod tests;
