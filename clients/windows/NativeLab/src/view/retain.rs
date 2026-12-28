// 仅工作区滚动时复用持久画布中的侧栏（含液态玻璃），并按脏区精确失效玻璃模糊缓存。
use super::{
    cache::{hash_common_backdrop, rects_overlap_padded},
    ScrollThumb,
};
use crate::{
    gpu::Gpu,
    model::{Action, Model, Page},
    paint::{inside, rect, Paint, Rect},
    shell::Edit,
};
use std::hash::{DefaultHasher, Hash, Hasher};

/// 启动前 12 帧按预算切片远程封面拉取，首帧及封面流式水合期缓建横排右缘模糊，优先排入当前播放曲目封面。
pub(crate) fn begin_startup_slice(p: &Paint, m: &mut Model, is_capture: bool) {
    let defer_all = !is_capture && (p.albums.is_first_frame() || p.albums.startup_hydrating_covers(m));
    p.albums.set_first_frame_slice(defer_all);
    // 封面水合完成后，启动窗口内每帧最多升级 1 条横排右缘高斯柔焦，平滑分摊首屏后帧峰值。
    let blur_budget = if is_capture || !p.albums.in_startup_window() {
        u8::MAX
    } else if defer_all {
        0
    } else {
        1
    };
    p.albums.set_startup_blur_budget(blur_budget);
    m.online
        .begin_cover_budget((!is_capture && p.albums.in_startup_window()).then_some(3));
    let cur = m.display_index();
    if let Some(url) = m.shell.covers.get(&cur) {
        if let Some(path) = m.online.cover_priority(url) {
            p.queue_path_priority(cur, &path);
        }
    }
    p.queue_cover_priority(m, cur);
}

/// 帧尾收敛首帧切片标志：若有延迟的右缘柔焦或被预算节流的远程封面，唤醒下一帧平滑补齐，杜绝永久占位。
pub(crate) fn finish_startup_slice(p: &Paint, m: &Model, is_capture: bool) -> bool {
    p.albums.set_first_frame_slice(false);
    let deferred = p.albums.take_deferred_blur() || m.online.has_deferred_covers();
    if deferred && !is_capture {
        crate::window_loop::notify_async_ready();
    }
    deferred
}

/// 将当前可见曲目热点对应的本地/在线封面排入解码并驻留，避免模态弹层清空热点前导致封面被淘汰。
pub(crate) fn queue_hotspot_covers(p: &Paint, m: &mut Model, w: f32, h: f32) {
    let cur = m.display_index();
    for (r, a) in m.hotspots.iter().rev() {
        if let Action::Select(i)
        | Action::Do(crate::shell::Cmd::Play(i) | crate::shell::Cmd::QueuePlay(i)) = a
        {
            if r.bottom > 0. && r.top < h && r.left < w && r.right > r.left {
                if let Some(url) = m.shell.covers.get(i) {
                    let size = if *i == cur {
                        crate::online::CoverSize::Full
                    } else {
                        crate::online::CoverSize::for_extent(
                            (r.right - r.left).min(r.bottom - r.top),
                        )
                    };
                    if let Some(path) = m.online.cover_sized(url, size) {
                        p.queue_path_sized(*i, &path, size.is_full());
                    }
                } else {
                    p.queue_cover(m, *i);
                }
            }
        }
    }
}

pub(crate) struct RetainedSidebar {
    pub key: u64,
    pub seam_x: f32,
    pub hotspots: Vec<(Rect, Action)>,
    pub scrollbar: Option<ScrollThumb>,
    pub bar_edge: Option<f32>,
    pub pinned_covers: Vec<usize>,
    pub pending_remote_urls: Vec<String>,
}

impl RetainedSidebar {
    /// 侧栏首绘时仍在下载或被延迟的独占远程图一旦就绪或可发起拉取，必须失效侧栏缓存以触发加载与上传。
    pub(crate) fn has_ready_pending_remote(&self, online: &crate::online::Online) -> bool {
        self.pending_remote_urls
            .iter()
            .any(|url| online.cover_needs_redraw_for_sidebar(url))
    }
}

pub(crate) struct PrevBackdrop {
    base_version: u64,
    scroll: f32,
    side_offset: f32,
    ws_bar_opacity: f32,
    ws_bar_hover: bool,
    side_bar_opacity: f32,
    carousel_states: [(Option<Rect>, f32); 5],
    hover_bar: u64,
    hover_area: u64,
    chrome_v: f32,
    detail_tools_v: f32,
}

fn hover_sig_for(m: &Model, zone: Option<Rect>) -> u64 {
    let over_overlay = m.shell.panel.is_some()
        || m.shell.edit.is_some_and(|k| k != Edit::Search)
        || m.cursor.0 < 240.
        || m.shell
            .bar
            .is_some_and(|r| inside(r, m.cursor.0, m.cursor.1))
        || m.shell
            .area
            .is_some_and(|r| inside(r, m.cursor.0, m.cursor.1));
    if over_overlay {
        return 0;
    }
    let Some(z) = zone else {
        return 0;
    };
    let mut h = DefaultHasher::new();
    if let Some((idx, r, action)) = m.hit_rect_slot(m.cursor.0, m.cursor.1) {
        if rects_overlap_padded(r, z, 40.0) {
            (idx, action, m.captured()).hash(&mut h);
        }
    }
    m.shell
        .micro
        .hash_hover_overlapping([Some(z), None], 40.0, m.cursor.0, m.cursor.1, &mut h);
    h.finish()
}

fn union_rect(a: Option<Rect>, b: Option<Rect>) -> Option<Rect> {
    match (a, b) {
        (Some(x), Some(y)) => Some(Rect {
            left: x.left.min(y.left),
            top: x.top.min(y.top),
            right: x.right.max(y.right),
            bottom: x.bottom.max(y.bottom),
        }),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

/// 计算稳定基础背景版本号，并仅使本帧实际变化区域相交的玻璃模糊槽位失效。
#[allow(clippy::too_many_arguments)]
pub(crate) fn sync_backdrop_regions(
    prev: &mut Option<PrevBackdrop>,
    gpu: &mut Gpu,
    m: &Model,
    p: &Paint,
    w: f32,
    h_dip: f32,
    dpi: u32,
    eco_glass: bool,
    carousel_states: [(Option<Rect>, f32); 5],
) -> u64 {
    let f = m.stage.frame;
    let full_dynamic = m.stage.open
        || f.opacity > 0.001
        || m.stage.moving()
        || m.wave.is_some()
        || m.crossfade < 1.0
        || matches!(m.page, Page::Wall | Page::Flow);

    let mut h = DefaultHasher::new();
    hash_common_backdrop(m, p, w, h_dip, dpi, eco_glass, &mut h);
    m.shell.panel.hash(&mut h);
    m.shell.leaving.hash(&mut h);
    m.shell.edit.filter(|k| *k != Edit::Search).hash(&mut h);
    (m.shell.ttl > 0.).hash(&mut h);
    let base_version = h.finish() & !(1u64 << 63);

    if full_dynamic {
        *prev = None;
        gpu.invalidate_blur_all();
        return base_version | (1u64 << 63);
    }

    let ws_bar_opacity = m.shell.scrolling.bars[0].opacity.v;
    let ws_bar_hover = m.cursor.0 > w - 15. && m.cursor.1 >= 51.;
    let side_bar_opacity = m.shell.scrolling.bars[1].opacity.v;
    let hover_bar = hover_sig_for(m, m.shell.bar);
    let hover_area = hover_sig_for(m, m.shell.area);
    let chrome_v = m.shell.chrome.v;
    let detail_tools_v = m.shell.detail_tools.v;

    if let Some(last) = prev.as_ref() {
        if last.base_version != base_version {
            gpu.invalidate_blur_all();
        } else {
            if last.scroll.to_bits() != m.scroll.to_bits() {
                gpu.invalidate_blur_region(rect(240., 0., (w - 240.).max(0.), h_dip), 0.0);
            }
            if last.side_offset.to_bits() != m.shell.side_offset.to_bits()
                || last.side_bar_opacity.to_bits() != side_bar_opacity.to_bits()
            {
                gpu.invalidate_blur_region(rect(0., 0., 240., h_dip), 0.0);
            }
            for (&(prev_bounds, prev_val), &(cur_bounds, cur_val)) in
                last.carousel_states.iter().zip(carousel_states.iter())
            {
                if prev_val.to_bits() != cur_val.to_bits() {
                    if let Some(region) = union_rect(prev_bounds, cur_bounds) {
                        gpu.invalidate_blur_region(region, 8.0);
                    } else {
                        gpu.invalidate_blur_region(rect(240., 0., (w - 240.).max(0.), h_dip), 0.0);
                    }
                }
            }
            if last.ws_bar_opacity.to_bits() != ws_bar_opacity.to_bits()
                || last.ws_bar_hover != ws_bar_hover
            {
                gpu.invalidate_blur_region(
                    rect((w - 14.).max(0.), 51., 14., (h_dip - 58.).max(0.)),
                    0.0,
                );
            }
            if last.hover_bar != hover_bar {
                if let Some(bar) = m.shell.bar {
                    gpu.invalidate_blur_region(bar, 40.0);
                }
            }
            if last.hover_area != hover_area || last.chrome_v.to_bits() != chrome_v.to_bits() {
                if let Some(area) = m.shell.area {
                    gpu.invalidate_blur_region(area, 40.0);
                }
            }
            if last.detail_tools_v.to_bits() != detail_tools_v.to_bits() {
                if let Some(dz) = m.shell.detail_zone {
                    gpu.invalidate_blur_region(dz, 40.0);
                }
            }
        }
    } else {
        gpu.invalidate_blur_all();
    }

    *prev = Some(PrevBackdrop {
        base_version,
        scroll: m.scroll,
        side_offset: m.shell.side_offset,
        ws_bar_opacity,
        ws_bar_hover,
        side_bar_opacity,
        carousel_states,
        hover_bar,
        hover_area,
        chrome_v,
        detail_tools_v,
    });
    base_version
}

/// 计算侧栏可复用签名：未命中侧栏交互且无覆盖浮层时，允许工作区滚动直接沿用持久画布中的侧栏。
#[allow(clippy::too_many_arguments)]
pub(crate) fn sidebar_cache_key(
    m: &Model,
    p: &Paint,
    w: f32,
    h_dip: f32,
    dpi: u32,
    eco_glass: bool,
    seam_x: f32,
    scroll_fade_alpha: f32,
) -> Option<u64> {
    let f = m.stage.frame;
    if m.stage.open
        || m.stage.moving()
        || f.opacity > 0.001
        || m.wave.is_some()
        || m.shell.panel.is_some()
        || m.shell.edit.is_some_and(|k| k != Edit::Search)
        || m.shell.ttl > 0.0
        || m.shell.focus.is_some()
    {
        return None;
    }
    let in_sidebar = m.cursor.0 >= 0.0 && m.cursor.0 < 240.0 && m.cursor.1 >= 0.0;
    if in_sidebar || m.shell.micro.moving_in(rect(0., 0., 240., h_dip)) {
        return None;
    }
    if seam_x > 240.0 {
        let artist_hero = m.page == Page::Remote
            && !m.shell.ranking
            && m.shell.detail.as_ref().is_some_and(|d| d.kind == "artist");
        if matches!(m.page, Page::Wall | Page::Flow | Page::Search) || artist_hero {
            return None;
        }
    }
    let mut h = DefaultHasher::new();
    w.to_bits().hash(&mut h);
    h_dip.to_bits().hash(&mut h);
    dpi.hash(&mut h);
    m.shell.maximized.hash(&mut h);
    m.light.hash(&mut h);
    eco_glass.hash(&mut h);
    std::mem::discriminant(&m.page).hash(&mut h);
    if let Page::Playlist(i) = m.page {
        i.hash(&mut h);
    }
    if let Some(d) = &m.shell.detail {
        (&d.source, &d.id, &d.kind).hash(&mut h);
    }
    m.shell.side_offset.to_bits().hash(&mut h);
    m.shell.scrolling.bars[1].opacity.v.to_bits().hash(&mut h);
    m.online.selected.hash(&mut h);
    m.online.update_count().hash(&mut h);
    m.online.release.has_offer().hash(&mut h);
    m.online.catalog.iter().filter(|c| c.update).count().hash(&mut h);
    m.online.plugins.len().hash(&mut h);
    for pl in &m.online.plugins {
        (&pl.id, &pl.name, pl.enabled, pl.logged_in, &pl.avatar, &pl.nickname, pl.update)
            .hash(&mut h);
    }
    m.online.shelves.len().hash(&mut h);
    for s in m.online.shelves.iter().filter(|s| s.account && s.kind == "playlist") {
        (&s.source, &s.id, &s.name, &s.cover, &s.group, s.track_count).hash(&mut h);
    }
    m.shell.ui_rev.hash(&mut h);
    m.shell.prefs.desktop.hash(&mut h);
    m.shell.busy.hash(&mut h);
    m.media.revision.hash(&mut h);
    m.media.list_revision.hash(&mut h);
    m.media.favorites_revision.hash(&mut h);
    m.online
        .likes_count_for(m.media.favorites.len(), m.media.local_favorites_count())
        .hash(&mut h);
    p.albums.loaded_revision().hash(&mut h);
    if seam_x > 240.0 {
        scroll_fade_alpha.to_bits().hash(&mut h);
    }
    Some(h.finish())
}
