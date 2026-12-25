// 纵向或邻行滚动期间缓存静态横排的完整离屏位图，平移复用并同步回放热点与封面驻留。
use super::{optics, shelves::Item, *};
use std::cell::{Cell, RefCell};
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows_numerics::Matrix3x2;

const MAX_CACHED_ROWS: usize = 6;

struct CachedRow {
    key: u64,
    bitmap: ID2D1Bitmap1,
    src_rect: Rect,
    hotspots: Vec<(Rect, Action)>,
    pinned_covers: Vec<usize>,
}

#[derive(Default)]
pub(crate) struct RowCache {
    entries: RefCell<Vec<CachedRow>>,
    hits: Cell<u64>,
    misses: Cell<u64>,
}

impl RowCache {
    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
    }

    #[cfg(test)]
    pub fn stats(&self) -> (u64, u64) {
        (self.hits.get(), self.misses.get())
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn row_cache_key(
    m: &Model,
    row: Row,
    bounds: Rect,
    edges: (bool, bool),
    offset: f32,
    items: &[Item],
    first: usize,
    end: usize,
    dpi: u32,
    albums_revision: u64,
) -> Option<u64> {
    let any_motion = m.scroll != m.target || m.shell.carousels.any_row_moving();
    if !any_motion || m.shell.carousels.row_moving(row) {
        return None;
    }
    if inside(bounds, m.cursor.0, m.cursor.1) || m.shell.micro.moving_in(bounds) {
        return None;
    }
    let has_live_overlay = items.iter().take(end).skip(first).any(|&it| {
        if super::play_button::is_item_playing(m, it) {
            return true;
        }
        let act = super::play_button::play_action(m, it, Action::Do(Cmd::Block), false);
        super::play_button::loading(m, act)
    });
    if has_live_overlay {
        return None;
    }
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (row as u8).hash(&mut h);
    (bounds.right - bounds.left).to_bits().hash(&mut h);
    (bounds.bottom - bounds.top).to_bits().hash(&mut h);
    dpi.hash(&mut h);
    m.light.hash(&mut h);
    edges.hash(&mut h);
    offset.to_bits().hash(&mut h);
    albums_revision.hash(&mut h);
    m.media.revision.hash(&mut h);
    m.media.list_revision.hash(&mut h);
    m.online.hash_ui(&mut h);
    super::shelves::hash_visible_items(m, items, first, end, &mut h);
    m.playing().hash(&mut h);
    m.display_index().hash(&mut h);
    m.shell
        .micro
        .hash_hover_overlapping([Some(bounds), None], 0.0, m.cursor.0, m.cursor.1, &mut h);
    Some(h.finish())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_row(
    p: &Paint,
    gpu: &crate::gpu::Gpu,
    m: &mut Model,
    bounds: Rect,
    edges: (bool, bool),
    row_key: Option<u64>,
    strip_key: Option<u64>,
    fast_motion: bool,
    render: impl FnOnce(&mut Model) -> Result<()>,
) -> Result<()> {
    let Some(key) = row_key else {
        if fast_motion {
            let light = m.light;
            return optics::draw_fast_fade(p, bounds, edges, light, || render(m));
        }
        return optics::draw_cached(p, bounds, edges, strip_key, || render(m));
    };
    let cache = &p.carousel_optics.rows;
    {
        let entries = cache.entries.borrow();
        if let Some(hit) = entries.iter().find(|e| e.key == key) {
            gpu.profile_begin(crate::gpu::GpuStage::RowCacheBlit);
            unsafe {
                p.dc.DrawBitmap(
                    &hit.bitmap,
                    Some(&bounds),
                    1.0,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    Some(&hit.src_rect),
                    None,
                );
            }
            gpu.profile_end(crate::gpu::GpuStage::RowCacheBlit);
            for &(rel, act) in &hit.hotspots {
                m.register(
                    Rect {
                        left: rel.left,
                        top: rel.top + bounds.top,
                        right: rel.right,
                        bottom: rel.bottom + bounds.top,
                    },
                    act,
                );
            }
            p.albums.pin_ids(&hit.pinned_covers);
            m.shell.micro.keep_in(bounds);
            cache.hits.set(cache.hits.get().saturating_add(1));
            return Ok(());
        }
    }

    let row_w = (bounds.right - bounds.left).max(0.);
    let row_h = (bounds.bottom - bounds.top).max(0.);
    if row_w <= 1. || row_h <= 1. {
        return optics::draw_cached(p, bounds, edges, strip_key, || render(m));
    }

    let dc = &p.dc;
    let hot_start = m.hotspots.len();
    p.albums.begin_pin_record();
    gpu.profile_begin(crate::gpu::GpuStage::RowCacheBuild);
    let (bitmap, src_rect) = unsafe {
        let mut dpi_x = 96.0f32;
        let mut dpi_y = 96.0f32;
        dc.GetDpi(&mut dpi_x, &mut dpi_y);
        let scale_x = (dpi_x / 96.0).max(1.0);
        let scale_y = (dpi_y / 96.0).max(1.0);
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi_x,
            dpiY: dpi_y,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let size = D2D_SIZE_U {
            width: (row_w * scale_x).ceil().max(1.0) as u32,
            height: (row_h * scale_y).ceil().max(1.0) as u32,
        };
        let bitmap = dc.CreateBitmap(size, None, 0, &props)?;
        let original = dc.GetTarget()?;
        let mut prev_transform = Matrix3x2::identity();
        dc.GetTransform(&mut prev_transform);
        dc.SetTarget(&bitmap);
        dc.SetTransform(&Matrix3x2 {
            M11: 1.0,
            M22: 1.0,
            M31: -bounds.left,
            M32: -bounds.top,
            ..Default::default()
        });
        dc.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        let res = optics::draw_cached(p, bounds, edges, strip_key, || render(m));
        dc.SetTarget(&original);
        dc.SetTransform(&prev_transform);
        res?;
        gpu.profile_end(crate::gpu::GpuStage::RowCacheBuild);
        let src_rect = rect(0., 0., row_w, row_h);
        gpu.profile_begin(crate::gpu::GpuStage::RowCacheBlit);
        dc.DrawBitmap(
            &bitmap,
            Some(&bounds),
            1.0,
            D2D1_INTERPOLATION_MODE_LINEAR,
            Some(&src_rect),
            None,
        );
        gpu.profile_end(crate::gpu::GpuStage::RowCacheBlit);
        (bitmap, src_rect)
    };
    let pinned_covers = p.albums.finish_pin_record();
    let hotspots = m.hotspots[hot_start..]
        .iter()
        .map(|&(r, act)| {
            (
                Rect {
                    left: r.left,
                    top: r.top - bounds.top,
                    right: r.right,
                    bottom: r.bottom - bounds.top,
                },
                act,
            )
        })
        .collect();
    let mut entries = cache.entries.borrow_mut();
    if entries.len() >= MAX_CACHED_ROWS {
        entries.remove(0);
    }
    entries.push(CachedRow {
        key,
        bitmap,
        src_rect,
        hotspots,
        pinned_covers,
    });
    cache.misses.set(cache.misses.get().saturating_add(1));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::{Shelf, Song};

    #[test]
    fn equal_length_batch_replacement_invalidates_row_and_strip_cache_keys() {
        let mut m = Model::new();
        m.target = 120.;
        m.scroll = 40.;
        let mut s1 = Shelf::default();
        s1.source = "alpha".into();
        s1.id = "pl-1".into();
        s1.kind = "playlist".into();
        s1.name = "原歌单".into();
        s1.cover = "https://a.invalid/1.jpg".into();
        m.online.shelves.push(s1);
        let mut r1 = Song::default();
        r1.source = "alpha".into();
        r1.id = "s-1".into();
        r1.title = "原歌曲".into();
        r1.cover = "https://a.invalid/s1.jpg".into();
        m.online.recommend.push(r1);
        let bounds = rect(260., 200., 900., 260.);
        let shelf_items = [Item::Shelf(0, false)];
        let k_row_1 = row_cache_key(&m, Row::Recommended, bounds, (false, true), 0., &shelf_items, 0, 1, 96, 1);
        let k_strip_1 = super::super::shelves::strip_cache_key(&m, Row::Recommended, bounds, (false, true), 0., &shelf_items, 0, 1, 96, 1);

        // 等长整批替换为不同歌单与封面，不得复用旧行图或旧条带。
        let mut s2 = Shelf::default();
        s2.source = "alpha".into();
        s2.id = "pl-2".into();
        s2.kind = "playlist".into();
        s2.name = "新歌单".into();
        s2.cover = "https://a.invalid/2.jpg".into();
        m.online.shelves[0] = s2;
        let k_row_2 = row_cache_key(&m, Row::Recommended, bounds, (false, true), 0., &shelf_items, 0, 1, 96, 1);
        let k_strip_2 = super::super::shelves::strip_cache_key(&m, Row::Recommended, bounds, (false, true), 0., &shelf_items, 0, 1, 96, 1);
        assert!(k_row_1.is_some() && k_row_2.is_some() && k_row_1 != k_row_2);
        assert!(k_strip_1.is_some() && k_strip_2.is_some() && k_strip_1 != k_strip_2);
    }
}
