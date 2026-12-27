// 校验快速切窗取样频率、反向渐变、临界亮度抖动与减少动画。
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
    for light in [false, true] {
        let white = Surface {
            mean: 1.,
            spread: 0.,
        };
        assert_eq!(white.ink(0., light, LIGHT), DARK);
        assert_eq!(white.ink(1., light, DARK), WHITE);
        for (center, below, above) in [
            (0.31, LIGHT, WHITE),
            (0.465, WHITE, BLACK),
            (0.62, BLACK, DARK),
        ] {
            for d in [-0.015, 0.01, -0.01, 0.015] {
                let gray = Surface {
                    mean: center + d,
                    spread: 0.,
                };
                assert_eq!(gray.ink(0., light, above), above);
                assert_eq!(gray.ink(0., light, below), below);
            }
        }
    }
}
