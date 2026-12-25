// 静态离屏场景缓存键、玻璃背景版本号与稳态进度条脏矩形增量刷新判定。
use crate::{
    model::{Model, Page},
    paint::{inside, rect, Paint, Rect},
};
use std::hash::{DefaultHasher, Hash, Hasher};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

#[derive(Default)]
pub(crate) struct CacheState {
    pub slider_rect: Option<Rect>,
    pub wave_spots: Vec<(Rect, D2D1_COLOR_F)>,
    pub last_progress_q: Option<u32>,
    pub dynamic_backdrop_seq: u64,
}

impl CacheState {
    pub fn reset(&mut self) {
        self.slider_rect = None;
        self.wave_spots.clear();
        self.last_progress_q = None;
    }
}

/// 仅在静止的非舞台浏览态启用整帧离屏静态缓存（排除舞台、波纹、弹层、编辑框及任意过渡动画）。
pub(crate) fn static_cache_eligible(m: &Model) -> bool {
    let f = m.stage.frame;
    !m.stage.open
        && !m.stage.moving()
        && f.opacity <= 0.001
        && f.bar_opacity >= 0.999
        && f.bar_y.abs() <= 0.001
        && m.wave.is_none()
        && m.shell.panel.is_none()
        && m.shell.edit.is_none()
        && m.shell.ttl <= 0.0
        && m.shell.chrome.v <= 0.001
        && m.shell.lift.v <= 0.001
        && m.shell.glow.v <= 0.001
        && m.shell.scrub.v <= 0.001
        && m.shell.thumb.v <= 0.001
        && m.shell.stretch.v <= 0.001
        && m.shell.micro.hud <= 0.0
        && !m.shell.moving()
        && !m.shell.carousels.moving()
        && !m.animated()
        && m.crossfade >= 1.0
        && m.loading == 0.0
        && m.scroll == m.target
        && !matches!(m.page, Page::Wall | Page::Flow)
        && m.shell.focus.is_none()
        && !(inside(rect(152., 18., 74., 25.), m.cursor.0, m.cursor.1)
            && m.online.update_count() > 0)
}

fn hash_page(page: Page, h: &mut impl Hasher) {
    std::mem::discriminant(&page).hash(h);
    match page {
        Page::Playlist(i) | Page::Album(i) | Page::Artist(i) => i.hash(h),
        Page::Browse(row) => (row as u8).hash(h),
        _ => {}
    }
}

fn hash_common_backdrop(
    m: &Model,
    p: &Paint,
    w: f32,
    h_dip: f32,
    dpi: u32,
    eco_glass: bool,
    h: &mut impl Hasher,
) {
    w.to_bits().hash(h);
    h_dip.to_bits().hash(h);
    dpi.hash(h);
    m.shell.maximized.hash(h);
    m.light.hash(h);
    eco_glass.hash(h);
    hash_page(m.page, h);
    m.scroll.to_bits().hash(h);
    m.target.to_bits().hash(h);
    m.shell.side_offset.to_bits().hash(h);
    m.shell.carousels.hash_state(h);
    m.demo().hash(h);
    m.media.revision.hash(h);
    m.media.tracks.len().hash(h);
    m.media.queue.len().hash(h);
    m.media.favorites.len().hash(h);
    m.media.history.len().hash(h);
    m.media.records.len().hash(h);
    m.media.playlists.len().hash(h);
    m.media.status.hash(h);
    m.media.importing.hash(h);
    m.media.sleep_left().hash(h);
    p.albums.loaded_revision().hash(h);
    m.online.hash_ui(h);
    m.shell.heading.hash(h);
    m.shell.query.hash(h);
    m.shell.search_section.hash(h);
    m.shell.show_bio.hash(h);
    m.shell.ranking.hash(h);
    m.shell.advanced_sources.hash(h);
    m.shell.old_likes_scope.hash(h);
    m.shell.collapsed_groups.len().hash(h);
    m.shell.followed.len().hash(h);
    m.shell.covers.len().hash(h);
    if let Some(d) = &m.shell.detail {
        (&d.source, &d.id, &d.kind, &d.name).hash(h);
    }
    if let Some((i, s)) = &m.shell.current {
        (*i, &s.source, &s.id).hash(h);
    }
    let prefs = &m.shell.prefs;
    (
        prefs.offset,
        prefs.dark,
        prefs.tray,
        prefs.exit,
        prefs.pinned,
        prefs.desktop,
        prefs.hotkeys,
        prefs.compact,
        prefs.show_lyrics,
        prefs.eco_glass,
    )
        .hash(h);
    (
        std::mem::discriminant(&prefs.favorites_sort),
        &prefs.source,
        &prefs.primary_source,
        &prefs.source_order,
        prefs.platform_qualities.len(),
    )
        .hash(h);
    m.shell.scrolling.bars[0].opacity.v.to_bits().hash(h);
    m.shell.scrolling.bars[1].opacity.v.to_bits().hash(h);
}

/// 静态整帧缓存键：包含除播放进度秒数外的全部画面输入。
pub(crate) fn static_scene_key(
    m: &Model,
    p: &Paint,
    w: f32,
    h_dip: f32,
    dpi: u32,
    eco_glass: bool,
) -> u64 {
    let mut h = DefaultHasher::new();
    hash_common_backdrop(m, p, w, h_dip, dpi, eco_glass, &mut h);
    let selected = m.display_index();
    selected.hash(&mut h);
    m.playing().hash(&mut h);
    (m.media.mode as u8).hash(&mut h);
    m.media.volume().to_bits().hash(&mut h);
    m.duration().to_bits().hash(&mut h);
    m.media.favorites.contains(&selected).hash(&mut h);
    if selected != usize::MAX {
        let (title, artist) = m.info(selected);
        title.hash(&mut h);
        artist.hash(&mut h);
        if let Some(t) = m.media.tracks.get(selected) {
            t.album.hash(&mut h);
        }
    }
    m.cursor.0.to_bits().hash(&mut h);
    m.cursor.1.to_bits().hash(&mut h);
    m.captured().hash(&mut h);
    h.finish()
}

/// 液态玻璃背景版本号：当底层页面静态时保持恒定，悬停播放条/标题栏或操作弹层时零模糊通道复用。
pub(crate) fn backdrop_version(
    cache: &mut CacheState,
    m: &Model,
    p: &Paint,
    w: f32,
    h_dip: f32,
    dpi: u32,
    eco_glass: bool,
) -> u64 {
    let f = m.stage.frame;
    let backdrop_moving = m.stage.open
        || f.opacity > 0.001
        || m.stage.moving()
        || m.wave.is_some()
        || m.scroll != m.target
        || m.shell.carousels.moving()
        || m.crossfade < 1.0
        || m.loading > 0.0
        || matches!(m.page, Page::Wall | Page::Flow);
    if backdrop_moving {
        cache.dynamic_backdrop_seq = cache.dynamic_backdrop_seq.wrapping_add(1);
        return cache.dynamic_backdrop_seq | (1u64 << 63);
    }
    let mut h = DefaultHasher::new();
    hash_common_backdrop(m, p, w, h_dip, dpi, eco_glass, &mut h);
    // 仅当指针落在页面正文而非悬浮条/顶栏/弹层内时纳入指针坐标，避免卡片悬停改变背景后缓存陈旧。
    let over_overlay = m.shell.panel.is_some()
        || m.shell.edit.is_some()
        || m.shell
            .bar
            .is_some_and(|r| inside(r, m.cursor.0, m.cursor.1))
        || m.shell
            .area
            .is_some_and(|r| inside(r, m.cursor.0, m.cursor.1));
    if !over_overlay {
        m.cursor.0.to_bits().hash(&mut h);
        m.cursor.1.to_bits().hash(&mut h);
        m.captured().hash(&mut h);
    }
    h.finish() & !(1u64 << 63)
}

/// 按物理像素的 0.25 像素粒度量化进度条填充长度，消除视觉不可见步进触发的无意义重绘。
pub(crate) fn quantize_slider_progress(m: &Model, slider_rect: Rect, scale: f32) -> u32 {
    let dur = m.duration();
    if dur <= 0.0001 {
        return 0;
    }
    let ratio = (m.time() / dur).clamp(0.0, 1.0);
    let span_px = ((slider_rect.right - slider_rect.left) * scale).max(1.0);
    (ratio * span_px * 4.0).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Action;

    #[test]
    fn static_eligibility_tracks_steady_non_stage_playback() {
        let mut m = Model::fixture();
        m.tick(0.0);
        m.click(Action::Toggle);
        assert!(m.playing());
        assert!(static_cache_eligible(&m));

        m.click(Action::Stage);
        assert!(!static_cache_eligible(&m));
        m.click(Action::Stage);
        m.tick(0.5);
        assert!(static_cache_eligible(&m));

        m.show_panel(crate::shell::Panel::Queue);
        assert!(!static_cache_eligible(&m));
    }

    #[test]
    fn slider_progress_quantization_skips_subpixel_jitter() {
        let mut m = Model::fixture();
        let slider = rect(400., 800., 360., 13.5);
        let q0 = quantize_slider_progress(&m, slider, 1.0);
        // 56s 演示曲目在 360px 轨上 0.005s 仅移动 0.032px，量化值不变。
        m.tick(0.005);
        assert_eq!(q0, quantize_slider_progress(&m, slider, 1.0));
        m.click(Action::Toggle);
        m.tick(0.5);
        assert_ne!(q0, quantize_slider_progress(&m, slider, 1.0));
    }
}
