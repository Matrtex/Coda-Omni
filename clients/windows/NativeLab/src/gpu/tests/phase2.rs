// 验证第二阶段低功耗 GPU 优化：玻璃模糊脏标记缓存、节能玻璃模式、按需波纹锁存与原地缩放无闪白。
use super::*;
use crate::{glass::Variant, paint::{rect, Paint}};

#[test]
#[ignore = "需要可创建隐藏窗口及 DXGI 交换链的 Windows 会话"]
fn blur_cache_reuses_and_invalidates_by_version_rect_theme_and_eco() -> Result<()> {
    let window = create_window()?;
    let mut gpu = Gpu::new(window.0, 800, 400, 96)?;
    let p = Paint::new(gpu.context())?;
    let pill = rect(80., 120., 400., 52.);

    let draw_pill = |gpu: &mut Gpu, ver: u64, light: bool, r: D2D_RECT_F, press: f32| -> Result<Vec<u8>> {
        gpu.set_theme(light);
        gpu.begin_with_version(ver);
        p.clear(if light { 0xfafafb } else { 0x0b0b0d }, 1.);
        p.fill(rect(160., 100., 120., 100.), 0., 0xe14a6a, 1.);
        gpu.surface(r, 26., light, 1., Variant::Pill, press)?;
        gpu.finish_and_readback(None, true)
    };

    let first = draw_pill(&mut gpu, 100, false, pill, 0.0)?;
    assert_eq!(gpu.blur_cache_stats(), (0, 1));

    // 同 backdrop_version、同矩形与主题下重复绘制（甚至按压高光变化）零模糊通道直接复用。
    let second = draw_pill(&mut gpu, 100, false, pill, 0.0)?;
    assert_eq!(gpu.blur_cache_stats(), (1, 1));
    assert_eq!(first, second);

    let pressed = draw_pill(&mut gpu, 100, false, pill, 0.45)?;
    assert_eq!(gpu.blur_cache_stats(), (2, 1));
    assert_ne!(first, pressed);

    // 背景版本号变化触发重新模糊。
    let _ = draw_pill(&mut gpu, 101, false, pill, 0.0)?;
    assert_eq!(gpu.blur_cache_stats(), (2, 2));

    // 主题切换触发重新模糊。
    let _ = draw_pill(&mut gpu, 101, true, pill, 0.0)?;
    assert_eq!(gpu.blur_cache_stats(), (2, 3));

    // 矩形移动触发重新模糊。
    let moved = rect(90., 120., 400., 52.);
    let _ = draw_pill(&mut gpu, 101, true, moved, 0.0)?;
    assert_eq!(gpu.blur_cache_stats(), (2, 4));
    Ok(())
}

#[test]
#[ignore = "需要可创建隐藏窗口及 DXGI 交换链的 Windows 会话"]
fn eco_glass_mode_renders_without_blur_passes_and_supports_all_variants() -> Result<()> {
    let window = create_window()?;
    let mut gpu = Gpu::new(window.0, 800, 420, 96)?;
    let p = Paint::new(gpu.context())?;
    gpu.set_eco_glass(true);
    assert!(gpu.eco_glass());

    for light in [true, false] {
        gpu.set_theme(light);
        gpu.begin_with_version(1);
        p.clear(if light { 0xfafafb } else { 0x0b0b0d }, 1.);
        p.fill(rect(100., 20., 220., 360.), 0., 0x279c79, 1.);
        gpu.surface(rect(60., 40., 400., 52.), 26., light, 1., Variant::Pill, 0.2)?;
        gpu.surface(rect(60., 130., 260., 140.), 18., light, 1., Variant::Panel, 0.0)?;
        gpu.surface(rect(360., 130., 180., 44.), 14., light, 1., Variant::Standalone, 0.5)?;
        gpu.surface(rect(360., 200., 200., 42.), 11., light, 1., Variant::FeatheredNav, 0.0)?;
        let bmp = gpu.finish_and_readback(None, true)?;
        assert_eq!(gpu.blur_cache_stats(), (0, 0), "节能玻璃模式不应执行 D3D11 模糊通道");
        let center = 54 + 4 * (66 * 800 + 200);
        let bg = 54 + 4 * (10 * 800 + 10);
        assert_ne!(&bmp[center..center + 3], &bmp[bg..bg + 3]);
    }
    Ok(())
}

#[test]
#[ignore = "需要支持 DirectComposition 的隐藏窗口验证原地缩放无空白帧"]
fn framed_in_place_resize_and_lazy_wave_preserve_continuity() -> Result<()> {
    let window = create_composition_window()?;
    let mut gpu = Gpu::new_framed(window.0, FrameLayout::new(1000, 680, 96, true, false))?;
    let p = Paint::new(gpu.context())?;

    // 1. 按需锁存波纹首帧：普通帧跳过 latest 全屏复制，波纹首帧与上一帧完全一致。
    gpu.set_theme(false);
    gpu.begin();
    p.clear(0x182436, 1.0);
    let prev = gpu.finish_and_readback(None, true)?;

    let wave0 = Some((400.0, 200.0, 0.0));
    gpu.set_theme(true);
    gpu.prepare_wave(wave0);
    gpu.begin();
    p.clear(0xfafafb, 1.0);
    let first_wave = gpu.finish_and_readback(wave0, true)?;
    let mid = 54 + 4 * (340 * 1000 + 500);
    assert_eq!(&prev[mid..mid + 4], &first_wave[mid..mid + 4]);

    // 2. 原地缩放（普通尺寸 -> 新尺寸 -> 最大化 -> 还原）：全程复用同一交换链且首帧即有效内容。
    for (w, h, dpi, maximized) in [
        (1180, 760, 96, false),
        (1280, 800, 96, true),
        (1040, 700, 120, false),
    ] {
        let layout = FrameLayout::new(w, h, dpi, true, maximized);
        gpu.resize(layout)?;
        gpu.set_theme(false);
        gpu.begin();
        p.clear(0x223344, 1.0);
        let bmp = gpu.finish_and_readback(None, true)?;
        let cx = (w / 2) as usize;
        let cy = (h / 2) as usize;
        let idx = 54 + 4 * (cy * w as usize + cx);
        assert_eq!(&bmp[idx..idx + 4], &[0x44, 0x33, 0x22, 255]);
    }
    Ok(())
}

#[test]
#[ignore = "需要隐藏窗口验证稳态静态离屏缓存与进度条脏矩形增量刷新"]
fn static_scene_cache_skips_unchanged_ticks_and_updates_progress_dirty_rect() -> Result<()> {
    use crate::{
        model::{Action, Model, Page},
        view::Scene,
    };
    let window = create_composition_window()?;
    let layout = FrameLayout::new(1300, 840, 96, true, false);
    let mut scene = Scene::new_for_layout(window.0, layout)?;
    let mut m = Model::fixture();
    m.navigate(Page::Settings);
    m.tick(0.0);
    m.click(Action::Toggle);
    assert!(m.playing());

    // 首帧建立静态离屏缓存与玻璃模糊缓存。
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::Presented);
    let stats_after_first = scene.gpu.blur_cache_stats();
    assert!(stats_after_first.1 >= 1);

    // 进度条未移动足够像素时直接跳过提交，零 GPU 工作。
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::SkippedStatic);
    assert_eq!(scene.gpu.blur_cache_stats(), stats_after_first);

    // 推进播放进度：走脏矩形增量刷新路径，零新增模糊通道与完整重绘。
    m.tick(2.0);
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::Presented);
    assert_eq!(scene.gpu.blur_cache_stats(), stats_after_first);

    // 1. 空白区逐像素移动鼠标不触发脏标记、不击穿静态缓存与玻璃模糊缓存。
    m.cursor = (300.0, 200.0);
    assert!(!m.pointer(301.0, 200.0));
    assert!(!m.pointer(305.0, 204.0));
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::SkippedStatic);
    assert_eq!(scene.gpu.blur_cache_stats(), stats_after_first);

    // 2. 光标停留在播放条空白底面上并收敛后，仍命中静态离屏缓存且条内微移零重绘。
    let bar = m.shell.bar.expect("floating bar rect recorded");
    let settle_x = bar.left + 165.0;
    let settle_y = (bar.top + bar.bottom) * 0.5;
    assert!(m.pointer(settle_x, settle_y));
    for _ in 0..30 {
        m.tick(0.016);
    }
    assert!(!m.shell.moving());
    assert!(m.shell.lift.v >= 0.999);
    // 防抖窗口内首帧记录待稳定键，第二帧稳定后建立静态缓存。
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::Presented);
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::Presented);
    let stats_bar_settled = scene.gpu.blur_cache_stats();
    assert!(!m.pointer(settle_x + 1.0, settle_y));
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::SkippedStatic);
    assert_eq!(scene.gpu.blur_cache_stats(), stats_bar_settled);

    // 播放条悬停稳态下推进进度仍走脏矩形增量刷新，零新增模糊。
    m.tick(2.0);
    assert_eq!(scene.frame_interactive(&mut m, false)?, FrameOutcome::Presented);
    assert_eq!(scene.gpu.blur_cache_stats(), stats_bar_settled);
    Ok(())
}

#[test]
#[ignore = "需要支持 DirectComposition 的隐藏窗口实测滚动 GPU 通道、拷贝与行缓存削减"]
fn home_scroll_retains_sidebar_eliminates_copies_and_caches_rows() -> Result<()> {
    use crate::{
        model::{Model, Page},
        online::{Plugin, Shelf, Song},
        shell::Edit,
        view::Scene,
    };
    let window = create_composition_window()?;
    let layout = FrameLayout::new(1300, 840, 96, true, false);
    let mut scene = Scene::new_for_layout(window.0, layout)?;
    let mut m = Model::fixture();
    m.light = true;
    m.navigate(Page::Home);
    let mut pl = Plugin::default();
    pl.id = "alpha".into();
    pl.name = "云声源".into();
    pl.enabled = true;
    m.online.plugins.push(pl);
    for i in 0..8 {
        let mut s = Shelf::default();
        s.id = format!("p{i}");
        s.name = format!("精选歌单 {i}");
        s.kind = "playlist".into();
        s.source = "alpha".into();
        m.online.shelves.push(s);
        let mut a = Shelf::default();
        a.id = format!("a{i}");
        a.name = format!("热门专辑 {i}");
        a.kind = "album".into();
        a.source = "alpha".into();
        a.artist = "乐队".into();
        m.online.shelves.push(a);
        let mut song = Song::default();
        song.id = format!("t{i}");
        song.source = "alpha".into();
        song.title = format!("精选曲目 {i}");
        song.artist = "歌手".into();
        song.album = format!("专辑 {i}");
        m.online.recommend.push(song);
    }
    m.cursor = (600., 400.);
    m.tick(0.0);

    // 1. 聚焦 Edit::Search 不应触发无用的 994×303 浮层抓拍。
    m.shell.edit = Some(Edit::Search);
    assert!(scene.overlay_bounds(&m).is_none());
    m.shell.edit = None;

    // 2. 预热首帧（滚到 Header 下方并稳定），建立持久侧栏与固定阴影缓存。
    m.scroll = 140.;
    m.target = 140.;
    scene.frame(&mut m, None)?;
    assert_eq!(scene.gpu.frame_stats().regional_copies, 1); // 仅 FeatheredNav 解析通道，Pill 零拷贝

    // 3. 连续垂直滚动 20 帧，实测侧栏保留、零区域拷贝、仅 4 次 D3D Draw、固定阴影与行缓存命中。
    m.target = 520.;
    let mut steady_draws = 0u32;
    let mut steady_copies = 0u32;
    let mut steady_copy_bytes = 0u64;
    let mut steady_blur_misses = 0u32;
    let mut steady_shadow_hits = 0u32;
    let mut steady_interop = 0u32;
    let t0 = std::time::Instant::now();
    for step in 0..20 {
        m.tick(0.016);
        scene.frame(&mut m, None)?;
        let st = scene.gpu.frame_stats();
        if step >= 2 {
            steady_draws = steady_draws.max(st.d3d_draws);
            steady_copies += st.regional_copies;
            steady_copy_bytes += st.copy_bytes;
            steady_blur_misses = steady_blur_misses.max(st.blur_misses);
            steady_shadow_hits += st.shadow_cache_hits;
            steady_interop = steady_interop.max(st.interop_boundaries);
        }
    }
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let (row_hits, row_misses) = scene.p.carousel_optics.rows.stats();
    eprintln!(
        "LIGHT_HOME_SCROLL_20F: max_draws={steady_draws} total_copies={steady_copies} copy_bytes={steady_copy_bytes} max_blur_misses={steady_blur_misses} shadow_hits={steady_shadow_hits} max_interop={steady_interop} row_hits={row_hits} row_misses={row_misses} cpu_ms={elapsed_ms:.2} ({:.2} ms/f)",
        elapsed_ms / 20.0
    );
    assert_eq!(steady_copies, 0, "带外壳画布滚动帧不应再有区域拷贝");
    assert_eq!(steady_copy_bytes, 0);
    assert_eq!(steady_draws, 4, "侧栏保留后仅剩播放条 4 次 D3D Draw");
    assert_eq!(steady_blur_misses, 1, "仅播放条实时模糊 1 次，侧栏零重绘");
    assert_eq!(steady_interop, 1, "仅 1 次 D2D/D3D 交接");
    assert!(steady_shadow_hits >= 18, "固定阴影缓存每帧命中");
    assert!(row_hits > 0, "静态横排行位图缓存应在滚动期间命中");

    // 4. 仅顶部横排水平滚动（不与底部播放条相交）：播放条命中模糊缓存，0 次模糊 miss、0 次拷贝。
    m.scroll = 140.;
    m.target = 140.;
    m.cursor = (400., 220.);
    for _ in 0..30 {
        m.tick(0.016);
    }
    scene.frame(&mut m, None)?;
    assert!(m.carousel_wheel(1.0, scene.h, true));
    m.tick(0.016);
    scene.frame(&mut m, None)?;
    let horiz_st = scene.gpu.frame_stats();
    eprintln!("HORIZ_OUTSIDE_BAR: {horiz_st:?}");
    assert_eq!(horiz_st.blur_misses, 0, "不与播放条相交的横排滚动不应击穿播放条模糊缓存");
    assert_eq!(horiz_st.blur_hits, 1);
    assert_eq!(horiz_st.regional_copies, 0);
    assert_eq!(horiz_st.d3d_draws, 1);

    // 5. 仅右侧滚动条淡出（滚动已停）：播放条与侧栏均不击穿模糊缓存。
    while m.shell.carousels.moving() {
        m.tick(0.05);
    }
    scene.frame(&mut m, None)?;
    m.shell.scrolling.bars[0].opacity.v = 0.5;
    scene.frame(&mut m, None)?;
    let fade_st = scene.gpu.frame_stats();
    eprintln!("SCROLLBAR_FADE_ONLY: {fade_st:?}");
    assert_eq!(fade_st.blur_misses, 0, "滚动条淡出不应击穿非重叠玻璃模糊缓存");
    assert_eq!(fade_st.regional_copies, 0);
    Ok(())
}

#[test]
#[ignore = "验证水平条带与舞台静态层缓存零启动预分配、高命中率及切歌/水珠/缩放失效"]
fn hstrip_and_stage_layer_caches_build_lazily_hit_and_invalidate() -> Result<()> {
    use crate::{
        model::{Action, Model, Page},
        online::{Plugin, Shelf},
        stage::droplet::StageDroplet,
        shell::Cmd,
        view::Scene,
        window_rect::FrameLayout,
    };

    let window = create_composition_window()?;
    let layout = FrameLayout::new(1300, 840, 96, true, false);
    let mut scene = Scene::new_for_layout(window.0, layout)?;
    let mut m = Model::fixture();
    m.light = false;
    m.navigate(Page::Home);
    let mut pl = Plugin::default();
    pl.id = "alpha".into();
    pl.name = "云声源".into();
    pl.enabled = true;
    m.online.plugins.push(pl);
    for i in 0..12 {
        let mut s = Shelf::default();
        s.id = format!("rec-{i}");
        s.name = format!("推荐歌单 {i}");
        s.kind = "playlist".into();
        s.source = "alpha".into();
        m.online.shelves.push(s);
    }
    m.scroll = 140.;
    m.target = 140.;
    m.cursor = (520., 280.);
    m.tick(0.0);
    scene.frame(&mut m, None)?;

    // 1. 零启动预分配：静止首帧不得提前构造水平条带或舞台静态层缓存。
    assert_eq!(scene.p.carousel_optics.hstrips.stats(), (0, 0));
    assert_eq!(scene.stage_cache.stats(), (0, 0));

    // 2. 活跃横向滚动：首帧懒构建 1 张条带，后续帧全命中缓存。
    assert!(m.carousel_wheel(1.0, scene.h, true));
    for _ in 0..8 {
        m.tick(0.016);
        scene.frame(&mut m, None)?;
    }
    let (h_hits, h_misses) = scene.p.carousel_optics.hstrips.stats();
    assert!(h_misses >= 1 && h_hits >= 5, "水平条带缓存应懒构建并持续命中: ({h_hits}, {h_misses})");

    // 3. 打开舞台进入稳态歌词动画：首帧懒构建静态层，后续帧持续命中；切歌/开水珠/缩放自动失效。
    m.click(Action::Toggle);
    m.click(Action::Stage);
    for _ in 0..40 {
        m.tick(0.016);
    }
    for _ in 0..6 {
        m.tick(0.016);
        scene.frame(&mut m, None)?;
    }
    let (s_hits, s_misses) = scene.stage_cache.stats();
    assert_eq!(s_misses, 1, "稳态舞台动画应仅懒构建 1 次静态底图");
    assert_eq!(s_hits, 5, "后续 5 帧舞台歌词动画应全部命中静态底图缓存");

    // 切换播放/暂停、调节音量与循环模式不得击穿静态底图缓存，且播控图标实时更新。
    let before_transient = scene.stage_cache.stats();
    m.click(Action::Toggle);
    m.media.set_volume(0.45);
    m.media.cycle_mode();
    m.tick(0.016);
    scene.frame(&mut m, None)?;
    let after_transient = scene.stage_cache.stats();
    assert_eq!(after_transient.1, before_transient.1, "播放/音量/模式变化不得重建舞台静态底图");
    assert_eq!(after_transient.0, before_transient.0 + 1, "播放/音量/模式变化应持续命中静态底图");
    m.click(Action::Toggle);

    // 切歌并收敛后必须重建静态底图，不得残留旧封面。
    m.click(Action::Step(1));
    for _ in 0..25 {
        m.tick(0.016);
    }
    scene.frame(&mut m, None)?;
    let (_, s_misses_after_track) = scene.stage_cache.stats();
    assert_eq!(s_misses_after_track, 2, "切歌后必须失效并重建舞台静态底图");

    // 打开液态玻璃水珠时绕过静态层缓存，不误命中。
    m.command(Cmd::StageDroplet(StageDroplet::Tools));
    m.tick(0.016);
    let before_drop = scene.stage_cache.stats();
    scene.frame(&mut m, None)?;
    assert_eq!(scene.stage_cache.stats(), before_drop, "水珠可见期间应回退实时渲染");

    // 缩放窗口自动清空两类缓存。
    scene.resize(FrameLayout::new(1400, 900, 96, true, false))?;
    m.command(Cmd::CloseDroplet);
    for _ in 0..25 {
        m.tick(0.016);
    }
    scene.frame(&mut m, None)?;
    assert_eq!(scene.stage_cache.stats().1, 3, "缩放后应重建匹配新分辨率的舞台静态底图");
    Ok(())
}

#[test]
fn non_blocking_present_classifies_was_still_drawing_as_busy_retry() {
    use windows::Win32::Foundation::S_OK;
    assert_eq!(classify_present_hr(true, S_OK).unwrap(), FrameOutcome::Presented);
    assert_eq!(
        classify_present_hr(true, DXGI_ERROR_WAS_STILL_DRAWING).unwrap(),
        FrameOutcome::BusyRetry
    );
    assert!(!FrameOutcome::BusyRetry.presented());
    assert!(classify_present_hr(false, DXGI_ERROR_WAS_STILL_DRAWING).is_err());
    assert!(classify_present_hr(true, DXGI_ERROR_DEVICE_REMOVED).is_err());
}
