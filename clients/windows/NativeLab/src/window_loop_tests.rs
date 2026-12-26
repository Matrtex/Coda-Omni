// 覆盖主定时器档位、缩放重入守卫、右键菜单水平滚轮刷新与舞台 B3 音质水珠滚动路由。
use super::*;

#[test]
fn hidden_window_stops_render_timers_and_keeps_audio_polling() {
    // 最小化/隐藏托盘且播放中：500ms 后台切歌轮询（零渲染）。
    assert_eq!(
        desired_timer(true, true, false, true, false, false),
        MainTimer::Background500
    );
    // 隐藏且暂停但 Scene 尚未释放：1000ms 后释放 GPU 显存。
    assert_eq!(
        desired_timer(true, true, false, false, false, false),
        MainTimer::DropScene1000
    );
    // 隐藏、暂停、Scene 已释放、无未保存数据：彻底停表（0 Hz）。
    assert_eq!(
        desired_timer(true, false, false, false, false, false),
        MainTimer::Off
    );
    // 可见且播放中非动画态：150ms 稳态节流轮询。
    assert_eq!(
        desired_timer(false, true, false, true, false, false),
        MainTimer::Steady150
    );
    // 可见且存在封面/接口后台加载：50ms 敏捷兜底，加载完成后自动回落。
    assert_eq!(
        desired_timer(false, true, false, false, true, false),
        MainTimer::Loading50
    );
    // 可见且空闲暂停：500ms 轻度轮询（平时休眠在 WaitMessage）。
    assert_eq!(
        desired_timer(false, true, false, false, false, false),
        MainTimer::Background500
    );
    // 可见且主动动画态：交由原生刷新率 VSync 帧循环控制，关闭定时器。
    assert_eq!(
        desired_timer(false, true, true, true, false, false),
        MainTimer::Off
    );
}

#[test]
fn in_resize_guard_unwinds_and_failure_reset_clears_scene_and_size() {
    assert!(!IN_RESIZE.get());
    let panicked = std::panic::catch_unwind(|| {
        let _g = InResizeGuard::enter().expect("should acquire guard");
        assert!(IN_RESIZE.get());
        assert!(InResizeGuard::enter().is_none());
        panic!("simulated resize panic");
    });
    assert!(panicked.is_err());
    assert!(!IN_RESIZE.get());

    let mut scene = Some(42u32);
    let mut size = (1280, 840, 144, true);
    let mut redraw = false;
    reset_after_resize_failure(&mut scene, &mut size, &mut redraw);
    assert!(scene.is_none());
    assert_eq!(size, (0, 0, 96, false));
    assert!(redraw);
}

#[test]
fn handle_wheel_marks_dirty_on_track_menu_hwheel_and_routes_stage_quality_droplet() {
    use crate::{
        model::Action,
        paint::rect,
        shell::Cmd,
        stage::droplet::StageDroplet,
    };
    let mut m = Model::fixture();
    m.register(rect(300., 200., 200., 40.), Action::Do(Cmd::Play(0)));
    let base_len = m.hotspots.len();
    m.show_track_menu(0, Some((320., 220.)));
    m.shell.track_menu_hotspot_base = Some(base_len);
    m.register(rect(320., 220., 184., 32.), Action::Do(Cmd::Enqueue(0)));
    m.cursor = (600., 400.);
    // 首页空白处水平滚轮关闭右键菜单后必须返回 dirty=true，且立刻截断旧菜单热点。
    assert!(handle_wheel(&mut m, 1.0, 840., true, false));
    assert_eq!(m.shell.panel, None);
    assert_eq!(m.hotspots.len(), base_len);
    assert_eq!(m.hit(330., 230.), Some(Action::Do(Cmd::Play(0))));

    // 舞台 B3 音质水珠超过 8 行时，水珠内垂直滚轮必须放行并推进 droplet.scroll_to。
    m.stage.set_open(true);
    m.shell.droplet.open(StageDroplet::Quality);
    m.shell.droplet.scroll_limit = 180.;
    m.hotspots.clear();
    m.register(rect(0., 0., 1300., 840.), Action::Do(Cmd::CloseDroplet));
    m.register(rect(80., 400., 224., 260.), Action::Do(Cmd::Block));
    m.register(rect(87., 440., 210., 29.), Action::Do(Cmd::Quality(2)));
    m.cursor = (140., 450.);
    assert!(handle_wheel(&mut m, 1.0, 840., false, false));
    assert!(m.shell.droplet.scroll_to > 0.);
}

#[test]
fn stage_wheel_on_volume_icon_adjusts_volume_triggers_hud_and_returns_to_idle() {
    use crate::{
        model::Action,
        shell::Cmd,
        stage::{droplet::StageDroplet, layout::StageLayout},
    };
    let mut m = Model::fixture();
    m.click(Action::Stage);
    for _ in 0..35 {
        m.tick(0.02);
    }
    assert!(m.stage.open && !m.stage.moving() && !m.playing());
    let layout = StageLayout::compute(1300., 840.);
    m.hotspots.clear();
    m.register(
        layout.volume_trigger,
        Action::Do(Cmd::StageDroplet(StageDroplet::Volume)),
    );
    m.cursor = (
        (layout.volume_trigger.left + layout.volume_trigger.right) * 0.5,
        (layout.volume_trigger.top + layout.volume_trigger.bottom) * 0.5,
    );
    let before = m.media.volume();
    assert!(handle_wheel(&mut m, -1.0, 840., false, false));
    assert!(m.media.volume() > before);
    assert!(m.shell.micro.hud > 0.9);
    assert!(m.animated());

    // 约 1 秒后微气泡自然淡出归零，静止舞台不再产生任何空闲重绘。
    for _ in 0..70 {
        m.tick(0.02);
    }
    assert_eq!(m.shell.micro.hud, 0.0);
    assert!(!m.animated());
}

#[test]
fn comment_badge_formats_exact_hundreds_thousands_and_ten_thousands() {
    assert_eq!(crate::stage::comment_badge_text_for_test(0), None);
    assert_eq!(crate::stage::comment_badge_text_for_test(88).as_deref(), Some("88"));
    assert_eq!(crate::stage::comment_badge_text_for_test(1200).as_deref(), Some("999+"));
    assert_eq!(crate::stage::comment_badge_text_for_test(12_345).as_deref(), Some("1.2万"));
    assert_eq!(crate::stage::comment_badge_text_for_test(150_000).as_deref(), Some("9.9万+"));
}
