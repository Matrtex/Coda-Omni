// 桌面歌词三套配色预设持久化、鱼眼切行弹性放大、外缘失焦柔化分级与纯行级 LRC sung_cursor 覆盖单测。

use super::{
    blur::{blur_blend_weights, SoftCacheStamp, SOFT_CACHE_LIMIT},
    geometry::{
        row_blur_dip, row_transform_for_metrics, FisheyeMetrics, Spring, ACTIVE_REST_SCALE,
    },
    timeline::Segment,
    FisheyeState,
};
use crate::{
    desktop::{
        layout::current_line,
        menu::{action_for_id, MenuAction},
        tests::select_fixture,
    },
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
fn spring_guards_non_finite_targets_values_and_dt() {
    let mut s = Spring::scroll(2.0);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        s.set_target(bad);
        assert_eq!(s.target, 2.0, "非有限目标不得污染弹簧目标");
        s.snap(bad);
        assert_eq!((s.value, s.target), (2.0, 2.0));
    }

    // 非有限 dt 回落 0.016 正常步进而不产生 NaN。
    s.set_target(5.0);
    assert!(s.step(f32::NAN));
    assert!(s.value.is_finite() && s.velocity.is_finite() && s.value > 2.0);
    assert!(s.step(f32::INFINITY));
    assert!(s.value.is_finite() && s.velocity.is_finite());

    // 内部状态若被非有限值污染，立即 snap 到有限 target 并停止重绘。
    s.value = f32::NAN;
    s.velocity = f32::INFINITY;
    assert!(!s.step(0.016));
    assert_eq!((s.value, s.target, s.velocity), (5.0, 5.0, 0.0));
    assert!(!s.moving());
}

#[test]
fn soft_glyph_cache_stamp_tracks_dpi_scale_and_device_generation() {
    use crate::desktop::contrast::{DARK, WARM_GOLD};
    let base = SoftCacheStamp::from_state(1, 0xffeef2f8, 96, 27.5, 0);
    assert_ne!(base, SoftCacheStamp::from_state(2, 0xffeef2f8, 96, 27.5, 0));
    assert_ne!(base, SoftCacheStamp::from_state(1, 0xfff2f5fa, 96, 27.5, 0));
    assert_ne!(base, SoftCacheStamp::from_state(1, 0xffeef2f8, 144, 27.5, 0));
    assert_ne!(base, SoftCacheStamp::from_state(1, 0xffeef2f8, 96, 33.0, 0));
    assert_ne!(base, SoftCacheStamp::from_state(1, 0xffeef2f8, 96, 27.5, 1));
    assert_eq!(SoftCacheStamp::from_state(1, 0xffeef2f8, 96, f32::NAN, 0).scale_q, 0);
    assert_eq!(SOFT_CACHE_LIMIT, 40);

    // 柔影档位或明暗背景体系变化时也必须触发整行离屏位图缓存失效。
    let dark_low = SoftCacheStamp::from_ink(1, WARM_GOLD.with_shadow_boost(0), 96, 27.5, 0);
    let dark_hi = SoftCacheStamp::from_ink(1, WARM_GOLD.with_shadow_boost(192), 96, 27.5, 0);
    let light_bg = SoftCacheStamp::from_ink(1, DARK, 96, 27.5, 0);
    assert_ne!(dark_low, dark_hi);
    assert_ne!(dark_low, light_bg);
}

#[test]
fn locked_fisheye_spring_animation_keeps_60fps_and_defers_contrast_sampling() {
    use super::fisheye_timer_interval_ms;
    use crate::desktop::{
        contrast::{Adaptive, ContrastSurface, Ink, Surface},
        render::Frame,
    };
    use windows::Win32::Foundation::{POINT, RECT};

    // 1. 锁定穿透且无悬停时，只要鱼眼切行/弹性动画进行中必须保持 16ms（~60fps），不得降到 50ms（20fps）。
    assert_eq!(fisheye_timer_interval_ms(true, true, false, false, true, 0.5, 0.5), 16);
    assert_eq!(fisheye_timer_interval_ms(true, false, false, false, true, 0.0, 0.0), 16);
    // 收敛静息后立即回落原低功耗节拍（非锁定暂停 0ms，锁定无悬停静止 250ms）。
    assert_eq!(fisheye_timer_interval_ms(false, false, false, false, false, 0.0, 0.0), 0);
    assert_eq!(fisheye_timer_interval_ms(false, true, false, false, false, 0.0, 0.0), 250);

    // 2. 动画期间 allow_sample=false 绝不触发同步桌面 BitBlt 取样；动画结束后立即恢复取样。
    struct CountingSurface(usize);
    impl ContrastSurface for CountingSurface {
        fn sample_surface(&self, _: RECT, _: POINT) -> Option<[Surface; 2]> {
            Some([Surface { mean: 0.15, spread: 0.25 }; 2])
        }
        fn apply_ink(&mut self, _: [Ink; 2]) -> bool {
            self.0 += 1;
            true
        }
    }
    struct ProbeSurface {
        samples: std::cell::Cell<usize>,
    }
    impl ContrastSurface for ProbeSurface {
        fn sample_surface(&self, _: RECT, _: POINT) -> Option<[Surface; 2]> {
            self.samples.set(self.samples.get() + 1);
            Some([Surface { mean: 0.15, spread: 0.25 }; 2])
        }
        fn apply_ink(&mut self, _: [Ink; 2]) -> bool {
            false
        }
    }
    let mut adaptive = Adaptive::new();
    let mut probe = ProbeSurface { samples: std::cell::Cell::new(0) };
    let frame = Frame {
        progress: 0.2,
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
    let _ = adaptive.update_with_sampling(
        &mut probe,
        RECT::default(),
        POINT::default(),
        &frame,
        DesktopLyricsPreset::WarmGold,
        false,
        16,
        false,
    );
    assert_eq!(probe.samples.get(), 0, "动画帧不得触发同步桌面取样");
    let _ = adaptive.update_with_sampling(
        &mut probe,
        RECT::default(),
        POINT::default(),
        &frame,
        DesktopLyricsPreset::WarmGold,
        false,
        33,
        true,
    );
    assert_eq!(probe.samples.get(), 1, "动画结束后应正常恢复背景取样");
    let mut c = CountingSurface(0);
    let _ = adaptive.update_with_sampling(
        &mut c,
        RECT::default(),
        POINT::default(),
        &frame,
        DesktopLyricsPreset::WarmGold,
        false,
        33,
        false,
    );
    assert_eq!(c.0, 1);

    // 3. 最近刚采过样 -> 切行触发动画（只置 pending 不采样）-> 动画结束立即补采，无需苦等 1000ms IDLE_MS。
    let mut deferred = Adaptive::new();
    let mut dp = ProbeSurface { samples: std::cell::Cell::new(0) };
    let _ = deferred.update_with_sampling(
        &mut dp, RECT::default(), POINT::default(), &frame, DesktopLyricsPreset::WarmGold, true, 33, true,
    );
    assert_eq!(dp.samples.get(), 1);
    std::thread::sleep(Duration::from_millis(105));
    // 模拟切行且动画中：moved=true (含 snap.line_changed), allow_sample=false -> 严禁同步 BitBlt。
    let _ = deferred.update_with_sampling(
        &mut dp, RECT::default(), POINT::default(), &frame, DesktopLyricsPreset::WarmGold, true, 16, false,
    );
    assert_eq!(dp.samples.get(), 1, "切行动画帧不得触发同步取样");
    // 动画收敛结束首帧：moved=false, allow_sample=true -> 必须立刻补采。
    let _ = deferred.update_with_sampling(
        &mut dp, RECT::default(), POINT::default(), &frame, DesktopLyricsPreset::WarmGold, false, 33, true,
    );
    assert_eq!(dp.samples.get(), 2, "切行动画结束后应立即消费 pending 补采");
}

#[test]
fn fisheye_four_cache_invalidation_matrix_and_prewarm_device_lost_recovery() {
    use super::{
        blur::{classify_prewarm_error, ActiveShadowKey, SubSpriteKey},
        render::LAYOUT_CACHE_LIMIT,
    };
    use windows::{
        core::Error,
        Win32::Foundation::{D2DERR_RECREATE_TARGET, E_OUTOFMEMORY},
    };

    // 1. 布局缓存与离屏精灵缓存容量上限严格对齐为 40。
    assert_eq!(LAYOUT_CACHE_LIMIT, SOFT_CACHE_LIMIT);
    assert_eq!(LAYOUT_CACHE_LIMIT, 40);

    // 2. ActiveShadowKey 失效矩阵（词库修订/行号/文本/明暗/柔影档/DPI/字号/设备代数）。
    let a0 = ActiveShadowKey {
        revision: 1, index: 2, text: "词".into(), on_dark_bg: true,
        shadow_boost: 64, dpi: 96, scale_q: 275, device_generation: 0,
    };
    assert_ne!(a0, ActiveShadowKey { revision: 2, ..a0.clone() });
    assert_ne!(a0, ActiveShadowKey { index: 3, ..a0.clone() });
    assert_ne!(a0, ActiveShadowKey { text: "新".into(), ..a0.clone() });
    assert_ne!(a0, ActiveShadowKey { on_dark_bg: false, ..a0.clone() });
    assert_ne!(a0, ActiveShadowKey { shadow_boost: 128, ..a0.clone() });
    assert_ne!(a0, ActiveShadowKey { dpi: 144, ..a0.clone() });
    assert_ne!(a0, ActiveShadowKey { scale_q: 320, ..a0.clone() });
    assert_ne!(a0, ActiveShadowKey { device_generation: 1, ..a0.clone() });

    // 3. SubSpriteKey 失效矩阵（译文/色值/透明度/明暗/柔影档/DPI/译文字号/设备代数）。
    let s0 = SubSpriteKey {
        text: "译文".into(), sub_color: 0xffffebb8, sub_alpha: 242, on_dark_bg: true,
        shadow_boost: 64, dpi: 96, sub_font_q: 130, device_generation: 0,
    };
    assert_ne!(s0, SubSpriteKey { text: "新译文".into(), ..s0.clone() });
    assert_ne!(s0, SubSpriteKey { sub_color: 0xffcbefff, ..s0.clone() });
    assert_ne!(s0, SubSpriteKey { sub_alpha: 240, ..s0.clone() });
    assert_ne!(s0, SubSpriteKey { on_dark_bg: false, ..s0.clone() });
    assert_ne!(s0, SubSpriteKey { shadow_boost: 192, ..s0.clone() });
    assert_ne!(s0, SubSpriteKey { dpi: 144, ..s0.clone() });
    assert_ne!(s0, SubSpriteKey { sub_font_q: 160, ..s0.clone() });
    assert_ne!(s0, SubSpriteKey { device_generation: 1, ..s0.clone() });

    // 4. 离屏预热 DeviceLost 策略：首次 D2DERR_RECREATE_TARGET 触发重建重试，二次失败直接上抛，非设备错安全降级。
    assert_eq!(classify_prewarm_error(Error::from(D2DERR_RECREATE_TARGET), 0).unwrap(), true);
    assert_eq!(
        classify_prewarm_error(Error::from(D2DERR_RECREATE_TARGET), 1).unwrap_err().code(),
        D2DERR_RECREATE_TARGET
    );
    assert_eq!(classify_prewarm_error(Error::from(E_OUTOFMEMORY), 0).unwrap(), false);
}

#[test]
fn plain_lrc_edge_cases_pause_switch_seek_last_line_interlude_zero_dur_and_verbatim_exclusivity() {
    let mut m = Model::new();
    m.media.lyrics = vec![
        (5.0, "第一句测试".into()),
        (9.0, "".into()),
        (12.0, "末行无结束时间戳".into()),
    ];
    m.media.lyric_end = vec![9.0, 12.0];
    m.media.lyrics_revision = 1;
    m.media.playing = false;

    let mut state = FisheyeState::default();
    let t0 = Instant::now();

    // 1. 前奏（早于首句）进度保持 0.0；暂停态时间静止时进度严格不推进且不启动动画。
    m.media.position = 2.0;
    assert_eq!(current_line(&m).progress, 0.0);
    assert_eq!(state.sync(&m, t0).active_progress, 0.0);

    m.media.position = 5.85;
    let p_pause_1 = current_line(&m).progress;
    let f_pause_1 = state.sync(&m, t0 + Duration::from_millis(16));
    assert!((0.3..0.7).contains(&p_pause_1));
    assert!(!f_pause_1.animating);
    let p_pause_2 = current_line(&m).progress;
    let f_pause_2 = state.sync(&m, t0 + Duration::from_millis(500));
    assert_eq!(p_pause_1, p_pause_2);
    assert_eq!(f_pause_1.active_progress, f_pause_2.active_progress);
    assert!(!f_pause_2.animating);

    // 2. 前后 seek：向前推进、向后回退都能立即同步覆盖进度。
    m.media.playing = true;
    m.media.position = 6.5;
    let fwd = current_line(&m).progress;
    let fwd_f = state.sync(&m, t0 + Duration::from_millis(520)).active_progress;
    assert!(fwd > p_pause_1 && fwd_f > f_pause_1.active_progress);
    m.media.position = 5.2;
    let back = current_line(&m).progress;
    let back_f = state.sync(&m, t0 + Duration::from_millis(540)).active_progress;
    assert!(back < p_pause_1 && back_f < f_pause_1.active_progress);

    // 3. 空行间奏与末行无下时间戳：空行安全跳过/不崩，末行按字数估算平滑覆满至 1.0。
    m.media.position = 10.5;
    let interlude = state.sync(&m, t0 + Duration::from_millis(560));
    assert_eq!(interlude.active_progress, 1.0);
    m.media.position = 13.36;
    let last_classic = current_line(&m);
    let last_fisheye = state.sync(&m, t0 + Duration::from_millis(580));
    assert_eq!(last_classic.text, "末行无结束时间戳");
    assert!((0.3..0.75).contains(&last_classic.progress));
    assert!((0.3..0.75).contains(&last_fisheye.active_progress));
    m.media.position = 20.0;
    assert_eq!(current_line(&m).progress, 1.0);
    assert_eq!(state.sync(&m, t0 + Duration::from_millis(600)).active_progress, 1.0);

    // 4. 零时长行安全兜底（不出现 NaN / 除零）。
    let zero_seg = Segment {
        source_line: 0,
        text: "零时长".into(),
        translation: String::new(),
        begin: 10.0,
        end: 10.0,
        words: Vec::new(),
    };
    let z_mid = zero_seg.fallback_progress(10.15);
    assert!(z_mid.is_finite() && (0.0..=1.0).contains(&z_mid));
    assert_eq!(zero_seg.fallback_progress(15.0), 1.0);

    // 5. 切歌 + 逐字与普通 LRC 互斥：带真实逐字时间轴时严格按音节等待，不走 sung_cursor 抢跑。
    let verbatim_packet = serde_json::json!({
        "main": "[1000,4000](1800,1000,0)慢(2800,1000,0)拍"
    });
    select_fixture(&mut m, "逐字歌", &verbatim_packet.to_string());
    m.media.seek(1.4);
    let v_classic = current_line(&m);
    let v_fisheye = state.sync(&m, t0 + Duration::from_millis(650));
    assert!(v_classic.span.is_some() && v_fisheye.active_span.is_some());
    assert_eq!(v_classic.progress, 0.0, "逐字歌词起唱前不得被 sung_cursor 提前扫亮");
    assert_eq!(v_fisheye.active_progress, 0.0);

    // 切回普通行级 LRC 歌后，立即恢复 sung_cursor 平滑覆盖。
    select_fixture(&mut m, "普通新歌", "[00:00]全新普通一句\n[00:05]第二句");
    m.media.seek(1.02);
    let plain_classic = current_line(&m);
    let plain_fisheye = state.sync(&m, t0 + Duration::from_millis(700));
    assert!(plain_classic.span.is_none() && plain_fisheye.active_span.is_none());
    assert!((0.35..0.65).contains(&plain_classic.progress));
    assert!((0.35..0.65).contains(&plain_fisheye.active_progress));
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

#[test]
#[ignore = "测量左侧鱼眼动画单帧渲染耗时（Windows Direct2D/DirectWrite 实测）"]
fn fisheye_animation_frame_timing_benchmark() -> windows::core::Result<()> {
    use super::render::FisheyeCanvas;
    use crate::desktop::{
        contrast::{spread_to_shadow_boost, Ink},
        layout::monitor_work_and_dpi,
        Overlay,
    };

    let mut m = Model::new();
    m.media.lyrics = (0..20)
        .map(|i| (i as f64 * 3.0, format!("爱人会失去可爱 对焦她的爱 第{:02}句", i + 1)))
        .collect();
    m.media.lyric_end = (0..20).map(|i| (i + 1) as f64 * 3.0).collect();
    m.media.translations = (0..20).map(|_| "我只需要你做一件事 记低这感慨".into()).collect();
    m.media.lyrics_revision = 1;
    m.media.playing = true;
    m.shell.prefs.desktop_style = DesktopLyricsStyle::LeftFisheye;

    let win = Overlay::open(None, DesktopLyricsStyle::LeftFisheye, None)?;
    let (work, dpi) = monitor_work_and_dpi(win.anchor);
    let mut canvas = FisheyeCanvas::new_configured(dpi, work, None, 1.0)?;
    let ink = Ink::for_preset(DesktopLyricsPreset::WarmGold)
        .with_shadow_boost(spread_to_shadow_boost(0.32));
    canvas.ink = [ink; 2];

    let mut state = FisheyeState::default();
    let mut now = Instant::now();
    m.media.position = 18.0;
    let init_snap = state.sync_with_half(&m, now, canvas.metrics.visible_half_rows);
    let mut frame = crate::desktop::render::Frame {
        progress: 0.45,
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
    // 预热首帧
    canvas.present(win.hwnd, windows::Win32::Foundation::POINT::default(), &frame, &init_snap)?;

    // 触发切行（第 6 句 -> 第 7 句），连续渲染 30 帧真实动画（滚动 + 弹性放大 + 扫光）
    m.media.position = 21.05;
    let mut times_ms = Vec::with_capacity(30);
    for i in 0..30 {
        now += Duration::from_millis(16);
        m.media.position = 21.05 + i as f64 * 0.016;
        let snap = state.sync_with_half(&m, now, canvas.metrics.visible_half_rows);
        frame.progress = snap.active_progress;
        let t0 = Instant::now();
        canvas.present(win.hwnd, windows::Win32::Foundation::POINT::default(), &frame, &snap)?;
        times_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    let first = times_ms[0];
    let avg = times_ms.iter().sum::<f64>() / times_ms.len() as f64;
    let steady_avg = times_ms[1..].iter().sum::<f64>() / (times_ms.len() - 1) as f64;
    let max = times_ms.iter().copied().fold(0.0f64, f64::max);
    let min = times_ms.iter().copied().fold(f64::INFINITY, f64::min);
    eprintln!(
        "FISHEYE_BENCH size={}x{} dpi={} rows={} first={:.2}ms avg={:.2}ms steady_avg={:.2}ms min={:.2}ms max={:.2}ms",
        canvas.size.cx,
        canvas.size.cy,
        dpi,
        canvas.metrics.visible_row_count(),
        first,
        avg,
        steady_avg,
        min,
        max
    );
    Ok(())
}
