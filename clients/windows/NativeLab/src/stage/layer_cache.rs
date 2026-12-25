// 播放大屏静态背景与左栏/底控离屏层缓存：仅按需在舞台稳态构建，歌词逐帧动效直贴底图零重绘。
use super::{
    controls,
    dock::{quality_trigger_width, render_bottom_controls_static, tools_has_active_indicator},
    layout::StageLayout,
    theme::Theme,
};
use crate::{
    interactions::Kind,
    model::{Action, Model},
    paint::*,
    view::{time, Scene},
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

/// 懒构建的舞台静态底图缓存（启动零预分配，离屏或关闭舞台时自动释放）。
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

    #[cfg(test)]
    pub fn stats(&self) -> (u64, u64) {
        (self.hits.get(), self.misses.get())
    }
}

/// 仅当舞台完全展开静止、无液态水珠/模态面板/切歌过渡且光幕稳态时启用静态层缓存。
pub(super) fn eligible(m: &Model, p: &Paint, layered: bool) -> bool {
    let f = m.stage.frame;
    m.stage.open
        && !layered
        && (f.scale - 1.0).abs() < 0.001
        && f.y.abs() < 0.5
        && m.crossfade >= 0.999
        && m.wave.is_none()
        && !m.shell.droplet.visible()
        && m.shell.panel.is_none()
        && !p.albums.stage_backdrop_fading()
}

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
    time(m.duration()).hash(&mut hasher);
    m.media.favorites.contains(&id).hash(&mut hasher);
    m.playing().hash(&mut hasher);
    (m.media.sleep_left() > 0).hash(&mut hasher);
    m.media.volume().to_bits().hash(&mut hasher);
    (m.media.mode as u8).hash(&mut hasher);
    tools_has_active_indicator(m).hash(&mut hasher);
    let remote = m.shell.streams.contains_key(&id);
    let (q_label, dot_col, can_pick, _) = quality_trigger_width(m, id, current, remote);
    q_label.hash(&mut hasher);
    dot_col.hash(&mut hasher);
    can_pick.hash(&mut hasher);
    m.captured().hash(&mut hasher);
    // 舞台右栏歌词不使用 m.effect，哈希 m.shell.micro 即精准覆盖所有静态按钮的悬停/按压态。
    m.shell.micro.hash_hover(m.cursor.0, m.cursor.1, &mut hasher);
    hasher.finish()
}

/// 绘制舞台静息底层：背景光幕、银盐柔光、顶部抓手、左上收起键、左栏封面/曲目信息与底控静息键。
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

    controls::render_left_column(p, m, layout, theme, id, current)?;
    render_bottom_controls_static(p, m, layout, theme, id, current, 1.0)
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
        m.shell.micro.keep_in(area);
        scene.stage_cache.hits.set(scene.stage_cache.hits.get().saturating_add(1));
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
        let res = draw_static_layer(&scene.p, m, w, h, layout, theme, id, current);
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
