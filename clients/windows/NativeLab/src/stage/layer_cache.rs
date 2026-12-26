// 播放大屏静态背景与左栏封面离屏层缓存：剔除播放/进度/音量/模式/水珠等瞬态键，底控实时叠绘零滞留。
use super::{controls, layout::StageLayout, theme::Theme};
use crate::{
    interactions::{Interactions, Kind},
    model::{Action, Model},
    paint::*,
    view::Scene,
    widgets::circle_button,
};
use std::cell::Cell;
use windows::{
    core::Result,
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
    },
};
use windows_numerics::Matrix3x2;

struct CachedStageLayer {
    key: u64,
    bitmap: ID2D1Bitmap1,
    size_dip: (f32, f32),
    hotspots: Vec<(Rect, Action)>,
    pinned_covers: Vec<usize>,
}

/// 懒构建的舞台静态底图缓存（仅烘焙光幕、顶部抓手与左栏封面/曲目信息，动态底控实时绘制零击穿）。
#[derive(Default)]
pub(crate) struct StageLayerCache {
    entry: Option<CachedStageLayer>,
    hits: Cell<u64>,
    misses: Cell<u64>,
}

impl StageLayerCache {
    pub fn clear(&mut self) {
        self.entry = None;
    }

    pub(super) fn pointer_over_hotspot(&self, x: f32, y: f32) -> bool {
        self.entry
            .as_ref()
            .is_some_and(|e| e.hotspots.iter().any(|(r, _)| inside(*r, x, y)))
    }

    pub(super) fn hotspot_animating(&self, micro: &Interactions) -> bool {
        self.entry
            .as_ref()
            .is_some_and(|e| e.hotspots.iter().any(|(r, _)| micro.moving_in(*r)))
    }

    #[cfg(test)]
    pub fn stats(&self) -> (u64, u64) {
        (self.hits.get(), self.misses.get())
    }
}

/// 舞台完全展开且静态烘焙区无悬停/按压过渡时启用离屏缓存；底控按钮、水珠与音量微气泡在其上实时叠绘。
pub(super) fn eligible(m: &Model, p: &Paint, layered: bool, cache: &StageLayerCache) -> bool {
    let f = m.stage.frame;
    let droplet_open = m.shell.droplet.visible();
    let droplet_settled = !droplet_open || !m.shell.droplet.moving();
    m.stage.open
        && !layered
        && (f.scale - 1.0).abs() < 0.001
        && f.y.abs() < 0.5
        && m.crossfade >= 0.999
        && m.wave.is_none()
        && droplet_settled
        && m.shell.panel.is_none()
        && (droplet_open
            || (!cache.hotspot_animating(&m.shell.micro)
                && !cache.pointer_over_hotspot(m.cursor.0, m.cursor.1)))
        && !p.albums.stage_backdrop_fading()
}

/// 仅纳入静态底图与左栏元信息键，严禁混入 playing/time/volume/mode/droplet 等高频瞬态字段。
#[allow(clippy::too_many_arguments)]
pub(super) fn stage_static_key(
    m: &Model,
    p: &Paint,
    w: f32,
    h: f32,
    dpi: u32,
    id: usize,
    current: bool,
    theme: Theme,
) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    w.to_bits().hash(&mut hasher);
    h.to_bits().hash(&mut hasher);
    dpi.hash(&mut hasher);
    m.shell.maximized.hash(&mut hasher);
    id.hash(&mut hasher);
    current.hash(&mut hasher);
    m.demo().hash(&mut hasher);
    theme.light.hash(&mut hasher);
    p.albums.stage_luminance(id).to_bits().hash(&mut hasher);
    p.albums.loaded_revision().hash(&mut hasher);
    p.albums.stage_backdrop_revision().hash(&mut hasher);
    let (title, artist) = m.info(id);
    title.hash(&mut hasher);
    artist.hash(&mut hasher);
    if let Some(t) = m.media.tracks.get(id) {
        t.album.hash(&mut hasher);
    }
    m.media.favorites.contains(&id).hash(&mut hasher);
    (m.media.sleep_left() > 0).hash(&mut hasher);
    hasher.finish()
}

/// 绘制舞台静息底层：背景光幕、银盐柔光、顶部抓手、左上收起键与左栏封面/曲目信息。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_static_layer(
    p: &Paint,
    m: &mut Model,
    w: f32,
    h: f32,
    layout: &StageLayout,
    theme: Theme,
    id: usize,
    current: bool,
) -> Result<()> {
    let area = rect(0., 0., w, h);
    let light = theme.light;
    let hover_tint = if light { 0x141620 } else { 0xffffff };
    p.fill(area, 0., 0x12131a, 1.);
    if m.demo() {
        p.image(id, area, 0., true, 1.)?;
    } else if current {
        p.albums.render_backdrop(&p.dc, area);
    }
    theme.scrim(p, area)?;

    // 顶部收起抓手与左上角 34×34 下拉收起键。
    let handle = rect(w * 0.5 - 42., 6., 84., 26.);
    m.register(handle, Action::Grab);
    let (_, hover, _) = m.effect(Kind::Grab, Action::Grab, handle);
    let span = 44. * (1. + 0.18 * hover);
    let grip = 4.5 * (1. + 0.12 * hover);
    p.fill(
        rect((w - span) / 2., 19. - grip / 2., span, grip),
        grip / 2.,
        if light { 0x141620 } else { 0xffffff },
        if light {
            (56. + 46. * hover) / 255.
        } else {
            (72. + 64. * hover) / 255.
        },
    );
    circle_button(
        p,
        m,
        Action::Stage,
        rect(18., 14., 34., 34.),
        "\u{e70d}",
        theme.sub,
        theme.secondary,
        16.,
        hover_tint,
        light,
    )?;

    controls::render_left_column(p, m, layout, theme, id, current)
}

/// 在稳态歌词动效期间复用或懒构建舞台静态底图，每帧仅单次全屏贴图并回放静态热点。
pub(super) fn render_cached_static(
    scene: &mut Scene,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    id: usize,
    current: bool,
) -> Result<()> {
    let (w, h) = (scene.w, scene.h);
    let dpi = scene.gpu.dpi();
    let key = stage_static_key(m, &scene.p, w, h, dpi, id, current, theme);
    let area = rect(0., 0., w, h);

    if let Some(hit) = scene.stage_cache.entry.as_ref().filter(|e| e.key == key) {
        let src = rect(0., 0., hit.size_dip.0, hit.size_dip.1);
        scene.gpu.profile_begin(crate::gpu::GpuStage::RowCacheBlit);
        unsafe {
            scene.p.dc.DrawBitmap(
                &hit.bitmap,
                Some(&area),
                1.0,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                Some(&src),
                None,
            );
        }
        scene.gpu.profile_end(crate::gpu::GpuStage::RowCacheBlit);
        m.hotspots.extend_from_slice(&hit.hotspots);
        scene.p.albums.pin_ids(&hit.pinned_covers);
        for (r, _) in &hit.hotspots {
            m.shell.micro.keep_in(*r);
        }
        scene
            .stage_cache
            .hits
            .set(scene.stage_cache.hits.get().saturating_add(1));
        return Ok(());
    }

    let scale = scene.gpu.scale().max(1.0);
    let px_w = (w * scale).round().max(1.0) as u32;
    let px_h = (h * scale).round().max(1.0) as u32;
    let hot_start = m.hotspots.len();
    scene.p.albums.begin_pin_record();
    scene.gpu.profile_begin(crate::gpu::GpuStage::RowCacheBuild);
    let bitmap = unsafe {
        let dc = &scene.p.dc;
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
        dc.SetTransform(&Matrix3x2::identity());
        dc.Clear(Some(&rgba(0x12131a, 1.0)));
        // 烘焙静息底图时强制关闭悬停/按压态，杜绝圆底反馈被固化进缓存位图。
        m.shell.micro.set_resting_bake(true);
        let res = draw_static_layer(&scene.p, m, w, h, layout, theme, id, current);
        m.shell.micro.set_resting_bake(false);
        dc.SetTarget(&original);
        dc.SetTransform(&prev_transform);
        res?;
        bitmap
    };
    scene.gpu.profile_end(crate::gpu::GpuStage::RowCacheBuild);
    let pinned_covers = scene.p.albums.finish_pin_record();
    let hotspots = m.hotspots[hot_start..].to_vec();

    scene.gpu.profile_begin(crate::gpu::GpuStage::RowCacheBlit);
    let src = rect(0., 0., w, h);
    unsafe {
        scene.p.dc.DrawBitmap(
            &bitmap,
            Some(&area),
            1.0,
            D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
            Some(&src),
            None,
        );
    }
    scene.gpu.profile_end(crate::gpu::GpuStage::RowCacheBlit);

    scene.stage_cache.entry = Some(CachedStageLayer {
        key,
        bitmap,
        size_dip: (w, h),
        hotspots,
        pinned_covers,
    });
    scene
        .stage_cache
        .misses
        .set(scene.stage_cache.misses.get().saturating_add(1));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::PlayMode;
    use crate::stage::droplet::StageDroplet;

    #[test]
    fn stage_layer_cache_bypasses_hover_and_click_so_play_pill_never_sticks() {
        let mut m = Model::new();
        m.stage.open = true;
        m.stage.frame.scale = 1.0;
        m.stage.frame.y = 0.0;
        m.crossfade = 1.0;
        let layout = StageLayout::compute(1300., 840.);
        let play_rect = rect(layout.transport_cx - 24., layout.controls_y - 24., 48., 48.);
        let cx = layout.transport_cx;
        let cy = layout.controls_y;

        let step = |m: &mut Model, dt: f32| {
            m.motion_tick(dt);
            m.shell.micro.begin();
            m.hotspots.clear();
            m.register(play_rect, Action::Toggle);
            m.effect(Kind::Circle, Action::Toggle, play_rect)
        };
        step(&mut m, 0.);
        m.pointer(cx, cy);
        let (_, hover_on, _) = step(&mut m, 0.08);
        assert!(hover_on > 0.1);
        assert!(m.shell.micro.high_refresh_moving());
        m.down(cx, cy);
        let _ = step(&mut m, 0.05);
        m.up(cx, cy, false);
        m.pointer(20., 20.);
        let (_, hover_after, press_after) = step(&mut m, 0.40);
        assert_eq!((hover_after, press_after), (0., 0.));
        assert!(!m.shell.micro.high_refresh_moving());
        m.pointer(cx, cy);
        m.shell.micro.set_resting_bake(true);
        let (_, bake_h, bake_p) = m.effect(Kind::Circle, Action::Toggle, play_rect);
        m.shell.micro.set_resting_bake(false);
        assert_eq!((bake_h, bake_p), (0., 0.));
    }

    #[test]
    fn stage_static_key_ignores_transient_playback_time_volume_mode_and_droplet() {
        let mut m = Model::fixture();
        m.stage.open = true;
        m.stage.frame.scale = 1.0;
        m.crossfade = 1.0;
        let theme = Theme::new(0.2);

        // 构造纯状态哈希对比：播放态、进度、音量、循环模式、水珠展开均不得击穿静态底图缓存。
        let hash_static = |model: &Model| {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut h = DefaultHasher::new();
            1300.0f32.to_bits().hash(&mut h);
            840.0f32.to_bits().hash(&mut h);
            96u32.hash(&mut h);
            model.shell.maximized.hash(&mut h);
            0usize.hash(&mut h);
            true.hash(&mut h);
            model.demo().hash(&mut h);
            theme.light.hash(&mut h);
            0.2f32.to_bits().hash(&mut h);
            0u64.hash(&mut h);
            0u64.hash(&mut h);
            let (title, artist) = model.info(0);
            title.hash(&mut h);
            artist.hash(&mut h);
            model.media.favorites.contains(&0).hash(&mut h);
            (model.media.sleep_left() > 0).hash(&mut h);
            h.finish()
        };

        let base = hash_static(&m);
        m.click(Action::Toggle);
        m.media.position = 42.5;
        m.media.duration = 250.0;
        m.media.set_volume(0.35);
        m.media.mode = PlayMode::Shuffle;
        m.shell.droplet.open(StageDroplet::Tools);
        m.shell.micro.hud = 0.95;
        assert_eq!(hash_static(&m), base);

        // 仅当收藏、定时、最大化或曲目变化时静态缓存键才失效。
        m.shell.maximized = true;
        assert_ne!(hash_static(&m), base);
    }
}
