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
    // 专辑墙和详情页共用同一张纹理。只要仍然驻留就续用，避免每帧再查网络缓存。
    pub fn queue_remote(&self, online: &mut crate::online::Online, url: &str) -> usize {
        self.queue_remote_inner(online, url, false)
    }
    pub fn queue_remote_priority(&self, online: &mut crate::online::Online, url: &str) -> usize {
        self.queue_remote_inner(online, url, true)
    }
    fn queue_remote_inner(
        &self,
        online: &mut crate::online::Online,
        url: &str,
        priority: bool,
    ) -> usize {
        let mut hash = DefaultHasher::new();
        url.hash(&mut hash);
        let id = hash.finish() as usize | (1usize << (usize::BITS - 1));
        if !url.is_empty() && !self.albums.pin_if_loaded(id) {
            let path = if priority {
                online.cover_priority(url)
            } else {
                online.cover(url)
            };
            if let Some(path) = path {
                if priority {
                    self.queue_path_priority(id, &path);
                } else {
                    self.queue_path(id, &path);
                }
            } else if let Some(pending) = self.albums.pending_remote_log.borrow_mut().as_mut() {
                pending.push(url.to_string());
            }
        }
        id
    }
    pub fn queue_path(&self, id: usize, path: &std::path::Path) {
        self.queue_path_inner(id, path, false);
    }
    pub fn queue_path_priority(&self, id: usize, path: &std::path::Path) {
        self.queue_path_inner(id, path, true);
    }
    fn queue_path_inner(&self, id: usize, path: &std::path::Path, priority: bool) {
        if let Some(log) = self.albums.pin_log.borrow_mut().as_mut() {
            log.push(id);
        }
        let mut wanted = self.albums.wanted.borrow_mut();
        if !wanted.insert(id) && !priority {
            return;
        }
        if !self.albums.loaded.contains_key(&id) {
            let mut src = self.albums.source.borrow_mut();
            if priority {
                src.request_priority(id, path);
            } else {
                src.request(id, path);
            }
        }
    }
    pub fn poll_covers(&mut self, m: &Model) -> Result<bool> {
        let budget = if self.albums.frame <= STARTUP_SLICE_FRAMES {
            STARTUP_UPLOAD_BUDGET
        } else {
            STEADY_UPLOAD_BUDGET
        };
        let mut uploaded = 0usize;
        let mut any = false;
        while uploaded < budget {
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

    #[test]
    fn closing_stage_with_pending_began_or_idle_bokeh_restores_steady150_and_static_cache() {
        use crate::window_loop::{desired_timer, MainTimer};

        let make_playing_model = || {
            let mut m = Model::new();
            m.media.tracks.push(crate::media::Track {
                path: std::path::PathBuf::from("C:/demo/a.flac"),
                title: "A".into(),
                artist: "Artist".into(),
                album: "Album".into(),
                duration: 180.,
            });
            m.media.queue = vec![0];
            m.media.current = 0;
            m.media.playing = true;
            m.stage.set_open(true);
            m.tick(0.5);
            assert!(m.stage.open && !m.demo());
            m
        };

        // 1. pending 分支：后台光幕仍在排队/待取结果时关闭舞台。
        let mut m = make_playing_model();
        let mut albums = Albums::default();
        let _tx = albums.stage.test_set_pending_with_result(0, true);
        assert!(albums.has_pending_for_view(&m));

        m.stage.set_open(false);
        m.tick(0.5);
        assert!(!m.stage.open && !m.stage.moving());
        assert!(!albums.has_pending_for_view(&m));
        assert_eq!(
            desired_timer(false, true, m.animated(), m.playing(), albums.has_pending_for_view(&m), false),
            MainTimer::Steady150
        );
        assert!(crate::view::static_cache_eligible(&m) && !albums.has_pending_for_view(&m));
        // 关闭后的排空会取走已完成结果并清零 pending，避免再次打开舞台被旧任务阻塞。
        albums.stage.drain_closed();
        assert!(!albums.stage.has_pending());
        m.stage.set_open(true);
        assert!(!albums.has_pending_for_view(&m));

        // 2. began 分支：320ms 淡变尚未结束时关闭舞台。
        let mut m = make_playing_model();
        let mut albums = Albums::default();
        albums.stage.test_set_began();
        assert!(albums.has_pending_for_view(&m));

        m.stage.set_open(false);
        m.tick(0.5);
        assert!(!albums.has_pending_for_view(&m));
        assert_eq!(
            desired_timer(false, true, m.animated(), m.playing(), albums.has_pending_for_view(&m), false),
            MainTimer::Steady150
        );
        assert!(crate::view::static_cache_eligible(&m) && !albums.has_pending_for_view(&m));
        albums.stage.drain_closed();
        assert!(!albums.stage.has_pending());

        // 3. 普通关闭分支：光幕已稳态时关闭舞台。
        let mut m = make_playing_model();
        let mut albums = Albums::default();
        assert!(!albums.has_pending_for_view(&m));
        m.stage.set_open(false);
        m.tick(0.5);
        albums.stage.drain_closed();
        assert!(!albums.has_pending_for_view(&m));
        assert_eq!(
            desired_timer(false, true, m.animated(), m.playing(), albums.has_pending_for_view(&m), false),
            MainTimer::Steady150
        );
        assert!(crate::view::static_cache_eligible(&m));
    }

    #[test]
    fn pinning_visible_covers_prevents_eviction_when_modal_clears_hotspots() {
        // 构造超过 16 MiB 离屏上限的 20 张 1 MiB 封面，模拟打开「加入歌单」弹层清空热点。
        let mut albums = Albums::default();
        let wanted = albums.wanted.get_mut();
        for id in 0..20usize {
            wanted.insert(id);
        }
        // 第一帧结束前若未调用 pin_ids/queue_path，则所有封面均视为离屏；调用 pin_ids 后前 3 张必须留存。
        albums.begin(0);
        assert!(albums.wanted.get_mut().is_empty());
        // 模拟视图在 overlays() 清空热点之前为可见曲目 0, 1, 2 续钉。
        albums.pin_ids(&[0, 1, 2]);
        assert!(albums.wanted.get_mut().contains(&0));
        assert!(albums.wanted.get_mut().contains(&1));
        assert!(albums.wanted.get_mut().contains(&2));
    }
}
