// 冷启动分阶段耗时基准：量化 Gpu::create、Paint::new、首帧与第 2..10 帧封面上传峰值。
use super::*;
use crate::{
    media::Track,
    model::{Model, Page},
    online::{Plugin, Shelf, Song},
    paint::Paint,
    view::Scene,
    window_rect::FrameLayout,
};
use std::{
    fs,
    time::{Duration, Instant},
};

fn build_home_with_local_covers(dir: &Path) -> Model {
    let mut m = Model::new();
    m.light = false;
    m.navigate(Page::Home);
    let png = include_bytes!("../../../../CodaOmni.Windows/Assets/logo-dark.png");
    let mut pl = Plugin::default();
    pl.id = "alpha".into();
    pl.name = "云声源".into();
    pl.enabled = true;
    m.online.plugins.push(pl);
    for i in 0..24usize {
        let p = dir.join(format!("cover_{i:02}.png"));
        let _ = fs::write(&p, png);
        m.media.tracks.push(Track {
            path: p,
            title: format!("冷启动测试曲目 {i:02}"),
            artist: format!("测试歌手 {}", i % 6),
            album: format!("测试专辑 {}", i % 8),
            duration: 210.0 + i as f64,
        });
    }
    for i in 0..6usize {
        m.media.playlists.push(crate::media::Playlist {
            name: format!("我的歌单 {i}"),
            tracks: vec![i, (i + 1) % 24, (i + 2) % 24],
            ..Default::default()
        });
    }
    for i in 0..12usize {
        let mut rec = Shelf::default();
        rec.id = format!("rec-{i}");
        rec.name = format!("推荐歌单 {i}");
        rec.kind = "playlist".into();
        rec.source = "alpha".into();
        rec.play_count = Some(100_000 + i as u64 * 1000);
        m.online.shelves.push(rec);
    }
    for i in 0..16usize {
        let mut song = Song::default();
        song.id = format!("song-{i}");
        song.source = "alpha".into();
        song.title = format!("精选推荐 {i}");
        song.artist = format!("歌手 {}", i % 6);
        song.album = format!("专辑 {}", i % 6);
        song.duration = 200.0;
        m.online.recommend.push(song);
    }
    m.media.queue = (0..24).collect();
    m.media.current = 0;
    m.media.revision = 1;
    m.tick(0.0);
    m
}

struct StartupSample {
    gpu_create_ms: f64,
    paint_new_ms: f64,
    first_frame_ms: f64,
    total_interactive_ms: f64,
    frame_2_to_10_max_ms: f64,
    frame_ms: Vec<f64>,
    uploads_per_frame: Vec<usize>,
    total_uploaded: usize,
    icons_ms: f64,
    depth_ms: f64,
    carousel_ms: f64,
    gpu_plain_ms: f64,
}

fn run_once(hwnd: HWND, layout: FrameLayout, dir: &Path) -> Result<StartupSample> {
    let t0 = Instant::now();
    let gpu = Gpu::new_framed(hwnd, layout)?;
    let gpu_create_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let p = Paint::new(gpu.context())?;
    let paint_new_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let t_icons = Instant::now();
    let _icons = crate::glyphs::Icons::new(gpu.context())?;
    let icons_ms = t_icons.elapsed().as_secs_f64() * 1000.0;

    let t_depth = Instant::now();
    let _depth = crate::depth::Depth::new(gpu.context())?;
    let depth_ms = t_depth.elapsed().as_secs_f64() * 1000.0;

    let t_car = Instant::now();
    let _car = crate::pages::carousel::optics::Cache::new(gpu.context())?;
    let carousel_ms = t_car.elapsed().as_secs_f64() * 1000.0;

    let mut scene = Scene::from_parts(gpu, p, layout);
    let mut m = build_home_with_local_covers(dir);

    let mut frame_ms = Vec::with_capacity(10);
    let mut uploads_per_frame = Vec::with_capacity(10);
    let mut prev_rev = scene.p.albums.loaded_revision();

    let tf1 = Instant::now();
    let _ = scene.p.poll_covers(&mut m)?;
    scene.frame(&mut m, None)?;
    let first_frame_ms = tf1.elapsed().as_secs_f64() * 1000.0;
    let rev1 = scene.p.albums.loaded_revision();
    frame_ms.push(first_frame_ms);
    uploads_per_frame.push((rev1 - prev_rev) as usize);
    prev_rev = rev1;

    // 模拟真实冷启动：后台 WIC 解码陆续就绪后在第 2..10 帧完成封面上传与渲染。
    for _ in 2..=10 {
        std::thread::sleep(Duration::from_millis(8));
        let tf = Instant::now();
        let _ = scene.p.poll_covers(&mut m)?;
        scene.frame(&mut m, None)?;
        let ms = tf.elapsed().as_secs_f64() * 1000.0;
        let rev = scene.p.albums.loaded_revision();
        frame_ms.push(ms);
        uploads_per_frame.push((rev - prev_rev) as usize);
        prev_rev = rev;
    }
    let total_uploaded = prev_rev as usize;
    let frame_2_to_10_max_ms = frame_ms[1..].iter().copied().fold(0.0f64, f64::max);
    drop(scene);

    let tp = Instant::now();
    let plain = FrameLayout::new(layout.content_w_px, layout.content_h_px, layout.dpi, true, true);
    let _gpu_plain = Gpu::new_framed(hwnd, plain)?;
    let gpu_plain_ms = tp.elapsed().as_secs_f64() * 1000.0;

    Ok(StartupSample {
        gpu_create_ms,
        paint_new_ms,
        first_frame_ms,
        total_interactive_ms: gpu_create_ms + paint_new_ms + first_frame_ms,
        frame_2_to_10_max_ms,
        frame_ms,
        uploads_per_frame,
        total_uploaded,
        icons_ms,
        depth_ms,
        carousel_ms,
        gpu_plain_ms,
    })
}

fn median(vals: &mut [f64]) -> f64 {
    vals.sort_by(f64::total_cmp);
    vals[vals.len() / 2]
}

#[test]
#[ignore = "冷启动分阶段计时基准（支持硬件 GPU 与 CODA_LAB_WARP=1）"]
fn cold_startup_breakdown_bench() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("coda-startup-bench-{}", std::process::id()));
    let _ = fs::create_dir_all(&dir);
    let window = create_composition_window()?;

    for (label, layout) in [
        ("1300x840@96DPI", FrameLayout::new(1300, 840, 96, true, false)),
        (
            "1950x1260@144DPI",
            FrameLayout::new(1950, 1260, 144, true, false),
        ),
    ] {
        let mut samples = Vec::new();
        for _ in 0..5 {
            samples.push(run_once(window.0, layout, &dir)?);
        }
        let cold = &samples[0];
        let mut gpus: Vec<f64> = samples[1..].iter().map(|s| s.gpu_create_ms).collect();
        let mut paints: Vec<f64> = samples[1..].iter().map(|s| s.paint_new_ms).collect();
        let mut f1s: Vec<f64> = samples[1..].iter().map(|s| s.first_frame_ms).collect();
        let mut tots: Vec<f64> = samples[1..].iter().map(|s| s.total_interactive_ms).collect();
        let mut f210s: Vec<f64> = samples[1..].iter().map(|s| s.frame_2_to_10_max_ms).collect();
        let mut iconss: Vec<f64> = samples[1..].iter().map(|s| s.icons_ms).collect();
        let mut depths: Vec<f64> = samples[1..].iter().map(|s| s.depth_ms).collect();
        let mut cars: Vec<f64> = samples[1..].iter().map(|s| s.carousel_ms).collect();
        let mut plains: Vec<f64> = samples[1..].iter().map(|s| s.gpu_plain_ms).collect();

        eprintln!(
            "\n[STARTUP {label} COLD] gpu_create={:.2}ms (plain={:.2}ms, chrome_delta={:.2}ms) | paint_new={:.2}ms (icons={:.2}ms, depth={:.2}ms, carousel={:.2}ms) | first_frame={:.2}ms | total_interactive={:.2}ms | f2..10_max={:.2}ms | uploads={:?} (total={})",
            cold.gpu_create_ms,
            cold.gpu_plain_ms,
            (cold.gpu_create_ms - cold.gpu_plain_ms).max(0.0),
            cold.paint_new_ms,
            cold.icons_ms,
            cold.depth_ms,
            cold.carousel_ms,
            cold.first_frame_ms,
            cold.total_interactive_ms,
            cold.frame_2_to_10_max_ms,
            cold.uploads_per_frame,
            cold.total_uploaded
        );
        eprintln!(
            "[STARTUP {label} MED4] gpu_create={:.2}ms (plain={:.2}ms, chrome_delta={:.2}ms) | paint_new={:.2}ms (icons={:.2}ms, depth={:.2}ms, carousel={:.2}ms) | first_frame={:.2}ms | total_interactive={:.2}ms | f2..10_max={:.2}ms | f1..10={:?}",
            median(&mut gpus),
            median(&mut plains),
            (median(&mut gpus) - median(&mut plains)).max(0.0),
            median(&mut paints),
            median(&mut iconss),
            median(&mut depths),
            median(&mut cars),
            median(&mut f1s),
            median(&mut tots),
            median(&mut f210s),
            samples[1].frame_ms.iter().map(|v| (*v * 100.0).round() / 100.0).collect::<Vec<_>>()
        );
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
