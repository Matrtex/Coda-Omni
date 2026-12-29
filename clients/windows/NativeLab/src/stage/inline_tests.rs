// 验证主舞台右栏内联评论与播放列表的布局切换、键鼠热点保留、滚动、悬停按压与退场动画。
use super::super::{controls, dock, inline, inline_comments, layout::StageLayout, lyrics, theme::Theme};
use crate::{
    media::Track,
    model::{Action, Model, Page},
    paint::{Paint, Rect},
    shell::{Cmd, Edit, Panel},
};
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

unsafe fn headless_paint(width: u32, height: u32) -> Result<(Paint, ID2D1DeviceContext)> {
    let mut d3d = None;
    D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_WARP,
        HMODULE::default(),
        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None,
        D3D11_SDK_VERSION,
        Some(&mut d3d),
        None,
        None,
    )?;
    let dxgi: IDXGIDevice = d3d.unwrap().cast()?;
    let d2d: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
    let device = d2d.CreateDevice(&dxgi)?;
    let dc = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
    let target = dc.CreateBitmap(
        D2D_SIZE_U { width, height },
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
    Ok((paint, dc))
}

#[test]
fn inline_panel_ownership_distinguishes_stage_and_floating_bar() {
    let mut m = Model::fixture();
    // 非舞台（浮动播放条）展开队列必须保留原浮层抽屉，不归属舞台内联。
    m.show_panel(Panel::Queue);
    assert_eq!(inline::inline_panel(&m), None);

    // 进入舞台后，评论与队列均切换为右栏内联视图；音质、睡眠定时与右键菜单仍保持浮层。
    m.click(Action::Stage);
    m.tick(0.5);
    assert!(m.stage.open);
    m.show_panel(Panel::Comments);
    assert_eq!(inline::inline_panel(&m), Some(Panel::Comments));
    m.show_panel(Panel::Queue);
    assert_eq!(inline::inline_panel(&m), Some(Panel::Queue));
    m.show_panel(Panel::Quality);
    assert_eq!(inline::inline_panel(&m), None);
    m.show_panel(Panel::Sleep);
    assert_eq!(inline::inline_panel(&m), None);
    m.show_panel(Panel::Track(0));
    assert_eq!(inline::inline_panel(&m), None);

    // 舞台收起动画进行中，正在退场的内联队列不得闪回浮层抽屉。
    m.show_panel(Panel::Queue);
    m.tick(0.3);
    m.click(Action::Stage);
    assert!(!m.stage.open && m.shell.leaving && m.stage.frame.opacity > 0.001);
    assert_eq!(inline::inline_panel(&m), Some(Panel::Queue));
}

#[test]
fn comment_entry_parser_and_height_estimator_preserve_notes_and_wrapping() {
    let note =
        inline_comments::parse_comment_entry("我的听歌笔记 · 仅本机可见    晚风很好听", true);
    assert_eq!(note.author, "我的听歌笔记");
    assert_eq!(note.subtitle, Some("仅本机可见"));
    assert_eq!(note.body, "晚风很好听");
    assert_eq!(note.initial, '笔');

    let remote = inline_comments::parse_comment_entry("星海旅人    前奏一响就回到夏天", false);
    assert_eq!(remote.author, "星海旅人");
    assert_eq!(remote.subtitle, None);
    assert_eq!(remote.body, "前奏一响就回到夏天");
    assert_eq!(remote.initial, '星');

    let short_h = inline_comments::estimate_comment_body_height("好听", 480.);
    let long_h = inline_comments::estimate_comment_body_height(
        &"旋律像海风一样吹过整片海岸".repeat(6),
        320.,
    );
    assert!(long_h > short_h);

    assert_eq!(inline_comments::format_like_count(0), None);
    assert_eq!(inline_comments::format_like_count(128).as_deref(), Some("128"));
    assert_eq!(
        inline_comments::format_like_count(10_000).as_deref(),
        Some("1万")
    );
    assert_eq!(
        inline_comments::format_like_count(12_480).as_deref(),
        Some("1.2万")
    );
    assert_eq!(
        inline_comments::format_like_count(120_000_000).as_deref(),
        Some("1.2亿")
    );
}

#[test]
fn stage_inline_comments_and_queue_preserve_controls_scrolling_hover_and_exit() -> Result<()> {
    unsafe {
        let (paint, dc) = headless_paint(1300, 840)?;
        let mut m = Model::fixture();
        for idx in 0..18 {
            m.media.tracks.push(Track {
                path: format!("track-{idx}.wav").into(),
                title: format!("海湾夜曲 {idx}"),
                artist: "远岸乐队".into(),
                album: "潮汐".into(),
                duration: 215.,
            });
            m.media.queue.push(idx);
        }
        m.media.current = 0;
        m.media.duration = 215.;
        m.submit(Edit::Note(0), "夜色里循环的一首");

        m.click(Action::Stage);
        m.tick(0.5);
        assert!(m.stage.open);
        let layout = StageLayout::compute(1300., 840.);
        let right_col = layout.right_column(840.);

        // 1. 切换到内联评论：show_panel 会触发 request_comments 清空旧列表，随后模拟异步评论到达。
        m.command(Cmd::Pop(Panel::Comments));
        assert_eq!(
            m.online.local_notes.len(),
            1,
            "打开评论面板不应清除当前曲目的本机笔记"
        );
        m.online.comment_total = 16;
        m.online.comments = (0..16)
            .map(|i| crate::online::CommentItem {
                author: format!("听友{i}"),
                avatar: format!("https://img.example.test/avatar-{i}.jpg"),
                body: format!("第 {i} 条评论，测试舞台右栏内联滚动与自适应对比度"),
                likes: (i as u64 + 1) * 128,
                time: format!("2026-12-{:02}", (i % 28) + 1),
            })
            .collect();
        m.tick(0.3);
        assert_eq!(m.shell.panel, Some(Panel::Comments));
        for lum in [0.16_f32, 0.88_f32] {
            let theme = Theme::new(lum);
            m.hotspots.clear();
            dc.BeginDraw();
            dc.Clear(None);
            controls::render_left_column(&paint, &mut m, &layout, theme, 0, true)?;
            dock::render_bottom_dock(&paint, &mut m, &layout, theme, 0, true)?;
            let comments_fade = m.shell.fade.v;
            inline::render_right_panel(
                &paint,
                &mut m,
                &layout,
                theme,
                Panel::Comments,
                true,
                840.,
                comments_fade,
                0.,
                true,
            )?;
            dc.EndDraw(None, None)?;

            assert!(m.hotspots.iter().any(|(_, a)| *a == Action::Toggle));
            assert!(m.hotspots.iter().any(|(_, a)| *a == Action::Step(1)));
            assert!(!m
                .hotspots
                .iter()
                .any(|(_, a)| matches!(a, Action::Lyric(_))));
            let hot_rect = m
                .hotspots
                .iter()
                .find(|(_, a)| *a == Action::Do(Cmd::Comments(false)))
                .map(|(r, _)| *r)
                .expect("缺少热门排序按钮");
            let latest_rect = m
                .hotspots
                .iter()
                .find(|(_, a)| *a == Action::Do(Cmd::Comments(true)))
                .map(|(r, _)| *r)
                .expect("缺少最新排序按钮");
            let note_count = m
                .hotspots
                .iter()
                .filter(|(_, a)| *a == Action::Do(Cmd::Input(Edit::Note(0))))
                .count();
            assert_eq!(note_count, 2, "底部听歌感受输入条与圆形发送键均应可点击");
            assert!(hot_rect.left >= right_col.left && latest_rect.right <= right_col.right);
            assert!(m.shell.panel_limit > 0., "长评论列表应计算出正滚动上限");
        }

        let thumb = m
            .hotspots
            .iter()
            .find(|(_, a)| *a == Action::Do(Cmd::PanelThumb))
            .unwrap()
            .0;
        let (tx, ty) = (thumb.left + 6., thumb.top + 8.);
        m.down(tx, ty);
        m.pointer(tx, ty + 40.);
        assert!(m.shell.offset > 0. && m.shell.offset == m.shell.scroll_to);
        m.up(tx, ty + 40., false);
        // 滚轮滚动内联评论、排序切换与悬停/按压反馈。
        m.wheel(3., 840.);
        m.tick(0.25);
        assert!(m.shell.offset > 0.);
        let latest_rect = m
            .hotspots
            .iter()
            .find(|(_, a)| *a == Action::Do(Cmd::Comments(true)))
            .unwrap()
            .0;
        let cx = (latest_rect.left + latest_rect.right) * 0.5;
        let cy = (latest_rect.top + latest_rect.bottom) * 0.5;
        m.pointer(cx, cy);
        m.tick(0.1);
        assert!(m.shell.micro.moving(), "悬停排序按钮应触发微动效");
        m.down(cx, cy);
        m.tick(0.05);
        m.up(cx, cy, false);
        assert!(m.online.comments_latest);

        // 2. 直接切换至内联播放列表：验证虚拟化行、排序按钮、悬停移动与清空操作。
        m.command(Cmd::Pop(Panel::Queue));
        m.tick(0.3);
        assert_eq!(m.shell.panel, Some(Panel::Queue));
        let theme = Theme::new(0.16);
        m.hotspots.clear();
        dc.BeginDraw();
        dc.Clear(None);
        controls::render_left_column(&paint, &mut m, &layout, theme, 0, true)?;
        dock::render_bottom_dock(&paint, &mut m, &layout, theme, 0, true)?;
        let queue_fade = m.shell.fade.v;
        inline::render_right_panel(
            &paint,
            &mut m,
            &layout,
            theme,
            Panel::Queue,
            true,
            840.,
            queue_fade,
            0.,
            true,
        )?;
        dc.EndDraw(None, None)?;

        assert!(m.hotspots.iter().any(|(_, a)| *a == Action::Do(Cmd::Mode)));
        assert!(m.hotspots.iter().any(|(_, a)| *a == Action::Do(Cmd::Clear)));
        let second_row: Rect = m
            .hotspots
            .iter()
            .find(|(_, a)| *a == Action::Do(Cmd::QueuePlay(1)))
            .map(|(r, _)| *r)
            .expect("队列第二首应渲染并可点");
        assert!(second_row.left >= right_col.left && second_row.right <= right_col.right);
        assert!(m.shell.panel_limit > 0.);

        // 指针悬停队列第二行时应呈现上移/下移与移除按钮。
        m.cursor = (
            second_row.left + 30.,
            (second_row.top + second_row.bottom) * 0.5,
        );
        m.hotspots.clear();
        dc.BeginDraw();
        inline::render_right_panel(
            &paint,
            &mut m,
            &layout,
            theme,
            Panel::Queue,
            true,
            840.,
            1.,
            0.,
            true,
        )?;
        dc.EndDraw(None, None)?;
        assert!(m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::Move(1, -1))));
        assert!(m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::Move(1, 1))));
        assert!(m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::Remove(1))));

        // 3. 退场动画与 Esc 两段关闭：先平滑退回歌词（退场帧不注册过期内联热点），再按 Esc 关闭舞台。
        m.escape();
        assert!(m.shell.leaving && m.stage.open);
        m.tick(0.08);
        let fade = m.shell.fade.v;
        assert!(fade > 0. && fade < 1.);
        m.hotspots.clear();
        dc.BeginDraw();
        lyrics::render_right_column_ex(
            &paint,
            &mut m,
            &layout,
            theme,
            Matrix3x2::identity(),
            true,
            840.,
            1. - fade,
            fade < 0.5,
        )?;
        let exit_dy = 8. * (1. - m.shell.slide.v);
        inline::render_right_panel(
            &paint,
            &mut m,
            &layout,
            theme,
            Panel::Queue,
            true,
            840.,
            fade,
            exit_dy,
            false,
        )?;
        dc.EndDraw(None, None)?;
        assert!(!m
            .hotspots
            .iter()
            .any(|(_, a)| matches!(a, Action::Do(Cmd::QueuePlay(_)))));

        m.tick(0.3);
        assert_eq!(m.shell.panel, None);
        assert!(m.stage.open);
        m.escape();
        assert!(!m.stage.open);

        // 4. 空队列态应展示“去主页发现音乐”入口。
        m.command(Cmd::Clear);
        m.click(Action::Stage);
        m.tick(0.4);
        m.command(Cmd::Pop(Panel::Queue));
        m.tick(0.3);
        m.hotspots.clear();
        dc.BeginDraw();
        inline::render_right_panel(
            &paint,
            &mut m,
            &layout,
            theme,
            Panel::Queue,
            false,
            840.,
            1.,
            0.,
            true,
        )?;
        dc.EndDraw(None, None)?;
        assert!(m
            .hotspots
            .iter()
            .any(|(_, a)| *a == Action::Do(Cmd::Go(Page::Home))));
        Ok(())
    }
}

#[test]
fn stage_cover_has_no_click_to_pause_and_quality_label_never_flashes_auto() {
    use crate::{
        online::{Plugin, Song},
        stage::{dock::quality_trigger_width, layout::StageLayout},
    };
    let mut m = Model::new();
    let mut pl = Plugin::default();
    pl.id = "demo-cloud".into();
    pl.name = "云音乐".into();
    pl.enabled = true;
    pl.logged_in = true;
    m.online.plugins.push(pl);
    let mut song = Song::default();
    song.source = "demo-cloud".into();
    song.id = "42".into();
    song.title = "Always Online".into();
    song.artist = "林俊杰".into();
    let id = m.media.prepare_stream(
        "10:demo-cloud:42",
        Track {
            path: Default::default(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: String::new(),
            duration: 220.,
        },
    );
    m.shell.streams.insert(id, song.clone());
    m.media.queue.push(id);
    m.media.current = id;

    // 切歌解析尚未返回实际音质且未设置平台偏好时，仅展示平台名，不闪现「自动音质」。
    let (label, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(label, "云音乐");
    assert!(!label.contains("自动音质"));

    // 解析完成后平滑切到真实音质展示。
    m.online.current_quality_id = "jyeffect".into();
    let (resolved, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(resolved, "云音乐 · 高清臻音");

    // 切歌时静默解析，不写入「正在解析播放地址…」弹窗状态。
    m.online.resolve_song(song, "", false);
    assert!(m.online.status.is_empty());

    // 验证舞台左栏大封面不注册点击暂停（Action::Toggle），仅底部播控保留 Toggle。
    let layout = StageLayout::compute(1300., 840.);
    let cover_cx = (layout.cover.left + layout.cover.right) * 0.5;
    let cover_cy = (layout.cover.top + layout.cover.bottom) * 0.5;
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
        )
        .unwrap();
        let dxgi: IDXGIDevice = device.unwrap().cast().unwrap();
        let dc = D2D1CreateDevice(&dxgi, None)
            .unwrap()
            .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
            .unwrap();
        let target = dc
            .CreateBitmap(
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
                    dpiX: 96.,
                    dpiY: 96.,
                    bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
                    ..Default::default()
                },
            )
            .unwrap();
        dc.SetTarget(&target);
        let paint = Paint::new(&dc).unwrap();
        m.hotspots.clear();
        dc.BeginDraw();
        controls::render_left_column(&paint, &mut m, &layout, Theme::new(0.16), id, true).unwrap();
        dock::render_bottom_dock(&paint, &mut m, &layout, Theme::new(0.16), id, true).unwrap();
        dc.EndDraw(None, None).unwrap();
    }
    assert_eq!(m.hit(cover_cx, cover_cy), None);
    assert_eq!(m.hit(layout.transport_cx, layout.controls_y), Some(Action::Toggle));
}

#[test]
fn tools_indicator_ignores_default_repeat_all_and_quality_capsule_is_28dip_centered() {
    use crate::media::PlayMode;
    let mut m = Model::new();
    // 所有常规播放模式（列表循环、顺序、随机、单曲循环）均不应点亮「⋯」蓝点。
    assert_eq!(m.media.mode, PlayMode::RepeatAll);
    assert!(!dock::tools_has_active_indicator(&m));
    m.media.mode = PlayMode::Sequence;
    assert!(!dock::tools_has_active_indicator(&m));
    m.media.mode = PlayMode::Shuffle;
    assert!(!dock::tools_has_active_indicator(&m));
    m.media.mode = PlayMode::RepeatOne;
    assert!(!dock::tools_has_active_indicator(&m));

    // 无论桌面歌词开启或设置非零歌词偏移，舞台右下角「⋯」均彻底不显示蓝点。
    m.media.mode = PlayMode::RepeatAll;
    m.shell.prefs.desktop = true;
    assert!(!dock::tools_has_active_indicator(&m));
    m.shell.prefs.desktop = false;
    m.shell.prefs.offset = 2;
    assert!(!dock::tools_has_active_indicator(&m));

    // 底部左侧音质触发区高 28 DIP、严格居中于 controls_y，且静息态完全零底色（仅悬停/按压出现轻量底色）。
    let layout = StageLayout::compute(1300., 840.);
    let q = layout.quality_trigger(140.);
    assert_eq!(q.bottom - q.top, 28.);
    assert!(((q.top + q.bottom) * 0.5 - layout.controls_y).abs() < 1e-3);
    assert_eq!(q.left, layout.body_left);
    assert_eq!(dock::quality_trigger_fill_alpha(false, 0., 0., 1.), 0.);
    assert_eq!(dock::quality_trigger_fill_alpha(true, 0., 0., 1.), 0.);
    assert!(dock::quality_trigger_fill_alpha(false, 1., 0., 1.) > 0.05);
    assert!(dock::quality_trigger_fill_alpha(true, 0., 1., 1.) > 0.04);
}

#[test]
fn stage_resolving_label_never_flashes_official_player_and_matches_hub_quality_names() {
    use crate::{
        online::{Plugin, Song},
        stage::dock::quality_trigger_width,
    };
    let mut m = Model::new();
    let mut pl = Plugin::default();
    pl.id = "demo-apple".into();
    pl.name = "演示音频源".into();
    pl.installed = true;
    pl.enabled = true;
    pl.logged_in = true;
    pl.player_origin = Some("https://player.example.test".into());
    m.online.plugins.push(pl);
    let mut song = Song::default();
    song.source = "demo-apple".into();
    song.id = "100".into();
    song.title = "测试曲目".into();
    song.artist = "测试歌手".into();
    let id = m.media.prepare_stream(
        "10:demo-apple:100",
        Track {
            path: Default::default(),
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: String::new(),
            duration: 200.,
        },
    );
    m.shell.streams.insert(id, song.clone());
    m.media.queue.push(id);
    m.media.current = id;
    m.shell.prefs.platform_qualities.insert("demo-apple".into(), "lossless".into());

    // 1. 解析进行中（shell.resolve 为 Some）：只显示「<来源> · 正在解析…」，绝不提前闪成「官方播放器 ↗」或偏好音质。
    m.shell.resolve = Some((id, None));
    let (resolving_label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(resolving_label, "演示音频源 · 正在解析…");
    assert!(!can_pick);
    assert!(!resolving_label.contains("官方播放器"));

    // 2. 切档解析中同样显示等待态，不闪变旧音质。
    m.online.current_quality_id = "lossless".into();
    m.shell.resolve = Some((id, Some("higher".into())));
    let (switching_label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(switching_label, "演示音频源 · 正在解析…");
    assert!(!can_pick);

    // 3. 解析完成为无损整曲（quality=lossless, actualQuality=alac）：展示「无损」，绝不误标官方播放器。
    m.shell.resolve = None;
    m.online.current_quality_id = "lossless".into();
    m.online.current_actual_quality_id = "alac".into();
    m.online.current_preview = false;
    let (lossless_label, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(lossless_label, "演示音频源 · 无损");
    assert!(!lossless_label.contains("官方播放器"));

    // 4. 解析回退为高质量整曲（quality=lossless, actualQuality=aac-256）：展示「高质量」。
    m.online.current_actual_quality_id = "aac-256".into();
    let (hq_label, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(hq_label, "演示音频源 · 高质量");
    assert!(!hq_label.contains("官方播放器"));

    // 5. 确认为试听回退且无官方播放器路径时显示试听文案；有官方播放器路径且不可选档时才切换「试听 · 官方播放器 ↗」。
    m.online.current_actual_quality_id.clear();
    m.online.current_quality_id = "higher".into();
    m.online.current_preview = true;
    let (trial_label, _, _, _) = quality_trigger_width(&m, id, true, true);
    assert!(trial_label.contains("试听"), "{trial_label}");
}

#[test]
fn stage_handles_downgrade_trial_conflict_unknown_actual_single_failure_cache_and_redraw_stop() {
    use crate::{
        media::AudioCache,
        online::{Plugin, QualityOption, Song},
        stage::dock::quality_trigger_width,
        view::stage_idle_key,
        window_loop::{timer_for_loop, MainTimer},
    };
    use std::time::Duration;

    let mut m = Model::new();
    let mut pl = Plugin::default();
    pl.id = "demo-apple".into();
    pl.name = "演示音频源".into();
    pl.installed = true;
    pl.enabled = true;
    pl.logged_in = true;
    pl.player_origin = Some("https://player.example.test".into());
    m.online.plugins.push(pl);

    let mut song = Song::default();
    song.source = "demo-apple".into();
    song.id = "200".into();
    song.title = "测试曲目2".into();
    song.artist = "测试歌手".into();
    song.data = serde_json::json!({ "webPlayerPath": "/song/200" });

    let make_track = || Track {
        path: Default::default(),
        title: song.title.clone(),
        artist: song.artist.clone(),
        album: String::new(),
        duration: 210.,
    };
    let id = m.media.prepare_stream("10:demo-apple:200", make_track());
    m.shell.streams.insert(id, song.clone());
    m.media.queue.push(id);
    m.media.current = id;
    m.shell.current = Some((id, song.clone()));
    m.shell.prefs.platform_qualities.insert("demo-apple".into(), "alac".into());
    m.online.quality_options = vec![
        QualityOption {
            id: "alac".into(),
            label: "无损".into(),
            detail: String::new(),
            badge: String::new(),
            reason: String::new(),
            available: true,
            selectable: true,
            requires_vip: false,
        },
        QualityOption {
            id: "custom-studio".into(),
            label: "录音室母带".into(),
            detail: String::new(),
            badge: String::new(),
            reason: String::new(),
            available: true,
            selectable: true,
            requires_vip: false,
        },
    ];
    m.online.qualities = vec!["alac".into()];
    m.online.supports_quality_switch = true;

    // 1. 实际降档：逻辑档 alac，实际档 aac-256 -> 显示「高质量」而非「无损」。
    m.online.current_quality_id = "alac".into();
    m.online.current_actual_quality_id = "aac-256".into();
    m.online.current_preview = false;
    let (label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(label, "演示音频源 · 高质量");
    assert!(can_pick);

    // 2. higher 单独显示「较高」；带试听标志即使 actualQuality=alac 也优先显示「试听」。
    m.online.current_quality_id = "higher".into();
    m.online.current_actual_quality_id.clear();
    m.online.current_preview = false;
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 较高");

    m.online.current_actual_quality_id = "alac".into();
    m.online.current_preview = true;
    m.online.supports_quality_switch = false;
    let (trial_label, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(trial_label, "试听 · 官方播放器 ↗ · 演示音频源");
    assert!(!can_pick);

    // 3. 未知实际档先尝试有效目录标签，找不到再尝试逻辑档目录标签，最终才显示「未知音质」。
    m.online.current_preview = false;
    m.online.current_quality_id = "alac".into();
    m.online.current_actual_quality_id = "custom-studio".into();
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 录音室母带");

    m.online.current_actual_quality_id = "unknown-raw-tier".into();
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 无损");

    m.online.current_quality_id = "unknown-logical".into();
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 未知音质");

    // 4. 切档交接：预解码待交接时（即使 shell.resolve 已被取走）仍显示解析态、参与界面缓存键并维持重绘；
    //    交接完成后恢复实际档并停止重绘。
    let mut wav_bytes = Vec::with_capacity(44 + 8000);
    let data_len: u32 = 8000;
    wav_bytes.extend_from_slice(b"RIFF");
    wav_bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav_bytes.extend_from_slice(b"WAVEfmt ");
    wav_bytes.extend_from_slice(&16u32.to_le_bytes());
    wav_bytes.extend_from_slice(&1u16.to_le_bytes());
    wav_bytes.extend_from_slice(&1u16.to_le_bytes());
    wav_bytes.extend_from_slice(&8000u32.to_le_bytes());
    wav_bytes.extend_from_slice(&8000u32.to_le_bytes());
    wav_bytes.extend_from_slice(&1u16.to_le_bytes());
    wav_bytes.extend_from_slice(&8u16.to_le_bytes());
    wav_bytes.extend_from_slice(b"data");
    wav_bytes.extend_from_slice(&data_len.to_le_bytes());
    wav_bytes.resize(44 + data_len as usize, 128);
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv_bytes = wav_bytes.clone();
    let _srv = std::thread::spawn(move || {
        for _ in 0..2 {
            if let Ok((mut sock, _)) = listener.accept() {
                let mut req = [0u8; 512];
                let _ = std::io::Read::read(&mut sock, &mut req);
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: audio/wav\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    srv_bytes.len()
                );
                let _ = std::io::Write::write_all(&mut sock, head.as_bytes());
                let _ = std::io::Write::write_all(&mut sock, &srv_bytes);
            }
        }
    });
    let ticket = format!(
        "http://127.0.0.1:{port}/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef"
    );
    let _ = m.media.play_stream("10:demo-apple:200", make_track(), &ticket, "");
    m.online.current_quality_id = "alac".into();
    m.online.current_actual_quality_id = "alac".into();
    m.online.current_preview = false;
    m.shell.resolve = None;
    let (paint, _dc) = unsafe { headless_paint(1280, 800).unwrap() };
    let key_before = stage_idle_key(&m, &paint, 1280., 800., 96, 1.0);

    m.media.switch_quality_with_actual(&ticket, "alac".into(), "aac-256".into(), false);
    if m.media.has_pending_quality_switch() {
        assert!(m.media.switching_quality(id));
        assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 正在解析…");
        assert_ne!(stage_idle_key(&m, &paint, 1280., 800., 96, 1.0), key_before);
        // 交接等待期间 timer_for_loop 仍需驱动重绘/轮询。
        m.stage.open = true;
        m.stage.frame.opacity = 1.;
        m.media.playing = false;
        assert_eq!(timer_for_loop(false, None, &m), MainTimer::Loading50);
        m.media.cancel_quality();
        assert!(!m.media.has_pending_quality_switch());
    }
    // 交接完成后无挂起状态、未在播放且舞台静息，应退出 Loading50 并停止重绘。
    m.stage.open = true;
    m.stage.frame.opacity = 1.;
    m.media.playing = false;
    m.media.importing = false;
    m.shell.busy = false;
    m.shell.resolve = None;
    assert!(!m.animated());
    assert!(matches!(
        timer_for_loop(false, None, &m),
        MainTimer::Off | MainTimer::Background500
    ));

    // 5. 缓存命中恢复实际档：缓存中逻辑档为 alac、实际档为 aac-256，命中后显示「高质量」。
    let cache_dir = std::env::temp_dir().join(format!("coda-stage-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cache_dir);
    let cache = AudioCache::start(cache_dir.clone(), true, 256);
    cache.record_quality("demo-apple", "200", "alac");
    cache.record_actual_quality("demo-apple", "200", "alac", "aac-256");
    let key = crate::media::audio_cache::cache_key("demo-apple", "200", "alac");
    assert_eq!(cache.lookup_actual_quality(&key), "aac-256");
    m.online.bind_cached_song(&song, "alac".into(), cache.lookup_actual_quality(&key));
    assert_eq!(m.online.current_quality_id, "alac");
    assert_eq!(m.online.current_actual_quality_id, "aac-256");
    assert_eq!(quality_trigger_width(&m, id, true, true).0, "演示音频源 · 高质量");
    std::thread::sleep(Duration::from_millis(30));
    let _ = std::fs::remove_dir_all(&cache_dir);

    // 6. 单曲失败：只展示来源与可用官方入口，绝不回显偏好音质或试听前缀。
    m.online.current_quality_id.clear();
    m.online.current_actual_quality_id.clear();
    m.online.current_preview = true;
    m.shell.current = None;
    m.shell.auto_skip.failed_track = Some(id);
    let (failed_with_url, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(failed_with_url, "官方播放器 ↗ · 演示音频源");
    assert!(!can_pick);
    assert!(!failed_with_url.contains("无损"));
    assert!(!failed_with_url.contains("试听"));

    // 无可用官方播放器入口时，单曲失败只展示来源名称。
    m.online.plugins[0].player_origin = None;
    let (failed_no_url, _, can_pick, _) = quality_trigger_width(&m, id, true, true);
    assert_eq!(failed_no_url, "演示音频源");
    assert!(!can_pick);
    assert!(!failed_no_url.contains("官方播放器"));
    assert!(!failed_no_url.contains("无损"));
}
