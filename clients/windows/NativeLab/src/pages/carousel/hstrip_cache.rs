// 活跃横向滚动期间按需缓存横排卡片条带位图，滚动帧仅平移贴图并叠加轻量边缘羽化，零启动预分配。
use super::{play_button, shelves::Item, *};
use std::cell::{Cell, RefCell};
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
};
use windows_numerics::{Matrix3x2, Vector2};

const MAX_CACHED_HSTRIPS: usize = 2;
const STRIP_PAD_X: f32 = 12.;
const MAX_STRIP_PX: f32 = 4096.;
const MAX_STRIP_DIP: f32 = 2800.;

struct CachedHStrip {
    row: Row,
    content_key: u64,
    chunk_first: usize,
    chunk_end: usize,
    origin_x: f32,
    strip_w: f32,
    strip_h: f32,
    bitmap: ID2D1Bitmap1,
    hotspots: Vec<(Rect, Action)>,
    pinned_covers: Vec<usize>,
}

#[derive(Default)]
pub(crate) struct HStripCache {
    entries: RefCell<Vec<CachedHStrip>>,
    hits: Cell<u64>,
    misses: Cell<u64>,
}

impl HStripCache {
    pub fn clear(&self) {
        self.entries.borrow_mut().clear();
    }

    #[cfg(test)]
    pub fn stats(&self) -> (u64, u64) {
        (self.hits.get(), self.misses.get())
    }
}

/// 计算单张水平条带覆盖的卡片区间：优先完整覆盖较小横排，超长横排按 4096px 纹理上限分段窗口化。
pub(super) fn chunk_window(
    first: usize,
    end: usize,
    total: usize,
    card_w: f32,
    step: f32,
    scale: f32,
) -> (usize, usize) {
    if total == 0 || first >= end {
        return (0, 0);
    }
    let max_dip = (MAX_STRIP_PX / scale.max(1.0)).floor().min(MAX_STRIP_DIP);
    let usable = (max_dip - STRIP_PAD_X * 2. - card_w).max(0.);
    let max_cards = (usable / step.max(1.)).floor() as usize + 1;
    let vis = end.saturating_sub(first);
    let cap = max_cards.max(vis).min(total);
    if cap >= total {
        return (0, total);
    }
    let extra = cap.saturating_sub(vis);
    let left_pad = extra / 2;
    let chunk_first = first.saturating_sub(left_pad);
    let chunk_end = (chunk_first + cap).min(total);
    let chunk_first = chunk_end.saturating_sub(cap);
    (chunk_first, chunk_end)
}

#[allow(clippy::too_many_arguments)]
fn strip_content_key(
    m: &Model,
    row: Row,
    strip_h: f32,
    items: &[Item],
    chunk_first: usize,
    chunk_end: usize,
    dpi: u32,
    albums_revision: u64,
) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (row as u8).hash(&mut h);
    strip_h.to_bits().hash(&mut h);
    dpi.hash(&mut h);
    m.light.hash(&mut h);
    albums_revision.hash(&mut h);
    m.media.revision.hash(&mut h);
    m.media.list_revision.hash(&mut h);
    m.online.hash_ui(&mut h);
    super::shelves::hash_visible_items(m, items, chunk_first, chunk_end, &mut h);
    m.playing().hash(&mut h);
    m.display_index().hash(&mut h);
    h.finish()
}

fn has_live_card(m: &Model, items: &[Item], first: usize, end: usize) -> bool {
    items.iter().take(end).skip(first).any(|&it| {
        if play_button::is_item_playing(m, it) {
            return true;
        }
        let act = play_button::play_action(m, it, Action::Do(Cmd::Block), false);
        play_button::loading(m, act)
    })
}

fn draw_motion_fades(p: &Paint, b: Rect, (left, right): (bool, bool), light: bool) {
    let w = (b.right - b.left).max(0.);
    if w <= 1. {
        return;
    }
    let idx = usize::from(light);
    let Ok(brushes) = p.carousel_optics.brushes() else {
        return;
    };
    unsafe {
        if left {
            let lw = (w * 0.04).max(24.).min(w);
            let brush = &brushes.motion_left[idx];
            brush.SetStartPoint(Vector2 { X: b.left, Y: b.top });
            brush.SetEndPoint(Vector2 {
                X: b.left + lw,
                Y: b.top,
            });
            p.dc.FillRectangle(
                &Rect {
                    left: b.left,
                    top: b.top,
                    right: b.left + lw,
                    bottom: b.bottom,
                },
                brush,
            );
        }
        if right {
            let rw = (w * 0.11).max(64.).min(w);
            let x0 = (b.right - rw).max(b.left);
            let brush = &brushes.motion_right[idx];
            brush.SetStartPoint(Vector2 { X: x0, Y: b.top });
            brush.SetEndPoint(Vector2 {
                X: b.right,
                Y: b.top,
            });
            p.dc.FillRectangle(
                &Rect {
                    left: x0,
                    top: b.top,
                    right: b.right,
                    bottom: b.bottom,
                },
                brush,
            );
        }
    }
}

fn blit_strip(
    p: &Paint,
    gpu: &crate::gpu::Gpu,
    m: &mut Model,
    entry: &CachedHStrip,
    bounds: Rect,
    edges: (bool, bool),
    offset: f32,
) {
    let dest_left = entry.origin_x - offset;
    let dest_right = dest_left + entry.strip_w;
    let vis_left = dest_left.max(bounds.left);
    let vis_right = dest_right.min(bounds.right);
    gpu.profile_begin(crate::gpu::GpuStage::RowCacheBlit);
    p.clip(bounds);
    if vis_right > vis_left {
        let src_left = vis_left - dest_left;
        let vis_w = vis_right - vis_left;
        let dst = rect(vis_left, bounds.top, vis_w, entry.strip_h);
        let src = rect(src_left, 0., vis_w, entry.strip_h);
        unsafe {
            p.dc.DrawBitmap(
                &entry.bitmap,
                Some(&dst),
                1.0,
                D2D1_INTERPOLATION_MODE_LINEAR,
                Some(&src),
                None,
            );
        }
    }
    draw_motion_fades(p, bounds, edges, m.light);
    p.unclip();
    gpu.profile_end(crate::gpu::GpuStage::RowCacheBlit);
    for &(rel, act) in &entry.hotspots {
        let shifted = Rect {
            left: (rel.left - offset).max(bounds.left),
            top: rel.top + bounds.top,
            right: (rel.right - offset).min(bounds.right),
            bottom: rel.bottom + bounds.top,
        };
        if shifted.right > shifted.left && shifted.bottom > shifted.top {
            m.register(shifted, act);
        }
    }
    p.albums.pin_ids(&entry.pinned_covers);
}

/// 活跃横向滚动时尝试命中或按需构建水平卡片条带位图；返回 `Ok(true)` 表示已渲染完毕。
#[allow(clippy::too_many_arguments)]
pub(super) fn try_draw_hscroll(
    scene: &Scene,
    m: &mut Model,
    row: Row,
    bounds: Rect,
    edges: (bool, bool),
    offset: f32,
    items: &[Item],
    first: usize,
    end: usize,
    card_w: f32,
    card_h: f32,
    step: f32,
) -> Result<bool> {
    if !m.shell.carousels.row_moving(row) || items.is_empty() || first >= end {
        return Ok(false);
    }
    let strip_h = (bounds.bottom - bounds.top).max(0.);
    if strip_h <= 1. {
        return Ok(false);
    }
    let p = &scene.p;
    let gpu = &scene.gpu;
    let dpi = gpu.dpi();
    let scale = gpu.scale();
    let albums_rev = p.albums.loaded_revision();
    let cache = &p.carousel_optics.hstrips;

    // 1. 先检查已有条带是否覆盖当前可见区间且内容未变。
    {
        let entries = cache.entries.borrow();
        for entry in entries.iter() {
            if entry.row == row && entry.chunk_first <= first && entry.chunk_end >= end {
                let key = strip_content_key(
                    m,
                    row,
                    strip_h,
                    items,
                    entry.chunk_first,
                    entry.chunk_end,
                    dpi,
                    albums_rev,
                );
                if entry.content_key == key && !has_live_card(m, items, entry.chunk_first, entry.chunk_end)
                {
                    blit_strip(p, gpu, m, entry, bounds, edges, offset);
                    cache.hits.set(cache.hits.get().saturating_add(1));
                    return Ok(true);
                }
            }
        }
    }

    // 2. 按需懒构建当前窗口条带位图（静息卡片态，避免滚动中卡片掠过指针反复抖动）。
    let (chunk_first, chunk_end) = chunk_window(first, end, items.len(), card_w, step, scale);
    if chunk_first >= chunk_end || has_live_card(m, items, chunk_first, chunk_end) {
        return Ok(false);
    }
    let inset = if row == Row::Mine { 10. } else { 4. };
    let origin_x = X + inset + chunk_first as f32 * step - STRIP_PAD_X;
    let end_x = X + inset + (chunk_end - 1) as f32 * step + card_w + STRIP_PAD_X;
    let strip_w = (end_x - origin_x).max(1.);
    let px_w = (strip_w * scale).ceil().max(1.0) as u32;
    let px_h = (strip_h * scale).ceil().max(1.0) as u32;
    if px_w > MAX_STRIP_PX as u32 || px_h > 2048 {
        return Ok(false);
    }

    let content_key = strip_content_key(
        m,
        row,
        strip_h,
        items,
        chunk_first,
        chunk_end,
        dpi,
        albums_rev,
    );
    let hot_start = m.hotspots.len();
    let saved_cursor = m.cursor;
    m.cursor = (-1000., -1000.);
    m.shell.micro.set_resting_bake(true);
    p.albums.begin_pin_record();
    gpu.profile_begin(crate::gpu::GpuStage::RowCacheBuild);
    let build_res: Result<ID2D1Bitmap1> = unsafe {
        let dc = &p.dc;
        let mut dpi_x = 96.0f32;
        let mut dpi_y = 96.0f32;
        dc.GetDpi(&mut dpi_x, &mut dpi_y);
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
        let bitmap = dc.CreateBitmap(D2D_SIZE_U { width: px_w, height: px_h }, None, 0, &props)?;
        let original = dc.GetTarget()?;
        let mut prev_transform = Matrix3x2::identity();
        dc.GetTransform(&mut prev_transform);
        dc.SetTarget(&bitmap);
        dc.SetTransform(&Matrix3x2 {
            M11: 1.0,
            M22: 1.0,
            M31: -origin_x,
            M32: -bounds.top,
            ..Default::default()
        });
        dc.Clear(Some(&D2D1_COLOR_F {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        }));
        let mut render_res = Ok(());
        for (n, &item) in items.iter().enumerate().take(chunk_end).skip(chunk_first) {
            let x = X + inset + n as f32 * step;
            if let Err(err) = scene.shelf_card(m, row, item, rect(x, bounds.top + 8., card_w, card_h)) {
                render_res = Err(err);
                break;
            }
        }
        dc.SetTarget(&original);
        dc.SetTransform(&prev_transform);
        render_res?;
        Ok(bitmap)
    };
    gpu.profile_end(crate::gpu::GpuStage::RowCacheBuild);
    m.shell.micro.set_resting_bake(false);
    m.cursor = saved_cursor;
    let pinned_covers = p.albums.finish_pin_record();
    let hotspots: Vec<(Rect, Action)> = m.hotspots[hot_start..]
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
    m.hotspots.truncate(hot_start);
    let bitmap = build_res?;
    let entry = CachedHStrip {
        row,
        content_key,
        chunk_first,
        chunk_end,
        origin_x,
        strip_w,
        strip_h,
        bitmap,
        hotspots,
        pinned_covers,
    };
    blit_strip(p, gpu, m, &entry, bounds, edges, offset);
    let mut entries = cache.entries.borrow_mut();
    entries.retain(|e| e.row != row);
    if entries.len() >= MAX_CACHED_HSTRIPS {
        entries.remove(0);
    }
    entries.push(entry);
    cache.misses.set(cache.misses.get().saturating_add(1));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunk_window_covers_small_carousels_and_clamps_wide_carousels_safely() {
        // 12 张推荐歌单卡（step=184）：整行宽约 2220 DIP，单张条带完整覆盖 [0..12]。
        assert_eq!(chunk_window(0, 6, 12, 168., 184., 1.0), (0, 12));
        // 40 张精选大卡（step=242）：受 2800 DIP / 4096 px 上限约束，以可见窗口为中心取分段。
        let (a, b) = chunk_window(12, 16, 40, 226., 242., 1.0);
        assert!(a <= 12 && b >= 16);
        let span_dip = (b - a - 1) as f32 * 242. + 226. + STRIP_PAD_X * 2.;
        assert!(span_dip <= MAX_STRIP_DIP + 1.);
        // 高 DPI (200%) 同步收窄逻辑宽度，保证物理纹理宽 <= 4096 px。
        let (ha, hb) = chunk_window(12, 16, 40, 226., 242., 2.0);
        assert!(ha <= 12 && hb >= 16);
        let hi_px = ((hb - ha - 1) as f32 * 242. + 226. + STRIP_PAD_X * 2.) * 2.0;
        assert!(hi_px <= MAX_STRIP_PX + 2.);
    }
}
