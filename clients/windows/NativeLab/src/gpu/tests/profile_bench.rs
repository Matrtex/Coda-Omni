// RTX 3070 Ti 真实硬件 D3D11 时间戳基准、像素一致性验证与 239Hz 实时功耗/占用采样。
use super::*;
use crate::{
    gpu::profile::{ALL_STAGES, FrameProfile, GpuStage},
    media::Track,
    model::{Action, Model, Page},
    online::{Plugin, Shelf, Song},
    view::Scene,
    window_rect::FrameLayout,
};
use std::{path::PathBuf, process::Command, time::{Duration, Instant}};

fn pct(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn build_rich_home_model(light: bool, eco_glass: bool) -> Model {
    let mut m = Model::fixture();
    m.light = light;
    m.shell.prefs.eco_glass = eco_glass;
    m.navigate(Page::Home);
    let mut pl = Plugin::default();
    pl.id = "alpha".into();
    pl.name = "云声源".into();
    pl.enabled = true;
    m.online.plugins.push(pl);
    for i in 0..12 {
        let mut mine = Shelf::default();
        mine.id = format!("mine-{i}");
        mine.name = format!("我的珍藏歌单 {i}");
        mine.kind = "playlist".into();
        mine.source = "alpha".into();
        mine.account = true;
        mine.track_count = Some(64 + i as u64);
        m.online.shelves.push(mine);

        let mut rec = Shelf::default();
        rec.id = format!("rec-{i}");
        rec.name = format!("精选推荐歌单 {i}");
        rec.kind = "playlist".into();
        rec.source = "alpha".into();
        rec.play_count = Some(120_000 + i as u64 * 15_000);
        m.online.shelves.push(rec);

        let mut alb = Shelf::default();
        alb.id = format!("alb-{i}");
        alb.name = format!("热门唱片专辑 {i}");
        alb.kind = "album".into();
        alb.source = "alpha".into();
        alb.artist = format!("乐队 {i}");
        m.online.shelves.push(alb);
    }
    for i in 0..24 {
        let mut song = Song::default();
        song.id = format!("rec-song-{i}");
        song.source = "alpha".into();
        song.title = format!("精选单曲 {i} · 高解析音频");
        song.artist = format!("音乐人 {}", i % 8);
        song.album = format!("专辑 {}", i % 6);
        song.duration = 215.0 + i as f64;
        m.online.recommend.push(song);
    }
    m.tick(0.0);
    m
}

fn build_rich_favorites_model(light: bool, eco_glass: bool) -> Model {
    let mut m = Model::fixture();
    m.light = light;
    m.shell.prefs.eco_glass = eco_glass;
    for i in 0..120usize {
        m.media.tracks.push(Track {
            path: PathBuf::from(format!("C:\\music\\fav_{i:03}.flac")),
            title: format!("喜欢的无损曲目 {i:03} - 现场版"),
            artist: format!("歌手 {}", i % 15),
            album: format!("黑胶典藏 Vol.{}", i % 10),
            duration: 185.0 + (i % 90) as f64,
        });
        m.media.favorites.push(i);
    }
    m.media.queue = (0..120).collect();
    m.media.current = 0;
    m.media.revision = 1;
    m.media.favorites_revision = 1;
    m.navigate(Page::Favorites);
    m.tick(0.0);
    m
}

fn seed_covers(scene: &mut Scene, count: usize) -> Result<()> {
    use crate::covers::Pixels;
    for i in 0..count.min(6) {
        let size = 128u32;
        let mut bgra = Vec::with_capacity((size * size * 4) as usize);
        let r0 = ((i * 53 + 40) % 220) as u8;
        let g0 = ((i * 97 + 60) % 220) as u8;
        let b0 = ((i * 131 + 80) % 220) as u8;
        for y in 0..size {
            for x in 0..size {
                let b = b0.wrapping_add(((x ^ y) & 63) as u8);
                let g = g0.wrapping_add((y / 2) as u8);
                let r = r0.wrapping_add((x / 2) as u8);
                bgra.extend_from_slice(&[b, g, r, 255]);
            }
        }
        let bmp = crate::album::upload(
            scene.gpu.context(),
            &Pixels {
                width: size,
                height: size,
                bgra,
            },
        )?;
        scene.p.art.borrow_mut().insert((i, false), bmp);
    }
    Ok(())
}

struct Summary {
    name: String,
    frames: usize,
    disjoint_frames: usize,
    freq_hz: u64,
    unsplit_gpu_p50_us: f64,
    unsplit_gpu_p95_us: f64,
    unsplit_gpu_max_us: f64,
    unsplit_cpu_p50_us: f64,
    unsplit_cpu_p95_us: f64,
    unsplit_present_cpu_p50_us: f64,
    split_gpu_p50_us: [f64; ALL_STAGES.len()],
    split_gpu_p95_us: [f64; ALL_STAGES.len()],
    split_stage_calls_avg: [f64; ALL_STAGES.len()],
    avg_d3d_draws: f64,
    avg_copies: f64,
    avg_copy_bytes: f64,
    avg_latest_bytes: f64,
    avg_blur_misses: f64,
    avg_blur_hits: f64,
    avg_shadow_hits: f64,
    avg_interop: f64,
    avg_push_layers: f64,
    row_hits: u64,
    row_misses: u64,
}

fn summarize(
    name: &str,
    unsplit: &[FrameProfile],
    split: &[FrameProfile],
    row_stats: (u64, u64),
) -> Summary {
    let valid_u: Vec<&FrameProfile> = unsplit.iter().filter(|f| !f.disjoint).collect();
    let valid_s: Vec<&FrameProfile> = split.iter().filter(|f| !f.disjoint).collect();
    let mut u_gpu: Vec<f64> = valid_u
        .iter()
        .map(|f| f.gpu_us[GpuStage::FrameTotal as usize])
        .collect();
    let mut u_cpu: Vec<f64> = valid_u.iter().map(|f| f.cpu_total_us).collect();
    let mut u_pres: Vec<f64> = valid_u.iter().map(|f| f.cpu_present_us).collect();
    u_gpu.sort_by(f64::total_cmp);
    u_cpu.sort_by(f64::total_cmp);
    u_pres.sort_by(f64::total_cmp);

    let mut split_p50 = [0.0; ALL_STAGES.len()];
    let mut split_p95 = [0.0; ALL_STAGES.len()];
    let mut split_calls = [0.0; ALL_STAGES.len()];
    for stage in ALL_STAGES {
        let i = stage as usize;
        let mut vals: Vec<f64> = valid_s.iter().map(|f| f.gpu_us[i]).collect();
        vals.sort_by(f64::total_cmp);
        split_p50[i] = pct(&vals, 0.50);
        split_p95[i] = pct(&vals, 0.95);
        split_calls[i] = if valid_s.is_empty() {
            0.0
        } else {
            valid_s.iter().map(|f| f64::from(f.stage_calls[i])).sum::<f64>()
                / valid_s.len() as f64
        };
    }

    let n = valid_u.len().max(1) as f64;
    Summary {
        name: name.to_string(),
        frames: valid_u.len(),
        disjoint_frames: unsplit.len() - valid_u.len(),
        freq_hz: valid_u.first().map_or(0, |f| f.gpu_freq_hz),
        unsplit_gpu_p50_us: pct(&u_gpu, 0.50),
        unsplit_gpu_p95_us: pct(&u_gpu, 0.95),
        unsplit_gpu_max_us: u_gpu.last().copied().unwrap_or(0.0),
        unsplit_cpu_p50_us: pct(&u_cpu, 0.50),
        unsplit_cpu_p95_us: pct(&u_cpu, 0.95),
        unsplit_present_cpu_p50_us: pct(&u_pres, 0.50),
        split_gpu_p50_us: split_p50,
        split_gpu_p95_us: split_p95,
        split_stage_calls_avg: split_calls,
        avg_d3d_draws: valid_u.iter().map(|f| f64::from(f.stats.d3d_draws)).sum::<f64>() / n,
        avg_copies: valid_u
            .iter()
            .map(|f| f64::from(f.stats.regional_copies))
            .sum::<f64>()
            / n,
        avg_copy_bytes: valid_u.iter().map(|f| f.stats.copy_bytes as f64).sum::<f64>() / n,
        avg_latest_bytes: valid_u
            .iter()
            .map(|f| f.stats.latest_copy_bytes as f64)
            .sum::<f64>()
            / n,
        avg_blur_misses: valid_u
            .iter()
            .map(|f| f64::from(f.stats.blur_misses))
            .sum::<f64>()
            / n,
        avg_blur_hits: valid_u
            .iter()
            .map(|f| f64::from(f.stats.blur_hits))
            .sum::<f64>()
            / n,
        avg_shadow_hits: valid_u
            .iter()
            .map(|f| f64::from(f.stats.shadow_cache_hits))
            .sum::<f64>()
            / n,
        avg_interop: valid_u
            .iter()
            .map(|f| f64::from(f.stats.interop_boundaries))
            .sum::<f64>()
            / n,
        avg_push_layers: valid_u.iter().map(|f| f64::from(f.push_layers)).sum::<f64>() / n,
        row_hits: row_stats.0,
        row_misses: row_stats.1,
    }
}

fn print_summary(s: &Summary) {
    let gpu_ms_p50 = s.unsplit_gpu_p50_us / 1000.0;
    let gpu_ms_p95 = s.unsplit_gpu_p95_us / 1000.0;
    let gpu_ms_max = s.unsplit_gpu_max_us / 1000.0;
    let pct60 = gpu_ms_p50 / (1000.0 / 60.0) * 100.0;
    let pct120 = gpu_ms_p50 / (1000.0 / 120.0) * 100.0;
    let pct239 = gpu_ms_p50 / (1000.0 / 239.0) * 100.0;
    eprintln!(
        "\n=== {} (frames={}, disjoint={}, freq={}Hz) ===",
        s.name, s.frames, s.disjoint_frames, s.freq_hz
    );
    eprintln!(
        "  UNSPLIT GPU: p50={:.3} ms ({:.1} us) | p95={:.3} ms | max={:.3} ms | proj GPU%: 60Hz={:.1}% 120Hz={:.1}% 239Hz={:.1}%",
        gpu_ms_p50, s.unsplit_gpu_p50_us, gpu_ms_p95, gpu_ms_max, pct60, pct120, pct239
    );
    eprintln!(
        "  UNSPLIT CPU: p50={:.3} ms | p95={:.3} ms | present_cpu_p50={:.3} ms",
        s.unsplit_cpu_p50_us / 1000.0,
        s.unsplit_cpu_p95_us / 1000.0,
        s.unsplit_present_cpu_p50_us / 1000.0
    );
    eprintln!(
        "  STATS/frame: d3d_draws={:.1} reg_copies={:.1} copy_KB={:.1} latest_KB={:.1} blur_miss={:.1} blur_hit={:.1} shadow_hit={:.1} interop={:.1} push_layers={:.1} row_cache=({}/{})",
        s.avg_d3d_draws,
        s.avg_copies,
        s.avg_copy_bytes / 1024.0,
        s.avg_latest_bytes / 1024.0,
        s.avg_blur_misses,
        s.avg_blur_hits,
        s.avg_shadow_hits,
        s.avg_interop,
        s.avg_push_layers,
        s.row_hits,
        s.row_misses
    );
    eprintln!("  STAGE BREAKDOWN (GPU us, split_d2d=true):");
    for stage in ALL_STAGES {
        let i = stage as usize;
        if s.split_stage_calls_avg[i] > 0.0 || stage == GpuStage::FrameTotal {
            eprintln!(
                "    {:20} p50={:8.1} us | p95={:8.1} us | calls/f={:.2}",
                stage.name(),
                s.split_gpu_p50_us[i],
                s.split_gpu_p95_us[i],
                s.split_stage_calls_avg[i]
            );
        }
    }
}

fn run_scenario(
    name: &str,
    hwnd: HWND,
    layout: FrameLayout,
    mut make_model: impl FnMut() -> Model,
    mut step_fn: impl FnMut(&mut Model, &mut Scene, usize),
) -> Result<Summary> {
    let mut unsplit_profiles = Vec::new();
    let mut split_profiles = Vec::new();
    let mut row_stats = (0u64, 0u64);
    for (pass, split_d2d) in [(0, false), (1, true)] {
        let mut scene = Scene::new_for_layout(hwnd, layout)?;
        assert!(
            scene.gpu.adapter().starts_with("Hardware"),
            "必须运行在真实硬件 GPU 上，当前适配器: {}",
            scene.gpu.adapter()
        );
        seed_covers(&mut scene, 6)?;
        scene.gpu.enable_profiler(split_d2d)?;
        let mut m = make_model();
        for i in 0..12 {
            step_fn(&mut m, &mut scene, i);
            scene.frame(&mut m, None)?;
        }
        scene.gpu.clear_profiler();
        let before_rows = scene.p.carousel_optics.rows.stats();
        for i in 12..92 {
            step_fn(&mut m, &mut scene, i);
            scene.frame(&mut m, None)?;
        }
        let after_rows = scene.p.carousel_optics.rows.stats();
        let drained = scene.gpu.drain_profiler();
        if pass == 0 {
            unsplit_profiles = drained;
            row_stats = (
                after_rows.0.saturating_sub(before_rows.0),
                after_rows.1.saturating_sub(before_rows.1),
            );
        } else {
            split_profiles = drained;
        }
    }
    let summary = summarize(name, &unsplit_profiles, &split_profiles, row_stats);
    print_summary(&summary);
    Ok(summary)
}

#[test]
#[ignore = "真实 RTX 3070 Ti 硬件 D3D11 时间戳全场景性能剖析"]
fn rtx3070ti_hardware_gpu_profile() -> Result<()> {
    let window = create_composition_window()?;
    let layout_1300 = FrameLayout::new(1300, 840, 96, true, false);
    let layout_1080_max = FrameLayout::new(1920, 1080, 96, true, true);
    {
        let probe = Scene::new_for_layout(window.0, layout_1300)?;
        eprintln!("HARDWARE_ADAPTER: {}", probe.gpu.adapter());
        assert!(probe.gpu.adapter().starts_with("Hardware"));
    }

    for (tag, light, eco, cursor) in [
        ("Home_VScroll_1300x840_Light_Glass", true, false, (260., 120.)),
        ("Home_VScroll_1300x840_Dark_Glass", false, false, (260., 120.)),
        ("Home_VScroll_1300x840_Light_Eco", true, true, (260., 120.)),
        ("Home_VScroll_1300x840_Dark_Eco", false, true, (260., 120.)),
        ("Home_VScroll_1300x840_Light_Glass_CursorOverRow", true, false, (600., 320.)),
    ] {
        run_scenario(
            tag,
            window.0,
            layout_1300,
            || {
                let mut m = build_rich_home_model(light, eco);
                m.cursor = cursor;
                m.scroll = 120.0;
                m.target = 120.0;
                m
            },
            |m, _s, step| {
                if step % 6 == 0 {
                    let dir = if (step / 48) % 2 == 0 { 1.0 } else { -1.0 };
                    m.target = (m.target + dir * 180.0).clamp(40.0, 900.0);
                }
                m.tick(1.0 / 239.0);
            },
        )?;
    }

    for (tag, layout, light, eco) in [
        ("Fav_VScroll_1300x840_Light_Glass", layout_1300, true, false),
        ("Fav_VScroll_1300x840_Dark_Glass", layout_1300, false, false),
        ("Fav_VScroll_1300x840_Dark_Eco", layout_1300, false, true),
        ("Fav_VScroll_1920x1080_Max_Dark_Glass", layout_1080_max, false, false),
        ("Fav_VScroll_1920x1080_Max_Light_Glass", layout_1080_max, true, false),
        ("Fav_VScroll_1920x1080_Max_Dark_Eco", layout_1080_max, false, true),
    ] {
        run_scenario(
            tag,
            window.0,
            layout,
            || {
                let mut m = build_rich_favorites_model(light, eco);
                m.cursor = (600., 400.);
                m.scroll = 160.0;
                m.target = 160.0;
                m
            },
            |m, _s, step| {
                if step % 6 == 0 {
                    let dir = if (step / 48) % 2 == 0 { 1.0 } else { -1.0 };
                    m.target = (m.target + dir * 240.0).clamp(80.0, 2600.0);
                }
                m.tick(1.0 / 239.0);
            },
        )?;
    }

    for (tag, layout, light, eco) in [
        ("Fav_RealCovers_1300x840_Dark_Glass", layout_1300, false, false),
        ("Fav_RealCovers_1920x1080_Max_Dark_Glass", layout_1080_max, false, false),
        ("Fav_RealCovers_1920x1080_Max_Dark_Eco", layout_1080_max, false, true),
    ] {
        run_scenario(
            tag,
            window.0,
            layout,
            || {
                let mut m = Model::fixture();
                m.light = light;
                m.shell.prefs.eco_glass = eco;
                m.media.favorites = (0..120).collect();
                m.media.favorites_revision = 1;
                m.navigate(Page::Favorites);
                m.cursor = (600., 400.);
                m.scroll = 160.0;
                m.target = 160.0;
                m.tick(0.0);
                m
            },
            |m, _s, step| {
                if step % 6 == 0 {
                    let dir = if (step / 48) % 2 == 0 { 1.0 } else { -1.0 };
                    m.target = (m.target + dir * 240.0).clamp(80.0, 2200.0);
                }
                m.tick(1.0 / 239.0);
            },
        )?;
    }

    for (tag, light, eco) in [
        ("Home_HScroll_1300x840_Light_Glass", true, false),
        ("Home_HScroll_1300x840_Dark_Glass", false, false),
        ("Home_HScroll_1300x840_Dark_Eco", false, true),
    ] {
        run_scenario(
            tag,
            window.0,
            layout_1300,
            || {
                let mut m = build_rich_home_model(light, eco);
                m.scroll = 140.0;
                m.target = 140.0;
                m.cursor = (520., 280.);
                m
            },
            |m, s, step| {
                if step >= 1 && step % 8 == 0 {
                    let dir = if (step / 40) % 2 == 0 { 1.0 } else { -1.0 };
                    let _ = m.carousel_wheel(dir, s.h, true);
                }
                m.tick(1.0 / 239.0);
            },
        )?;
    }

    for (tag, layout) in [
        ("Stage_Anim_1300x840_Dark", layout_1300),
        ("Stage_Anim_1920x1080_Max_Dark", layout_1080_max),
    ] {
        run_scenario(
            tag,
            window.0,
            layout,
            || {
                let mut m = Model::fixture();
                m.light = false;
                m.click(Action::Toggle);
                m.click(Action::Stage);
                for _ in 0..40 {
                    m.tick(0.016);
                }
                m
            },
            |m, _s, _step| {
                m.tick(1.0 / 239.0);
            },
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "验证单 BitmapBrush 复用绘制多张不同圆角封面像素准确且零 PushLayer"]
fn image_bitmap_brush_renders_distinct_rounded_covers_without_push_layer() -> Result<()> {
    use crate::{covers::Pixels, paint::rect};
    let window = create_window()?;
    let mut gpu = Gpu::new(window.0, 260, 120, 96)?;
    let paint = crate::paint::Paint::new(gpu.context())?;
    let solid = |b: u8, g: u8, r: u8| -> Result<ID2D1Bitmap1> {
        let mut bgra = Vec::with_capacity(64 * 64 * 4);
        for _ in 0..64 * 64 {
            bgra.extend_from_slice(&[b, g, r, 255]);
        }
        crate::album::upload(
            gpu.context(),
            &Pixels {
                width: 64,
                height: 64,
                bgra,
            },
        )
    };
    paint.art.borrow_mut().insert((0, false), solid(10, 20, 240)?);
    paint.art.borrow_mut().insert((1, false), solid(230, 180, 20)?);

    let _ = paint.take_push_layers();
    gpu.begin();
    paint.clear(0x000000, 1.0);
    paint.image(0, rect(16., 16., 80., 80.), 18., false, 1.0)?;
    paint.image(1, rect(120., 16., 80., 80.), 18., false, 1.0)?;
    let layers = paint.take_push_layers();
    let bmp = gpu.finish_and_readback(None, true)?;
    assert_eq!(layers, 0, "圆角封面不得再调用 PushLayer");
    let px = |x: usize, y: usize| {
        let i = 54 + 4 * (y * 260 + x);
        [bmp[i], bmp[i + 1], bmp[i + 2]]
    };
    assert_eq!(px(56, 56), [10, 20, 240]);
    assert_eq!(px(160, 56), [230, 180, 20]);
    assert_eq!(px(16, 16), [0, 0, 0], "连续圆角外角必须保持透明背景");
    assert_eq!(px(120, 16), [0, 0, 0], "第二张图外角同样保持圆角裁切");
    Ok(())
}

#[test]
#[ignore = "在真实 RTX 3070 Ti 以 239Hz/120Hz/60Hz 节拍连续滚动并实时采样 nvidia-smi GPU% 与功耗"]
fn rtx3070ti_nvidia_smi_239hz() -> Result<()> {
    let window = create_composition_window()?;
    let l1300 = FrameLayout::new(1300, 840, 96, true, false);
    let l1080 = FrameLayout::new(1920, 1080, 96, true, true);
    for (tag, layout, fav, hz, total) in [
        ("Home_VScroll_1300x840_239Hz", l1300, false, 239u32, 600usize),
        ("Fav_RealCovers_1920x1080_Max_239Hz", l1080, true, 239, 600),
        ("Home_VScroll_1300x840_120Hz", l1300, false, 120, 300),
        ("Fav_RealCovers_1920x1080_Max_120Hz", l1080, true, 120, 300),
        ("Home_VScroll_1300x840_60Hz", l1300, false, 60, 150),
    ] {
        let period = Duration::from_nanos(1_000_000_000 / u64::from(hz));
        let mut scene = Scene::new_for_layout(window.0, layout)?;
        seed_covers(&mut scene, 6)?;
        let mut m = if fav {
            let mut m = Model::fixture();
            m.light = false;
            m.media.favorites = (0..120).collect();
            m.media.favorites_revision = 1;
            m.navigate(Page::Favorites);
            m
        } else {
            build_rich_home_model(true, false)
        };
        m.cursor = (260., 120.);
        m.scroll = 140.;
        m.target = 140.;
        m.tick(0.0);
        let t_start = Instant::now();
        let mut samples = Vec::new();
        for step in 0..total {
            let deadline = t_start + period * (step as u32 + 1);
            if step % 6 == 0 {
                let dir = if (step / 60) % 2 == 0 { 1.0 } else { -1.0 };
                m.target = (m.target + dir * 200.0).clamp(60.0, 2000.0);
            }
            m.tick(1.0 / hz as f32);
            scene.frame(&mut m, None)?;
            if step == total * 2 / 5 || step == total * 7 / 10 || step == total * 9 / 10 {
                if let Ok(out) = Command::new("nvidia-smi")
                    .args([
                        "--query-gpu=utilization.gpu,utilization.memory,power.draw,clocks.gr,pstate",
                        "--format=csv,noheader",
                    ])
                    .output()
                {
                    samples.push(String::from_utf8_lossy(&out.stdout).trim().to_string());
                }
            }
            while Instant::now() < deadline {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem > Duration::from_millis(2) {
                    std::thread::sleep(Duration::from_millis(1));
                } else {
                    std::hint::spin_loop();
                }
            }
        }
        let elapsed = t_start.elapsed().as_secs_f64();
        eprintln!(
            "LIVE_{}HZ {}: {} frames in {:.3}s ({:.1} FPS) | nvidia-smi={:?}",
            hz, tag, total, elapsed, total as f64 / elapsed, samples
        );
    }
    Ok(())
}
