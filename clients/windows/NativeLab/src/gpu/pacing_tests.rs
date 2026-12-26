// 帧节拍器与动画帧率档位（60 Hz / 120 Hz / 跟随屏幕原生）单元测试。
use super::*;

#[test]
fn pacing_wait_keeps_all_input_and_excludes_timers() {
    use windows::Win32::UI::WindowsAndMessaging::{QS_INPUT, QS_SENDMESSAGE};
    let required = QS_INPUT.0 | QS_SENDMESSAGE.0;
    assert_eq!(PACING_WAKE_MASK.0 & required, required);
    assert_eq!(PACING_WAKE_MASK.0 & QS_TIMER.0, 0);
}

#[test]
fn unfocused_pacer_keeps_deadlines_during_frequent_mouse_wakes() {
    let mut pacer = FramePacer::new();
    pacer.set_foreground(false);
    let start = Instant::now();
    let mut frames = 0;
    // 模拟每毫秒提前唤醒一次。失焦窗口应继续按原来的 30 Hz 截止时间放行。
    for ms in 0..1000 {
        let now = start + Duration::from_millis(ms);
        if pacer.pending_wait(now).is_none() {
            frames += 1;
            pacer.record_frame_tiered(now, now, true, WaitOutcome::Skipped, false);
        }
    }
    assert_eq!(frames, 30);
}

/// 无需音频、显卡或真实输入，单独验证失焦动画的等待策略能否被系统识别为响应中。
#[test]
#[ignore = "需要交互式 Windows 桌面，连续采样 8 秒，结果受系统挂起阈值影响"]
fn quiet_animation_window_stays_responsive() {
    use windows::{
        core::w,
        Win32::{
            Foundation::{HWND, LPARAM, WPARAM},
            UI::WindowsAndMessaging::*,
        },
    };

    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("STATIC"),
            w!("Coda.FramePacingTest"),
            WS_POPUP,
            0,
            0,
            32,
            32,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        // 只在开始时投递一次，后续探测不能用 SendMessage，以免改变系统判定。
        PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0)).unwrap();
        let raw = hwnd.0 as isize;
        let observer = std::thread::spawn(move || {
            let mut hung = 0;
            for _ in 0..80 {
                std::thread::sleep(Duration::from_millis(100));
                hung += u32::from(IsHungAppWindow(HWND(raw as _)).as_bool());
            }
            hung
        });
        let mut msg = MSG::default();
        let mut rounds = 0;
        let mut messages = 0;
        while !observer.is_finished() {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                messages += 1;
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            rounds += 1;
            wait_pacing(UNFOCUSED_PERIOD);
        }
        DestroyWindow(hwnd).unwrap();
        let hung = observer.join().unwrap();
        eprintln!("rounds={rounds} messages={messages} hung={hung}/80");
        assert_eq!(hung, 0);
    }
}

#[test]
fn pace_frame_returns_immediately_when_budget_elapsed() {
    let past = Instant::now() - Duration::from_millis(32);
    assert_eq!(frame_remaining_ms(past, 16), 0);
    let start = Instant::now();
    pace_frame(past, 16);
    assert!(start.elapsed() < Duration::from_millis(10));
}

#[test]
fn frame_remaining_ms_reports_positive_budget_before_deadline() {
    let now = Instant::now();
    let rem = frame_remaining_ms(now, 16);
    assert!((1..=16).contains(&rem));
}

#[test]
fn healthy_239hz_vsync_never_adds_extra_sleep() {
    let mut pacer = FramePacer::new();
    let t0 = Instant::now();
    for i in 0..8u64 {
        let start = t0 + Duration::from_micros(i * 4_184);
        let end = start + Duration::from_micros(4_184);
        let wait = pacer.record_frame(
            start,
            end,
            true,
            WaitOutcome::Signaled(Duration::from_micros(3_100)),
        );
        assert_eq!(wait, None);
        assert_eq!(pacer.pending_wait(end), None);
    }
}

#[test]
fn fast_600us_frame_does_not_stall_past_239hz_budget() {
    let mut pacer = FramePacer::new();
    let t0 = Instant::now();
    let f1_start = t0 + Duration::from_millis(50);
    let f1_end = f1_start + Duration::from_micros(600);
    assert_eq!(
        pacer.record_frame(
            f1_start,
            f1_end,
            true,
            WaitOutcome::Signaled(Duration::from_micros(10)),
        ),
        None
    );

    let slow_start = f1_end;
    let slow_end = slow_start + Duration::from_millis(8);
    assert_eq!(
        pacer.record_frame(
            slow_start,
            slow_end,
            true,
            WaitOutcome::Signaled(Duration::from_micros(50)),
        ),
        None
    );
    let fast_start = slow_end;
    let fast_end = fast_start + Duration::from_micros(600);
    assert_eq!(
        pacer.record_frame(
            fast_start,
            fast_end,
            true,
            WaitOutcome::Signaled(Duration::from_micros(10)),
        ),
        None
    );

    let vsync_start = fast_end;
    let vsync_end = vsync_start + Duration::from_micros(4_180);
    assert_eq!(
        pacer.record_frame(
            vsync_start,
            vsync_end,
            true,
            WaitOutcome::Signaled(Duration::from_micros(3_400)),
        ),
        None
    );
}

#[test]
fn unthrottled_850us_spin_engages_absolute_deadline_and_resists_early_wake() {
    let mut pacer = FramePacer::new();
    let mut cursor = Instant::now();
    let frame_cost = Duration::from_micros(850);

    for _ in 0..2 {
        let start = cursor;
        cursor += frame_cost;
        assert_eq!(
            pacer.record_frame(
                start,
                cursor,
                true,
                WaitOutcome::Signaled(Duration::from_micros(10)),
            ),
            None
        );
    }

    let start3 = cursor;
    cursor += frame_cost;
    let wait3 = pacer
        .record_frame(
            start3,
            cursor,
            true,
            WaitOutcome::Signaled(Duration::from_micros(10)),
        )
        .expect("连续 0.85ms 无背压呈帧必须触发兜底等待");
    assert_eq!(wait3, DEFAULT_FALLBACK_PERIOD - frame_cost);

    let early_wake = cursor + Duration::from_millis(1);
    assert_eq!(
        pacer.pending_wait(early_wake),
        Some(wait3 - Duration::from_millis(1))
    );

    let start4 = cursor + wait3;
    assert_eq!(pacer.pending_wait(start4), None);
    let end4 = start4 + frame_cost;
    let wait4 = pacer
        .record_frame(
            start4,
            end4,
            true,
            WaitOutcome::Signaled(Duration::from_micros(10)),
        )
        .expect("持续无背压应保持绝对截止节流");
    assert_eq!(wait4, DEFAULT_FALLBACK_PERIOD - frame_cost);
}

#[test]
fn failed_handle_caps_unthrottled_frames_without_penalizing_blocking_present() {
    let mut pacer = FramePacer::new();
    let t0 = Instant::now();
    let end1 = t0 + Duration::from_micros(850);
    assert_eq!(
        pacer.record_frame(t0, end1, true, WaitOutcome::InvalidHandle),
        Some(DEFAULT_FALLBACK_PERIOD - Duration::from_micros(850))
    );

    let start2 = t0 + Duration::from_millis(20);
    let end2 = start2 + Duration::from_micros(4_184);
    assert_eq!(
        pacer.record_frame(start2, end2, true, WaitOutcome::Failed),
        None
    );
}

#[test]
fn wait_frame_reports_invalid_handle() {
    assert_eq!(
        wait_frame(&WaitableHandle::default(), 5),
        WaitOutcome::InvalidHandle
    );
}

#[test]
fn background_micro_animation_paces_at_60hz_and_promotes_immediately_on_interaction() {
    let mut pacer = FramePacer::new();
    let t0 = Instant::now();
    let end = t0 + Duration::from_micros(600);
    let wait = pacer
        .record_frame_tiered(
            t0,
            end,
            true,
            WaitOutcome::Signaled(Duration::from_micros(300)),
            false,
        )
        .expect("纯背景微动效应锁定 60 Hz 节拍");
    assert_eq!(wait, LOW_RATE_PERIOD - Duration::from_micros(600));
    assert!(pacer.pending_wait(end + Duration::from_millis(2)).is_some());

    pacer.promote_high_refresh();
    assert_eq!(pacer.pending_wait(end + Duration::from_millis(2)), None);
    let hi_start = end + Duration::from_millis(2);
    let hi_end = hi_start + Duration::from_micros(4_184);
    assert_eq!(
        pacer.record_frame_tiered(
            hi_start,
            hi_end,
            true,
            WaitOutcome::Signaled(Duration::from_micros(3_200)),
            true,
        ),
        None
    );
}

#[test]
fn high_refresh_display_caps_active_animations_at_120hz_while_keeping_60_120_144_native() {
    assert_eq!(active_sync_interval(60), 1);
    assert_eq!(active_sync_interval(120), 1);
    assert_eq!(active_sync_interval(144), 1);
    assert_eq!(active_sync_interval(239), 2);
    assert_eq!(active_sync_interval(240), 2);
    assert_eq!(active_sync_interval(360), 3);
    assert_eq!(active_ceiling_period(144), None);

    let mut pacer = FramePacer::new();
    assert_eq!(pacer.set_display_hz(239), 2);
    let t0 = Instant::now();
    assert_eq!(
        pacer.record_frame_tiered(
            t0,
            t0 + Duration::from_micros(8_368),
            true,
            WaitOutcome::Signaled(Duration::from_micros(7_800)),
            true,
        ),
        None
    );
    let t1 = t0 + Duration::from_millis(20);
    let wait = pacer
        .record_frame_tiered(
            t1,
            t1 + Duration::from_micros(4_184),
            true,
            WaitOutcome::Signaled(Duration::from_micros(3_500)),
            true,
        )
        .expect("239 Hz 单 VBlank 呈帧应补足至 ~120 Hz");
    assert!(wait >= Duration::from_micros(3_000) && wait <= Duration::from_micros(4_200));
}

#[test]
fn animation_fps_modes_switch_immediately_and_deserialize_tolerantly() {
    // 1. 60 Hz 省电模式：120/144/239 Hz 均分频并限顶约 60 Hz；60 Hz 走原生单 VBlank。
    assert_eq!(active_sync_interval_for(60, AnimationFps::Fps60), 1);
    assert_eq!(active_sync_interval_for(120, AnimationFps::Fps60), 2);
    assert_eq!(active_sync_interval_for(239, AnimationFps::Fps60), 4);
    assert!(
        active_ceiling_period_for(239, AnimationFps::Fps60).unwrap()
            >= Duration::from_micros(16_000)
    );

    // 2. 120 Hz 默认模式：165 Hz 及以下原生同步，180 Hz+ 限顶 ~120 Hz。
    assert_eq!(AnimationFps::default(), AnimationFps::Fps120);
    assert_eq!(active_sync_interval_for(165, AnimationFps::Fps120), 1);
    assert_eq!(active_sync_interval_for(239, AnimationFps::Fps120), 2);

    // 3. 跟随屏幕原生模式：239/240 Hz 保持 SyncInterval=1 且无额外限顶。
    assert_eq!(active_sync_interval_for(239, AnimationFps::Native), 1);
    assert_eq!(active_ceiling_period_for(239, AnimationFps::Native), None);

    // 4. 运行时即时切换：从 60 Hz 切到原生高刷立即清掉旧截止等待。
    let mut pacer = FramePacer::new();
    assert_eq!(pacer.set_pacing(239, AnimationFps::Fps60), 4);
    let t0 = Instant::now();
    assert!(pacer
        .record_frame_tiered(
            t0,
            t0 + Duration::from_micros(4_184),
            true,
            WaitOutcome::Signaled(Duration::from_micros(3_500)),
            true,
        )
        .is_some());
    assert_eq!(pacer.set_pacing(239, AnimationFps::Native), 1);
    assert_eq!(pacer.pending_wait(t0 + Duration::from_millis(5)), None);

    // 5. Serde 容错兼容：旧配置缺省与未知取值均平滑回退默认 120 Hz。
    let parsed_60: AnimationFps = serde_json::from_str("\"fps60\"").unwrap();
    let parsed_native: AnimationFps = serde_json::from_str("\"native\"").unwrap();
    let parsed_unknown: AnimationFps = serde_json::from_str("\"future_90hz\"").unwrap();
    assert_eq!(parsed_60, AnimationFps::Fps60);
    assert_eq!(parsed_native, AnimationFps::Native);
    assert_eq!(parsed_unknown, AnimationFps::Fps120);
}

#[test]
fn unfocused_window_throttles_stage_to_30hz_and_promotes_immediately_on_focus() {
    let mut pacer = FramePacer::new();
    pacer.set_pacing(239, AnimationFps::Fps120);
    pacer.set_foreground(false);
    let t0 = Instant::now();
    let end = t0 + Duration::from_millis(2);
    let wait = pacer
        .record_frame_tiered(
            t0,
            end,
            true,
            WaitOutcome::Signaled(Duration::from_millis(1)),
            true,
        )
        .expect("失焦态高刷动画应降频至 ~30 Hz 节拍");
    assert!(wait >= Duration::from_millis(30) && wait <= UNFOCUSED_PERIOD);
    assert!(pacer.pending_wait(end + Duration::from_millis(1)).is_some());

    // 重新获得前台焦点时立即解除低频等待，零延迟恢复高刷。
    pacer.set_foreground(true);
    assert_eq!(pacer.pending_wait(end + Duration::from_millis(1)), None);
}
