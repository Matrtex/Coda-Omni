// 校验快速切窗取样频率、反向渐变、亮底迟滞防抖、暗/混杂底永不误判黑字白边与减少动画。
use super::*;

#[test]
fn rapid_switches_coalesce_retarget_and_stop() {
    let start = Instant::now();
    let mut schedule = Schedule::default();
    let mut fade = Fade::default();
    let mut samples = Vec::new();
    let mut goal = [LIGHT; 2];
    let mut finished = 0;
    let mut updates = 0;
    for ms in (0..=960).step_by(8) {
        let now = start + Duration::from_millis(ms);
        let event = ms <= 384 && ms % 32 == 0;
        if schedule.due(now, event) {
            samples.push(ms);
            goal = if (ms.min(384) / 32) % 2 == 0 {
                [DARK; 2]
            } else {
                [LIGHT; 2]
            };
        }
        let shown = fade.shown;
        let reversing = goal != fade.target;
        let moving = fade.step(now, goal, true);
        if reversing {
            assert_eq!(fade.shown, shown);
            assert!(moving);
        }
        if shown != fade.shown {
            updates += 1;
            finished = ms;
        }
        if ms >= 528 {
            assert!(!moving);
            assert_eq!(fade.shown, [DARK; 2]);
        }
    }
    assert_eq!(samples, [0, 96, 192, 288, 384, 528]);
    assert_eq!(finished, 528);
    eprintln!(
        "13 events, samples={samples:?}, last change={finished} ms, changed frames={updates}"
    );
    assert!(schedule.due(start + Duration::from_millis(1528), false));
}

#[test]
fn trailing_read_gets_latest_even_after_a_short_burst() {
    let mut schedule = Schedule::default();
    let t = Instant::now();
    for ms in [0, 20, 65, 96, 208, 209, 240] {
        assert_eq!(
            schedule.due(t + Duration::from_millis(ms), ms <= 65),
            matches!(ms, 0 | 96 | 209)
        );
    }
}

#[test]
fn hysteresis_plate_and_reduced_motion() {
    let mut fade = Fade::default();
    let now = Instant::now();
    assert!(!fade.step(now, [DARK; 2], false));
    assert_eq!(fade.shown, [DARK; 2]);
    assert!(LIGHT.is_on_dark_bg() && !DARK.is_on_dark_bg());
    for light in [false, true] {
        // 真正的均匀纯白/亮色背景切换柔和深炭灰，悬停在暗色玻璃底板上时立即切回纯净白字。
        let white = Surface {
            mean: 1.,
            spread: 0.,
        };
        assert_eq!(white.ink(0., light, LIGHT), DARK);
        assert_eq!(white.ink(1., light, DARK), LIGHT);

        // 深色、中灰以及带高光杂色的深色窗口（如专辑封面旁）一律保持纯净白字，绝不误切黑字。
        for surface in [
            Surface { mean: 0.08, spread: 0.02 },
            Surface { mean: 0.14, spread: 0.36 },
            Surface { mean: 0.45, spread: 0.04 },
            Surface { mean: 0.65, spread: 0.32 },
            Surface { mean: 0.80, spread: 0.30 },
        ] {
            assert_eq!(surface.ink(0., light, LIGHT), LIGHT);
            assert_eq!(surface.ink(0., light, DARK), LIGHT);
        }

        // 亮底迟滞区间（0.62..0.72）：维持上一次状态，避免临界亮度反复闪烁。
        for mean in [0.64, 0.67, 0.70] {
            let band = Surface { mean, spread: 0.05 };
            assert_eq!(band.ink(0., light, DARK), DARK);
            assert_eq!(band.ink(0., light, LIGHT), LIGHT);
        }
        // 跌破 0.62 退回纯白，超过 0.72 且均匀才进入柔和深炭灰。
        assert_eq!(Surface { mean: 0.58, spread: 0.04 }.ink(0., light, DARK), LIGHT);
        assert_eq!(Surface { mean: 0.76, spread: 0.10 }.ink(0., light, LIGHT), DARK);
    }
}
