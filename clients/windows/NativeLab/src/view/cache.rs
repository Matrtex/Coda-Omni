// 静态离屏场景缓存键、玻璃背景版本号、稳态声波/捕捉防抖与 1px 进度条量化判定。
use crate::{
    model::{Model, Page},
    paint::{inside, rect, Paint, Rect},
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant},
};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;

/// 稳态声波徽标刷新间隔（~6.25 Hz），避免仅声波可见时锁死高频整窗呈帧。
pub(crate) const WAVE_FRAME_INTERVAL: Duration = Duration::from_millis(160);
/// 瞬态连续重绘期间的静态缓存捕捉防抖窗口：连续两帧同键或超过防抖窗口才执行离屏拷贝。
pub(crate) const STATIC_CAPTURE_DEBOUNCE: Duration = Duration::from_millis(120);

#[derive(Default)]
pub(crate) struct CacheState {
    pub slider_rect: Option<Rect>,
    pub wave_spots: Vec<(Rect, D2D1_COLOR_F)>,
    pub last_progress_q: Option<u32>,
    pub last_wave_at: Option<Instant>,
    pub pending_static_key: Option<u64>,
    pub last_miss_at: Option<Instant>,
    pub stage_idle_sig: Option<u64>,
    pub prev_backdrop: Option<super::retain::PrevBackdrop>,
    pub retained_sidebar: Option<super::retain::RetainedSidebar>,
}

impl CacheState {
    pub fn reset(&mut self) {
        self.slider_rect = None;
        self.wave_spots.clear();
        self.last_progress_q = None;
        self.last_wave_at = None;
        self.stage_idle_sig = None;
    }

    pub fn clear_debounce(&mut self) {
        self.pending_static_key = None;
        self.last_miss_at = None;
    }

    pub fn clear_retained(&mut self) {
        self.prev_backdrop = None;
        self.retained_sidebar = None;
    }
}

/// 在静止的非舞台浏览态启用整帧离屏静态缓存（允许已稳态悬停在播放条或顶栏，排除拖动/擦洗与任意过渡动画）。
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
        && m.shell.scrub.v <= 0.001
        && m.shell.thumb.v <= 0.001
        && m.shell.stretch.v <= 0.001
        && m.shell.micro.hud <= 0.0
        && !m.shell.moving()
        && !m.shell.carousels.moving()
        && !m.animated()
        && !m.online.loading_images()
        && !m.online.has_deferred_covers()
        && m.crossfade >= 1.0
        && m.loading == 0.0
        && m.scroll == m.target
        && !matches!(m.page, Page::Wall | Page::Flow)
        && m.shell.index.drag.is_none()
        && m.shell.focus.is_none()
        && !(inside(rect(152., 18., 74., 25.), m.cursor.0, m.cursor.1)
            && (m.online.update_count() > 0 || m.online.force_update_banner().is_some()))
}

pub(crate) fn rects_overlap_padded(a: Rect, b: Rect, pad: f32) -> bool {
    a.right > b.left - pad
        && a.left < b.right + pad
        && a.bottom > b.top - pad
        && a.top < b.bottom + pad
}

fn hash_page(page: Page, h: &mut impl Hasher) {
    std::mem::discriminant(&page).hash(h);
    match page {
        Page::Playlist(i) | Page::Album(i) | Page::Artist(i) => i.hash(h),
        Page::Browse(row) => (row as u8).hash(h),
        _ => {}
    }
}

pub(crate) fn hash_common_backdrop(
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
    m.demo().hash(h);
    m.media.revision.hash(h);
    m.media.favorites_revision.hash(h);
    m.media.list_revision.hash(h);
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
    m.shell.ui_rev.hash(h);
    m.shell.prefs_rev.hash(h);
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
        prefs.animation_fps,
        prefs.ui_scale,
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
}

/// 静态整帧缓存键：仅纳入语义悬停与稳态动画值，剔除原始光标像素坐标以根治鼠标移动击穿缓存。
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
    m.scroll.to_bits().hash(&mut h);
    m.target.to_bits().hash(&mut h);
    m.shell.side_offset.to_bits().hash(&mut h);
    m.shell.carousels.hash_state(&mut h);
    m.shell.scrolling.bars[0].opacity.v.to_bits().hash(&mut h);
    m.shell.scrolling.bars[1].opacity.v.to_bits().hash(&mut h);
    let selected = m.display_index();
    selected.hash(&mut h);
    m.playing().hash(&mut h);
    (m.media.mode as u8).hash(&mut h);
    m.media.volume().to_bits().hash(&mut h);
    m.duration().to_bits().hash(&mut h);
    m.favorite_checked(selected).hash(&mut h);
    if selected != usize::MAX {
        let (title, artist) = m.info(selected);
        title.hash(&mut h);
        artist.hash(&mut h);
        if let Some(t) = m.media.tracks.get(selected) {
            t.album.hash(&mut h);
        }
    }
    m.shell.chrome.v.to_bits().hash(&mut h);
    m.shell.lift.v.to_bits().hash(&mut h);
    m.shell.glow.v.to_bits().hash(&mut h);
    m.shell.detail_tools.v.to_bits().hash(&mut h);
    m.hit_slot(m.cursor.0, m.cursor.1).hash(&mut h);
    m.shell.micro.hash_hover(m.cursor.0, m.cursor.1, &mut h);
    (m.cursor.0 > w - 15. && m.cursor.1 >= 51.).hash(&mut h);
    m.shell
        .detail_zone
        .is_some_and(|r| inside(r, m.cursor.0, m.cursor.1))
        .hash(&mut h);
    (m.online.update_count() > 0 && inside(rect(152., 18., 74., 25.), m.cursor.0, m.cursor.1))
        .hash(&mut h);
    m.captured().hash(&mut h);
    h.finish()
}

/// 舞台完全展开且处于无连续动画的静置态（如普通行级 LRC 两句之间或暂停态）时，跳过无视觉变化的重复 Present。
pub(crate) fn stage_idle_eligible(m: &Model, p: &Paint) -> bool {
    let f = m.stage.frame;
    m.stage.open
        && !m.stage.moving()
        && (f.scale - 1.0).abs() < 0.001
        && f.y.abs() < 0.5
        && f.opacity >= 0.999
        && !m.animated()
        && m.wave.is_none()
        && m.crossfade >= 0.999
        && m.shell.panel.is_none()
        && m.shell.edit.is_none()
        && !m.shell.droplet.visible()
        && m.shell.index.drag.is_none()
        && m.shell.focus.is_none()
        && m.shell.ttl <= 0.0
        && m.shell.micro.hud <= 0.0
        && !m.online.loading_images()
        && !p.albums.stage_backdrop_fading()
        && !p.albums.has_pending_for_view(m)
}

/// 舞台静置跳帧签名：涵盖底图、歌词高亮句与偏移、悬停热点、秒级时钟及 1px 量化进度条。
pub(crate) fn stage_idle_key(
    m: &Model,
    p: &Paint,
    w: f32,
    h_dip: f32,
    dpi: u32,
    scale: f32,
) -> u64 {
    let mut h = DefaultHasher::new();
    let id = m.display_index();
    let layout = crate::stage::layout::StageLayout::compute(w, h_dip);
    w.to_bits().hash(&mut h);
    h_dip.to_bits().hash(&mut h);
    dpi.hash(&mut h);
    m.shell.maximized.hash(&mut h);
    m.light.hash(&mut h);
    m.demo().hash(&mut h);
    id.hash(&mut h);
    p.albums.stage_luminance(id).to_bits().hash(&mut h);
    p.albums.loaded_revision().hash(&mut h);
    p.albums.stage_backdrop_revision().hash(&mut h);
    m.playing().hash(&mut h);
    (m.media.mode as u8).hash(&mut h);
    m.media.volume().to_bits().hash(&mut h);
    (m.media.sleep_left() > 0).hash(&mut h);
    m.favorite_checked(id).hash(&mut h);
    let (title, artist) = m.info(id);
    title.hash(&mut h);
    artist.hash(&mut h);
    if let Some(t) = m.media.tracks.get(id) {
        t.album.hash(&mut h);
    }
    m.active().hash(&mut h);
    let now = m.smooth_time() + m.shell.prefs.offset as f64 * 0.5;
    for index in m.media.active_backing(now) {
        index.hash(&mut h);
    }
    m.lyrics.offset.to_bits().hash(&mut h);
    m.lyrics.manual.hash(&mut h);
    m.media.lyrics_revision.hash(&mut h);
    m.lyrics_state().hash(&mut h);
    m.shell.prefs.show_lyrics.hash(&mut h);
    m.shell.prefs.offset.hash(&mut h);
    m.online.hash_ui(&mut h);
    m.online.current_quality_id.hash(&mut h);
    m.online.qualities.len().hash(&mut h);
    m.online.supports_quality_switch.hash(&mut h);
    m.media.waiting_for_stream().hash(&mut h);
    m.media.switching_quality(id).hash(&mut h);
    m.shell.resolve.is_some().hash(&mut h);
    (m.shell.auto_skip.failed_track == Some(id)).hash(&mut h);
    m.hit_slot(m.cursor.0, m.cursor.1).hash(&mut h);
    m.shell.micro.hash_hover(m.cursor.0, m.cursor.1, &mut h);
    m.captured().hash(&mut h);
    (m.time().max(0.) as u32).hash(&mut h);
    (m.duration().max(0.) as u32).hash(&mut h);
    quantize_slider_progress(m, layout.progress_bar, scale).hash(&mut h);
    h.finish()
}

/// 按 1.0 物理像素粒度量化进度条填充长度，将稳态播放呈帧频率降至视觉实际前进所需的约 2 Hz。
pub(crate) fn quantize_slider_progress(m: &Model, slider_rect: Rect, scale: f32) -> u32 {
    let dur = m.duration();
    if dur <= 0.0001 {
        return 0;
    }
    let ratio = (m.time() / dur).clamp(0.0, 1.0);
    let span_px = ((slider_rect.right - slider_rect.left) * scale).max(1.0);
    (ratio * span_px).round() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Action;

    #[test]
    fn static_eligibility_tracks_steady_non_stage_playback_and_settled_bar_hover() {
        let mut m = Model::fixture();
        m.tick(0.0);
        m.click(Action::Toggle);
        assert!(m.playing());
        assert!(static_cache_eligible(&m));

        // 光标停留在播放条或顶栏且悬停过渡已收敛时，仍应命中静态离屏缓存。
        m.shell.bar = Some(rect(400., 760., 600., 52.));
        m.cursor = (520., 780.);
        for _ in 0..30 {
            m.tick(0.016);
        }
        assert!(!m.shell.moving());
        assert!(m.shell.lift.v >= 0.999);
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
    fn slider_progress_quantization_uses_one_pixel_steps() {
        let mut m = Model::fixture();
        let slider = rect(400., 800., 360., 13.5);
        let q0 = quantize_slider_progress(&m, slider, 1.0);
        // 56s 演示曲目在 360px 轨上 0.05s 仅移动 0.32px（不足 0.5px），量化值保持不变。
        m.click(Action::Toggle);
        m.tick(0.05);
        assert_eq!(q0, quantize_slider_progress(&m, slider, 1.0));
        // 推进 0.5s 约 3.2px，量化值前进。
        m.tick(0.5);
        assert_ne!(q0, quantize_slider_progress(&m, slider, 1.0));
    }

    #[test]
    fn ui_rev_and_prefs_rev_invalidate_cache_even_when_collection_lengths_stay_equal() {
        let mut m = Model::fixture();
        let hash_of = |model: &Model| {
            let mut h = DefaultHasher::new();
            model.media.favorites_revision.hash(&mut h);
            model.shell.ui_rev.hash(&mut h);
            model.shell.prefs_rev.hash(&mut h);
            model.shell.collapsed_groups.len().hash(&mut h);
            model.shell.followed.len().hash(&mut h);
            model.shell.covers.len().hash(&mut h);
            model.shell.prefs.platform_qualities.len().hash(&mut h);
            h.finish()
        };

        // 同长度覆盖封面 URL 必须推进 ui_rev。
        m.shell.set_cover(0, "https://a.invalid/1.jpg".into());
        let h1 = hash_of(&m);
        m.shell.set_cover(0, "https://a.invalid/2.jpg".into());
        assert_eq!(m.shell.covers.len(), 1);
        assert_ne!(h1, hash_of(&m));

        // 同长度切换平台音质偏好并保存必须推进 prefs_rev。
        m.shell
            .prefs
            .platform_qualities
            .insert("itunes".into(), "standard".into());
        m.save();
        let h2 = hash_of(&m);
        m.shell
            .prefs
            .platform_qualities
            .insert("itunes".into(), "lossless".into());
        m.save();
        assert_eq!(m.shell.prefs.platform_qualities.len(), 1);
        assert_ne!(h2, hash_of(&m));
    }

    #[test]
    fn list_revision_bumps_on_in_place_playlist_queue_and_history_edits() {
        let mut m = Model::fixture();
        m.media.tracks = (0..3)
            .map(|i| crate::media::Track {
                path: format!("C:\\demo\\track-{i}.flac").into(),
                title: format!("Track {i}"),
                artist: "Artist".into(),
                album: "Album".into(),
                duration: 180.0,
            })
            .collect();
        m.media.queue = vec![0, 1, 2];

        let r0 = m.media.list_revision;
        m.media.move_queue(0, 2);
        assert_eq!(m.media.queue.len(), 3);
        let r1 = m.media.list_revision;
        assert_ne!(r1, r0);

        let p = m.media.create_playlist("原名").unwrap();
        let r2 = m.media.list_revision;
        assert_ne!(r2, r1);
        m.media.rename_playlist(p, "新名");
        assert_eq!(m.media.playlists.len(), 1);
        let r3 = m.media.list_revision;
        assert_ne!(r3, r2);

        m.media.add_to_playlist(p, 0);
        let r4 = m.media.list_revision;
        assert_ne!(r4, r3);
        m.media.remove_from_playlist(p, 0);
        let r5 = m.media.list_revision;
        assert_ne!(r5, r4);

        m.media.history = vec![0, 1];
        m.media.clear_history();
        assert!(m.media.history.is_empty());
        let r6 = m.media.list_revision;
        assert_ne!(r6, r5);

        m.media.current = 0;
        m.media.play_next(2);
        assert_eq!(m.media.queue.len(), 3);
        assert_ne!(m.media.list_revision, r6);
        // 列表编辑不得误推曲库封面版本号 media.revision。
        assert_eq!(m.media.revision, 0);
    }

    #[test]
    fn backdrop_hover_hash_invalidates_after_micro_begin() {
        use crate::interactions::Kind;
        use crate::shell::Cmd;

        let mut m = Model::fixture();
        let bar = rect(400., 760., 600., 52.);
        let card = rect(560., 660., 180., 120.);
        m.shell.bar = Some(bar);
        let action = Action::Do(Cmd::Play(0));

        let backdrop_hover_sig = |model: &Model| {
            let mut h = DefaultHasher::new();
            model.shell.micro.hash_hover_overlapping(
                [model.shell.bar, model.shell.area],
                40.0,
                model.cursor.0,
                model.cursor.1,
                &mut h,
            );
            h.finish()
        };

        m.shell.micro.begin();
        m.hotspots.clear();
        m.register(card, action);
        let _ = m.effect(Kind::Card, action, card);
        let idle = backdrop_hover_sig(&m);

        m.pointer(620., 700.);
        m.motion_tick(0.06);
        // 模拟 view.rs:192 先调用 begin() 再在 view.rs:210 计算 backdrop_version。
        m.shell.micro.begin();
        assert_ne!(backdrop_hover_sig(&m), idle);
    }
}
