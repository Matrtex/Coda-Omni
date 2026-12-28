// 桌面歌词三套配色预设持久化、鱼眼切行弹性放大、外缘失焦柔化分级与纯行级 LRC sung_cursor 覆盖单测。

use super::{
    blur::blur_blend_weights,
    geometry::{
        row_blur_dip, row_transform_for_metrics, FisheyeMetrics, Spring, ACTIVE_REST_SCALE,
    },
    FisheyeState,
};
use crate::{
    desktop::menu::{action_for_id, MenuAction},
    model::Model,
    shell::{Cmd, DesktopLyricsPreset, DesktopLyricsStyle, Prefs},
};
use std::time::{Duration, Instant};

#[test]
fn desktop_color_presets_default_switch_persist_and_map_context_menu() {
    let mut m = Model::new();
    assert_eq!(m.shell.prefs.desktop_color_preset, DesktopLyricsPreset::WarmGold);

    for preset in [
        DesktopLyricsPreset::PureMoon,
        DesktopLyricsPreset::ClearCyan,
        DesktopLyricsPreset::WarmGold,
    ] {
        m.command(Cmd::DesktopColorPreset(preset));
        assert_eq!(m.shell.prefs.desktop_color_preset, preset);
        assert!(m.shell.toast.contains(preset.label()));
        let parsed: Prefs = serde_json::from_str(&serde_json::to_string(&m.shell.prefs).unwrap()).unwrap();
        assert_eq!(parsed.desktop_color_preset, preset);
    }

    // 缺失该字段的旧配置默认回退「暖金护眼」。
    let legacy: Prefs = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.desktop_color_preset, DesktopLyricsPreset::WarmGold);

    // 核对右键菜单命令映射。
    assert_eq!(action_for_id(101), MenuAction::Style(DesktopLyricsStyle::Classic));
    assert_eq!(action_for_id(102), MenuAction::Style(DesktopLyricsStyle::LeftFisheye));
    assert_eq!(action_for_id(201), MenuAction::Preset(DesktopLyricsPreset::WarmGold));
    assert_eq!(action_for_id(202), MenuAction::Preset(DesktopLyricsPreset::PureMoon));
    assert_eq!(action_for_id(203), MenuAction::Preset(DesktopLyricsPreset::ClearCyan));
    assert_eq!(action_for_id(301), MenuAction::FitLeft);
    assert_eq!(action_for_id(302), MenuAction::Lock);
    assert_eq!(action_for_id(303), MenuAction::Close);
    assert_eq!(action_for_id(0), MenuAction::None);
}

#[test]
fn fisheye_elastic_pop_curve_overshoots_cleanly_and_converges_to_zero_redraw_idle() {
    let mut pop = Spring::pop();
    pop.trigger_pop();
    assert!(pop.value <= 0.90, "切行起始缩放应从收缩态弹起，实际={}", pop.value);

    let mut peak = 0.0f32;
    let mut settled_step = None;
    for step in 1..=80 {
        let moving = pop.step(0.016);
        peak = peak.max(pop.value);
        if !moving {
            settled_step = Some(step);
            break;
        }
    }
    assert!(
        peak >= ACTIVE_REST_SCALE + 0.06 && peak <= ACTIVE_REST_SCALE + 0.12,
        "弹性放大过冲应明显且克制（约 1.12..1.18），实际峰值={peak}"
    );
    assert!(
        settled_step.is_some_and(|s| s <= 75),
        "弹性动画应在约 1.2s 内彻底停稳，实际步数={settled_step:?}"
    );
    assert_eq!(pop.value, ACTIVE_REST_SCALE);
    assert_eq!(pop.velocity, 0.0);
    assert!(!pop.moving());
}

#[test]
fn fisheye_outer_blur_grades_monotonically_from_crisp_center_to_soft_edges() {
    let metrics = FisheyeMetrics::compute(380.0, 960.0, 1.0);
    let half = metrics.visible_half_rows;
    assert!(half >= 4);

    // 中心行完全清晰，零失焦模糊。
    let center = row_transform_for_metrics(0.0, true, ACTIVE_REST_SCALE, &metrics);
    assert_eq!(center.blur, 0.0);
    assert_eq!(blur_blend_weights(center.blur), (1.0, 0.0, 0.0));

    // 越往外（|offset| = 1..=half）模糊半径严格单调递增、上下完全对称，柔化权重递升、锐利权重递减。
    let mut prev_blur = 0.0;
    let mut prev_sharp = 1.0;
    let mut prev_soft = 0.0;
    for d in 1..=half {
        let pos = row_transform_for_metrics(d as f32, false, ACTIVE_REST_SCALE, &metrics);
        let neg = row_transform_for_metrics(-(d as f32), false, ACTIVE_REST_SCALE, &metrics);
        assert!((pos.blur - neg.blur).abs() < 1e-5, "上下外缘模糊应对称");
        assert!(pos.blur > prev_blur, "d={d} 模糊应大于上一级: {} <= {prev_blur}", pos.blur);
        let (sharp, soft, _) = blur_blend_weights(pos.blur);
        assert!(sharp < prev_sharp, "越往外清晰矢量权重应越低");
        assert!(soft > prev_soft, "越往外柔化位图权重应越高");
        prev_blur = pos.blur;
        prev_sharp = sharp;
        prev_soft = soft;
    }
    assert!((row_blur_dip(half as f32, half) - 2.0).abs() < 0.05);
    assert!(blur_blend_weights(2.0).2 > 0.20, "最外缘应启用柔和远缘扩散权重");
}

#[test]
fn fisheye_plain_lrc_restores_smooth_sung_cursor_coverage_like_salon() {
    let mut m = Model::new();
    m.media.lyrics = vec![
        (10.0, "对焦 她的爱 对慢了".into()),
        (14.0, "爱人会失去可爱".into()),
        (18.5, "记低 这感慨 世事变".into()),
    ];
    m.media.lyric_end = vec![14.0, 18.5, 23.0];
    m.media.lyrics_revision = 1;
    m.media.playing = true;

    let mut state = FisheyeState::default();
    let t0 = Instant::now();

    m.media.position = 14.0;
    let s_start = state.sync(&m, t0);
    assert_eq!(s_start.active_text, "爱人会失去可爱");
    assert!(s_start.active_span.is_none());
    assert_eq!(s_start.active_progress, 0.0);

    // 播放到句中（7 字估算时长 2.38s，1.19s 处恰约 50% 覆盖进度）。
    m.media.position = 15.19;
    let s_mid = state.sync(&m, t0 + Duration::from_millis(50));
    assert!(
        (s_mid.active_progress - 0.5).abs() < 0.05,
        "普通 LRC 句中覆盖进度应平滑推进而非直接 1.0，实际={}",
        s_mid.active_progress
    );

    // 超过演唱估算时长后封顶 1.0，不越界。
    m.media.position = 17.5;
    let s_done = state.sync(&m, t0 + Duration::from_millis(100));
    assert_eq!(s_done.active_progress, 1.0);
}

#[test]
#[ignore = "需要 Windows 分层窗和 DirectWrite，始终隐藏"]
fn fisheye_renders_all_three_presets_with_outer_blur_and_cluttered_shadow() -> windows::core::Result<()> {
    use super::render::FisheyeCanvas;
    use crate::desktop::{
        contrast::{spread_to_shadow_boost, Ink},
        layout::monitor_work_and_dpi,
        Overlay,
    };

    let mut m = Model::new();
    m.media.lyrics = (0..12)
        .map(|i| (i as f64 * 3.0, format!("爱人会失去可爱 第{:02}句", i + 1)))
        .collect();
    m.media.lyric_end = (0..12).map(|i| (i + 1) as f64 * 3.0).collect();
    m.media.translations = (0..12).map(|_| "我只需要你做一件事".into()).collect();
    m.media.lyrics_revision = 1;
    m.media.position = 16.0;
    m.shell.prefs.desktop_style = DesktopLyricsStyle::LeftFisheye;

    let win = Overlay::open(None, DesktopLyricsStyle::LeftFisheye, None)?;
    let (work, dpi) = monitor_work_and_dpi(win.anchor);
    let mut canvas = FisheyeCanvas::new_configured(dpi, work, None, 1.0)?;
    let mut state = FisheyeState::default();
    let snap = state.sync_with_half(&m, Instant::now(), canvas.metrics.visible_half_rows);

    for preset in DesktopLyricsPreset::ALL {
        let ink = Ink::for_preset(preset).with_shadow_boost(spread_to_shadow_boost(0.32));
        canvas.ink = [ink; 2];
        canvas.invalidate_soft_cache();
        let frame = crate::desktop::render::Frame {
            progress: 0.48,
            hover: 0.0,
            unlock_alpha: 0.0,
            unlock_hover: false,
            unlock_press: false,
            playing: true,
            light: false,
            fisheye: true,
            pressed: 0,
            hovered: 0,
        };
        canvas.present(win.hwnd, windows::Win32::Foundation::POINT::default(), &frame, &snap)?;
        let _ = unsafe { windows::Win32::Graphics::Gdi::GdiFlush() };
        // 验证左下角空白区 100% 透明无黑框底板。
        let blank = unsafe { canvas.buffer.pixel(10, canvas.size.cy - 20) }.unwrap();
        assert_eq!(blank >> 24, 0, "预设 {:?} 不得绘制任何黑框底板", preset);
    }
    Ok(())
}
