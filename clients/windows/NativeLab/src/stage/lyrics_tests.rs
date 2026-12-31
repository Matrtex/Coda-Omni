// 主舞台超长歌词折行排版、逐字色阶合并、变高防重叠与无窗口 WARP 渲染回归测试。
use super::super::{layout::StageLayout, lyrics, theme::Theme};
use crate::{
    media::Track,
    model::{Action, Model, ROW},
    paint::{
        lyrics_flow::{
            compute_row_metrics, karaoke_runs, row_scale, row_text_width, LyricsFlow, MAX_SCALE,
            PRIMARY_LINE_HEIGHT, SUB_GAP, SUB_LINE_HEIGHT,
        },
        rect, Paint, Rect,
    },
};
use std::rc::Rc;
use unicode_segmentation::UnicodeSegmentation;
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::HMODULE,
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::*,
            Direct3D11::*,
            Dxgi::{Common::DXGI_FORMAT_B8G8R8A8_UNORM, IDXGIDevice},
        },
    },
};
use windows_numerics::Matrix3x2;

#[test]
fn wrapped_lyrics_flow_avoids_overlap_and_preserves_scroll_alignment() {
    // 单行无译文时严格等价于固定 ROW(69) 步长与线性焦点映射。
    let plain = LyricsFlow::from_heights(vec![(PRIMARY_LINE_HEIGHT, 0.0); 6]);
    for i in 0..6 {
        assert!((plain.rows[i].slot_h - ROW).abs() < 1e-4);
        assert!((plain.rows[i].center_y - i as f32 * ROW).abs() < 1e-4);
    }
    assert!((plain.focal_y(2.35 * ROW) - 2.35 * ROW).abs() < 1e-4);

    // 混合短句、3 行中文长句、4 行英文长句与 2 行译文：任意相邻两行在 1.14x 聚焦缩放下均无重叠。
    let mixed = LyricsFlow::from_heights([
        (PRIMARY_LINE_HEIGHT, 0.0),
        (PRIMARY_LINE_HEIGHT * 3.0, SUB_LINE_HEIGHT * 2.0),
        (PRIMARY_LINE_HEIGHT * 4.0, SUB_LINE_HEIGHT * 2.0),
        (PRIMARY_LINE_HEIGHT * 2.0, SUB_LINE_HEIGHT),
        (PRIMARY_LINE_HEIGHT, 0.0),
    ]);
    for i in 0..mixed.rows.len() - 1 {
        let a = mixed.rows[i];
        let b = mixed.rows[i + 1];
        let step = b.center_y - a.center_y;
        let scaled_need = a.content_h * 0.5 * MAX_SCALE + b.content_h * 0.5 + 8.0;
        assert!(
            step >= scaled_need,
            "第 {i} 行与下一行垂直间距不足: {step} < {scaled_need}"
        );
    }

    // 任意激活行索引都能精确对齐到视野聚焦原点，不受前置折行行数影响。
    for active in 0..mixed.rows.len() {
        let fy = mixed.focal_y(active as f32 * ROW);
        assert!((mixed.rows[active].center_y - fy).abs() < 1e-4);
        assert_eq!(mixed.focus_index(active as f32 * ROW), Some(active));
    }

    // 局部排版框确保译文紧跟折行主歌词下方 5 DIP 且整体关于 0 垂直居中，命中区严丝合缝无重叠。
    let r1 = compute_row_metrics(PRIMARY_LINE_HEIGHT * 3.0, SUB_LINE_HEIGHT * 2.0);
    let boxes = r1.local_boxes(row_text_width(520.0));
    let sub = boxes.sub.expect("存在译文时必须生成副行矩形");
    assert_eq!((boxes.primary.left, sub.left), (0., 0.));
    for scale in [1., 1.08, 1.18] {
        assert_eq!(row_scale(scale, true), row_scale(scale, false) * 0.85);
        for backing in [true, false] {
            let b = r1.local_boxes_scaled(row_text_width(520.), row_scale(scale, backing));
            assert_eq!((b.primary.left, b.sub.unwrap().left), (0., 0.));
            assert!(b.primary.right * MAX_SCALE <= 520.5);
        }
    }
    assert!((sub.top - boxes.primary.bottom - SUB_GAP).abs() < 1e-4);
    assert!((boxes.primary.top + sub.bottom).abs() < 1e-4);

    let vp = rect(600.0, 52.0, 560.0, 710.0);
    let origin = 52.0 + 710.0 * 0.38;
    let fy = mixed.focal_y(2.0 * ROW);
    let mut prev_bottom: Option<f32> = None;
    for row in &mixed.rows {
        let center = origin + (row.center_y - fy);
        if let Some(hit) = row.hit_rect(612.0, 1160.0, center, vp) {
            if let Some(pb) = prev_bottom {
                assert!(
                    hit.top + 0.01 >= pb,
                    "相邻歌词命中区重叠: {} < {pb}",
                    hit.top
                );
            }
            prev_bottom = Some(hit.bottom);
        }
    }

    // 跨视口边缘的长歌词行必须包含在可见区间内，避免滚动时突兀消失。
    let visible = mixed.visible_range(mixed.focal_y(0.0), origin, vp);
    assert!(visible.contains(&0) && visible.contains(&2));
}

#[test]
fn karaoke_runs_coalesce_cjk_english_emoji_and_stay_monotonic() {
    let sample =
        "在漫长夏夜的海岸线尽头 we keep running through the starlight 🎵 never fading away";
    let graphemes: Vec<&str> = sample.graphemes(true).collect();
    let total = graphemes.len();
    assert!(total > 50);

    // 起点零游标与满亮前奏/间奏均零 SetDrawingEffect 调用。
    assert_eq!(karaoke_runs(sample, 0.0, 16), (0, Vec::new()));
    assert_eq!(karaoke_runs(sample, total as f32, 16), (16, Vec::new()));

    // 句中推进：合并后仅需极少色阶段，且每字色阶与逐字亮度公式完全一致并单调递增。
    let mut prev = vec![0usize; total];
    for step in 1..=(total * 4) {
        let cursor = step as f32 * 0.25;
        let (base, runs) = karaoke_runs(sample, cursor, 16);
        assert!(runs.len() <= 4, "合并后色阶段过多: {}", runs.len());
        let mut utf16 = 0u32;
        for (i, g) in graphemes.iter().enumerate() {
            let len = g.encode_utf16().count() as u32;
            let resolved = runs
                .iter()
                .find(|r| utf16 >= r.start_utf16 && utf16 + len <= r.start_utf16 + r.len_utf16)
                .map_or(base, |r| r.shade);
            let expected =
                (crate::motion::illumination(i, cursor).clamp(0.0, 1.0) * 16.0).round() as usize;
            assert_eq!(resolved, expected, "第 {i} 字在 cursor={cursor} 色阶不匹配");
            assert!(resolved >= prev[i], "第 {i} 字亮度在切字边界发生回落");
            prev[i] = resolved;
            utf16 += len;
        }
    }
}

#[test]
fn warp_wrapped_lyrics_measure_cache_and_render_cjk_english_without_clip() -> Result<()> {
    unsafe {
        let mut device = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )?;
        let dxgi: IDXGIDevice = device.unwrap().cast()?;
        let dc =
            D2D1CreateDevice(&dxgi, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
        let target = dc.CreateBitmap(
            D2D_SIZE_U {
                width: 1300,
                height: 840,
            },
            None,
            0,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                ..Default::default()
            },
        )?;
        dc.SetTarget(&target);
        let paint = Paint::new(&dc)?;
        let max_w = row_text_width(480.0);

        // 1. 中英超长歌词、无空格长词与长译文均自动折行，绝不横向溢出裁切。
        let short = paint.measure_lyric_wrapped("晚风吹过旧车站", max_w, true)?;
        assert_eq!(short.lines, 1);
        assert!(short.height >= PRIMARY_LINE_HEIGHT);

        let long_cn = paint.measure_lyric_wrapped(
            "当暮色把整片海湾染成温柔琥珀色的时候我们沿着长堤慢慢走过没有尽头的夏日夜晚",
            max_w,
            true,
        )?;
        assert!(long_cn.lines >= 2 && long_cn.height >= PRIMARY_LINE_HEIGHT * 2.0);
        assert!(long_cn.width <= max_w + 0.5);

        let long_en = paint.measure_lyric_wrapped(
            "Somewhere beyond the restless ocean horizon we still remember every melody playing under silver clouds",
            max_w,
            true,
        )?;
        assert!(long_en.lines >= 2 && long_en.width <= max_w + 0.5);

        let unspaced = paint.measure_lyric_wrapped(
            "SupercalifragilisticexpialidociousSupercalifragilisticexpialidocious",
            max_w,
            true,
        )?;
        assert!(unspaced.lines >= 2 && unspaced.width <= max_w + 0.5);

        let long_sub = paint.measure_lyric_wrapped(
            "在遥远的海平线彼端我们依然记得银色云层下回荡的每一段旋律与潮汐回声",
            max_w,
            false,
        )?;
        assert!(long_sub.lines >= 2 && long_sub.height >= SUB_LINE_HEIGHT * 2.0);

        // 2. 整曲排布缓存命中与变更失效。
        let sample_rows = [
            (
                "晚风吹过旧车站",
                Some("Evening breeze over the old station"),
                false,
            ),
            (
                "Somewhere beyond the restless ocean horizon we still remember every melody playing under silver clouds",
                Some("在遥远的海平线彼端我们依然记得银色云层下回荡的每一段旋律与潮汐回声"),
                true,
            ),
        ];
        let f1 = paint.lyrics_flow(480.0, true, 17, sample_rows.iter().copied(), 2)?;
        let f2 = paint.lyrics_flow(480.0, true, 17, sample_rows.iter().copied(), 2)?;
        assert!(Rc::ptr_eq(&f1, &f2), "同宽同词下必须命中全曲排布缓存");
        let f3 = paint.lyrics_flow(360.0, true, 17, sample_rows.iter().copied(), 2)?;
        assert!(!Rc::ptr_eq(&f1, &f3), "列宽变化后必须重建折行排布");
        let f4 = paint.lyrics_flow(360.0, true, 18, sample_rows.iter().copied(), 2)?;
        assert!(!Rc::ptr_eq(&f3, &f4), "同样行数的新歌词不能复用原来的排版");

        // 3. 在离屏 WARP 上下文中验证深浅两套主题、逐字折行渲染、命中区不重叠与缓存稳态。
        let mut m = Model::new();
        m.media.tracks.push(Track {
            path: "sample.wav".into(),
            title: "Long Lyrics".into(),
            artist: "Coda".into(),
            album: "Stage".into(),
            duration: 180.0,
        });
        m.media.queue = vec![0];
        m.media.duration = 180.0;
        m.media.position = 12.6;
        m.shell.prefs.show_lyrics = true;
        m.media.lyrics = vec![
            (0.0, "晚风吹过旧车站".into()),
            (
                10.0,
                "当暮色把整片海湾染成温柔琥珀色的时候 we keep singing under silver clouds 🎵"
                    .into(),
            ),
            (
                18.0,
                "SupercalifragilisticexpialidociousSupercalifragilisticexpialidocious".into(),
            ),
        ];
        m.media.lyric_end = vec![10.0, 18.0, 26.0];
        m.media.translations = vec![
            String::new(),
            "在遥远的海平线彼端我们依然记得银色云层下回荡的每一段旋律与潮汐回声".into(),
            "超长无空格英文词紧急断行验证".into(),
        ];
        m.media.secondary = vec![false, true, false];
        m.stage.open = true;
        m.stage.frame = crate::motion::Frame {
            y: 0.0,
            scale: 1.0,
            opacity: 1.0,
            bar_opacity: 0.0,
            bar_y: 20.0,
            radius: 0.0,
        };
        m.lyrics.reset(m.active() as f32 * ROW);
        let layout = StageLayout::compute(1300.0, 840.0);

        for lum in [0.16_f32, 0.88_f32] {
            let theme = Theme::new(lum);
            paint.stage_palette(theme.light)?;
            m.hotspots.clear();
            dc.BeginDraw();
            dc.Clear(None);
            lyrics::render_right_column(
                &paint,
                &mut m,
                &layout,
                theme,
                Matrix3x2::identity(),
                true,
                840.0,
            )?;
            dc.EndDraw(None, None)?;

            let mut lyric_hits: Vec<(usize, Rect)> = m
                .hotspots
                .iter()
                .filter_map(|&(r, a)| match a {
                    Action::Lyric(idx) => Some((idx, r)),
                    _ => None,
                })
                .collect();
            lyric_hits.sort_by_key(|(idx, _)| *idx);
            assert_eq!(lyric_hits.len(), 3);
            for w in lyric_hits.windows(2) {
                assert!(w[1].1.top + 0.01 >= w[0].1.bottom, "渲染后的歌词命中区重叠");
            }
        }
        let cached_after_first = paint.wrapped_cache_len();
        m.lyrics.manual = true;
        dc.BeginDraw();
        lyrics::render_right_column(
            &paint,
            &mut m,
            &layout,
            Theme::new(0.16),
            Matrix3x2::identity(),
            true,
            840.0,
        )?;
        dc.EndDraw(None, None)?;
        assert_eq!(paint.wrapped_cache_len(), cached_after_first);

        // 4. 逐字动效跨折行像素验证：游标从首行推进至次行后，折行第二行的像素亮度显著提高。
        let staging = dc.CreateBitmap(
            D2D_SIZE_U {
                width: 1300,
                height: 840,
            },
            None,
            0,
            &D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                ..Default::default()
            },
        )?;
        let wrap_line = "当暮色把整片海湾染成温柔琥珀色的时候 we keep singing under silver clouds";
        let wrap_m = paint.measure_lyric_wrapped(wrap_line, max_w, true)?;
        assert!(wrap_m.lines >= 2);
        let box_r = rect(20.0, 20.0, max_w, wrap_m.height);
        let sample_second_line_alpha = |cursor: f32| -> Result<u64> {
            paint.stage_palette(false)?;
            dc.BeginDraw();
            dc.Clear(None);
            paint.lyrics(wrap_line, box_r, cursor)?;
            dc.EndDraw(None, None)?;
            staging.CopyFromBitmap(None, &target, None)?;
            let map = staging.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut sum = 0u64;
            let y0 = (20.0 + PRIMARY_LINE_HEIGHT) as u32;
            let y1 = (20.0 + PRIMARY_LINE_HEIGHT * 2.0).min(840.0) as u32;
            for y in y0..y1 {
                let row =
                    std::slice::from_raw_parts(map.bits.add((y * map.pitch) as usize), 500 * 4);
                for px in row.as_chunks::<4>().0 {
                    sum += px[3] as u64;
                }
            }
            staging.Unmap()?;
            Ok(sum)
        };
        let early = sample_second_line_alpha(3.0)?;
        let late = sample_second_line_alpha(wrap_line.graphemes(true).count() as f32)?;
        assert!(
            early > 0 && late > early * 3 / 2,
            "折行第二行逐字亮度应随游标跨行推进: early={early}, late={late}"
        );

        // 同一合成文本依次聚焦主唱、对唱和伴唱，实测字面左缘、字宽与透明度。
        let index = m.media.prepare_stream(
            "fixture:voice",
            Track {
                path: Default::default(),
                title: "合成".into(),
                artist: String::new(),
                album: String::new(),
                duration: 10.,
            },
        );
        m.media.current = index;
        m.media.queue = vec![index];
        m.media.apply_lyrics(r#"<tt>
          <p begin="1s" end="2s" ttm:agent="v1">MMMMMM</p>
          <p begin="2s" end="3s" ttm:agent="v2">MMMMMM</p>
          <p begin="3s" end="4s" ttm:agent="v20">MMMMMM</p>
          <p begin="4s" end="6s" ttm:role="x-bg"><span begin="4s" end="4.1s"> </span><span begin="4.1s" end="4.2s">　</span><span begin="4.2s" end="5s">MMMMMM</span></p>
        </tt>"#);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while m.media.lyrics.len() != 4 && std::time::Instant::now() < deadline {
            m.media.poll();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(m.media.lyrics.len(), 4);
        let mut sample = |t: f64| -> Result<(usize, usize, u8, u64)> {
            m.media.position = t;
            m.lyrics.reset(m.active() as f32 * ROW);
            m.lyrics.manual = false;
            paint.stage_palette(false)?;
            dc.BeginDraw();
            dc.Clear(None);
            lyrics::render_right_column(
                &paint,
                &mut m,
                &layout,
                Theme::new(0.16),
                Matrix3x2::identity(),
                true,
                840.,
            )?;
            dc.EndDraw(None, None)?;
            staging.CopyFromBitmap(None, &target, None)?;
            let map = staging.Map(D2D1_MAP_OPTIONS_READ)?;
            let (mut left, mut right, mut peak, mut sum) = (1300, 0, 0, 0u64);
            for y in layout.origin as u32 - 24..layout.origin as u32 + 24 {
                let row =
                    std::slice::from_raw_parts(map.bits.add((y * map.pitch) as usize), 1300 * 4);
                for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
                    if px[3] > 16 {
                        left = left.min(x);
                        right = right.max(x);
                        peak = peak.max(px[3]);
                        sum += px[3] as u64;
                    }
                }
            }
            staging.Unmap()?;
            assert!(right > left);
            Ok((left, right - left + 1, peak, sum))
        };
        let lead = sample(1.5)?;
        assert_eq!(lead, sample(2.5)?);
        assert_eq!(lead, sample(3.5)?);
        let waiting = sample(4.1)?;
        let mid = sample(4.6)?;
        let sung = sample(5.1)?;
        assert!(lead.0.abs_diff(sung.0) <= 1);
        assert!((sung.1 as f32 / lead.1 as f32 - 0.85).abs() < 0.025);
        assert!(sung.2 < lead.2 && sung.2 > lead.2 / 2);
        assert!(waiting.3 < mid.3 && mid.3 < sung.3);
        Ok(())
    }
}

#[test]
fn stage_lyrics_loading_transitions_cleanly_to_loaded_or_unavailable() {
    use crate::{model::LyricsState, online::Song};
    let mut m = Model::new();
    m.online.ready = true;
    let mut song = Song::default();
    song.source = "kugou".into();
    song.id = "song-1".into();
    song.title = "形容".into();
    let id0 = m.media.prepare_stream(
        "5:kugou:song-1",
        Track {
            path: std::path::PathBuf::new(),
            title: "形容".into(),
            artist: "沈以诚".into(),
            album: "大新闻".into(),
            duration: 269.0,
        },
    );
    let mut song2 = Song::default();
    song2.source = "kugou".into();
    song2.id = "song-2".into();
    song2.title = "纯音乐".into();
    let id1 = m.media.prepare_stream(
        "5:kugou:song-2",
        Track {
            path: std::path::PathBuf::new(),
            title: "纯音乐".into(),
            artist: "无词".into(),
            album: "专辑".into(),
            duration: 180.0,
        },
    );
    m.media.queue = vec![id0, id1];
    m.media.current = id0;
    m.shell.streams.insert(id0, song.clone());
    m.shell.streams.insert(id1, song2.clone());
    let key0 = m.track_lyrics_key(id0);
    let key1 = m.track_lyrics_key(id1);

    // 1. 切到在线曲目瞬间（甚至在 resolve/lyrics 请求发起之前）即进入 Loading(key)，绝不闪现“暂无同步歌词”。
    assert_eq!(m.lyrics_state(), LyricsState::Loading(key0.clone()));
    assert_eq!(lyrics::empty_state(&m, true), lyrics::LyricsEmptyState::Loading);

    // 2. 起播解析与异步歌词请求进行中均稳定保持 Loading(key)。
    m.shell.resolve = Some((id0, None));
    assert_eq!(m.lyrics_state(), LyricsState::Loading(key0.clone()));
    m.shell.resolve = None;
    m.online.set_lyrics_loading_for_test(true);
    assert_eq!(m.lyrics_state(), LyricsState::Loading(key0.clone()));

    // 3. 歌词到达后立即进入 Ready 态。
    m.media.lyrics = vec![(0.0, "像海风吹过".into())];
    assert_eq!(m.lyrics_state(), LyricsState::Ready);
    assert!(!m.lyrics_loading());

    // 4. 切到下一首无词曲目：在线接口尚未结算前始终保持 Loading(key1)，绝不提前闪出“暂无同步歌词”。
    m.media.current = id1;
    m.media.lyrics.clear();
    m.online.set_lyrics_loading_for_test(false);
    assert_eq!(m.lyrics_state(), LyricsState::Loading(key1.clone()));
    assert_eq!(lyrics::empty_state(&m, true), lyrics::LyricsEmptyState::Loading);

    // 5. 仅当该曲目的在线 /api/lyrics/resolve 显式结算为空/失败后，才转入 Empty(key1) 显示“暂无同步歌词”。
    m.online.mark_lyrics_settled_for_test(&song2);
    assert_eq!(m.lyrics_state(), LyricsState::Empty(key1.clone()));
    assert_eq!(
        lyrics::empty_state(&m, true),
        lyrics::LyricsEmptyState::Unavailable
    );

    // 6. 音质切换（quality=Some）不会让已结算无词曲目误闪“正在加载歌词…”。
    m.shell.resolve = Some((id1, Some("lossless".into())));
    assert_eq!(m.lyrics_state(), LyricsState::Empty(key1));
    assert_eq!(
        lyrics::empty_state(&m, true),
        lyrics::LyricsEmptyState::Unavailable
    );
}

#[test]
fn paused_restored_track_loads_and_applies_lyrics_on_first_stage_open() {
    use crate::{model::LyricsState, online::{Plugin, Song}};
    let mut m = Model::new();
    m.online.ready = true;
    let mut plugin = Plugin::default();
    plugin.id = "alpha".into();
    plugin.name = "Alpha".into();
    plugin.enabled = true;
    m.online.plugins.push(plugin);
    let mut song = Song::default();
    song.id = "paused-1".into();
    song.source = "alpha".into();
    song.title = "静止旋律".into();
    song.artist = "测试歌手".into();
    song.album = "测试专辑".into();
    let id = m.media.prepare_stream(
        "5:alpha:paused-1",
        Track {
            path: std::path::PathBuf::new(),
            title: "静止旋律".into(),
            artist: "测试歌手".into(),
            album: "测试专辑".into(),
            duration: 210.0,
        },
    );
    m.media.queue = vec![id];
    m.media.current = id;
    m.shell.streams.insert(id, song.clone());
    assert!(m.shell.current.is_none() && !m.playing());

    // 暂停态首次打开舞台：即使 shell.current 为空，也应处于加载态并在歌词返回后立刻应用。
    m.click(Action::Stage);
    assert!(m.stage.open);
    let key = m.track_lyrics_key(id);
    assert_eq!(m.lyrics_state(), LyricsState::Loading(key));
    m.online.set_lyrics_for_test("[00:05.00]暂停也能看见歌词\n");
    assert!(m.update_online());
    assert!(!m.playing());
    assert!(!m.online.has_unapplied_lyrics());
}
