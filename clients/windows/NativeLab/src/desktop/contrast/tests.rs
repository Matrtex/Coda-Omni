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

        // 深色、中灰以及带高光杂色的深色窗口（如专辑封面旁）一律保持亮字体系，绝不误切黑字。
        for surface in [
            Surface {
                mean: 0.08,
                spread: 0.02,
            },
            Surface {
                mean: 0.14,
                spread: 0.36,
            },
            Surface {
                mean: 0.45,
                spread: 0.04,
            },
            Surface {
                mean: 0.65,
                spread: 0.32,
            },
            Surface {
                mean: 0.80,
                spread: 0.30,
            },
        ] {
            let expected = LIGHT.with_shadow_boost(spread_to_shadow_boost(surface.spread));
            assert_eq!(surface.ink(0., light, LIGHT), expected);
            assert_eq!(surface.ink(0., light, DARK), expected);
            assert!(expected.is_on_dark_bg());
        }

        // 亮底迟滞区间（0.62..0.72）：维持上一次状态，避免临界亮度反复闪烁。
        for mean in [0.64, 0.67, 0.70] {
            let band = Surface { mean, spread: 0.05 };
            assert_eq!(band.ink(0., light, DARK), DARK);
            assert_eq!(band.ink(0., light, LIGHT), LIGHT);
        }
        // 跌破 0.62 退回亮字预设，超过 0.72 且均匀才进入柔和深炭灰。
        assert_eq!(
            Surface {
                mean: 0.58,
                spread: 0.04
            }
            .ink(0., light, DARK),
            LIGHT
        );
        assert_eq!(
            Surface {
                mean: 0.76,
                spread: 0.10
            }
            .ink(0., light, LIGHT),
            DARK
        );
    }
}

#[test]
fn color_presets_and_spread_adaptive_shadow_preserve_bright_threshold() {
    use crate::{model::Model, shell::DesktopLyricsPreset};

    let warm = Ink::for_theme(Tones::EMBER, false);
    assert_eq!(
        (
            warm.sung,
            warm.glow,
            warm.tip,
            warm.pending,
            warm.sub,
            warm.inactive
        ),
        (0xffffe48f, 0xfffff7d6, 0xffffb84d, 0xfff7f9fc, 0xffffebb8, 0xffeef2f8)
    );
    assert!((warm.pending_opacity() - 0.92).abs() < 0.01);
    assert!((warm.sub_opacity() - 0.95).abs() < 0.01);

    assert_eq!(Ink::default(), LIGHT);
    assert_eq!(LIGHT.sung, 0xffffffff);
    assert_eq!(DARK.sung, 0xff1c1c1c);
    for ink in [LIGHT, DARK] {
        for rgb in [
            ink.sung,
            ink.pending,
            ink.sub,
            ink.tip,
            ink.glow,
            ink.inactive,
        ] {
            assert_eq!(rgb as u8, (rgb >> 8) as u8);
            assert_eq!(rgb as u8, (rgb >> 16) as u8);
        }
        assert_ne!(ink.pending, ink.sung);
    }

    assert_eq!(spread_to_shadow_boost(0.02), 0);
    assert_eq!(spread_to_shadow_boost(0.06), 0);
    let mid_boost = spread_to_shadow_boost(0.18);
    let high_boost = spread_to_shadow_boost(0.32);
    assert!(mid_boost > 0 && mid_boost < high_boost && high_boost == 255);

    let clean = Surface {
        mean: 0.20,
        spread: 0.03,
    };
    let cluttered = Surface {
        mean: 0.38,
        spread: 0.30,
    };
    let uniform_bright = Surface {
        mean: 0.84,
        spread: 0.05,
    };
    let m = Model::new();
    for choice in DesktopLyricsPreset::ALL {
        let preset = choice.tones(&m);
        let on_clean = clean.ink_for_preset(0.0, false, preset, Ink::for_theme(preset, false));
        let on_clutter = cluttered.ink_for_preset(0.0, false, preset, on_clean);
        let on_bright = uniform_bright.ink_for_preset(0.0, false, preset, on_clutter);
        assert_eq!(on_clean.sung, Ink::for_theme(preset, false).sung);
        assert_eq!(on_clean.shadow_boost, 0);
        assert_eq!(on_clutter.sung, Ink::for_theme(preset, false).sung);
        assert_eq!(on_clutter.shadow_boost, 255);
        assert_eq!(on_bright.sung, 0xff000000 | preset.low);
        assert!(!on_bright.is_on_dark_bg());
        assert!(crate::poster::color_math::compute_contrast_ratio(on_bright.sung, 0xffffff) > 7.);
        assert!(crate::poster::color_math::compute_contrast_ratio(on_clean.sung, 0x282828) > 6.);
    }
}

#[test]
fn shadow_boost_hysteresis_prevents_boundary_oscillation_and_guards_non_finite() {
    // 非有限值安全回落 0。
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(spread_to_shadow_boost(bad), 0);
        assert_eq!(spread_to_shadow_boost_hysteresis(bad, Some(128)), 0);
    }

    // 第 3 档中心 spread=0.15 -> boost=96，上边界 0.165，迟滞 ±0.01 -> 上跳阈值 0.175、回退阈值 0.155。
    let step3 = spread_to_shadow_boost(0.15);
    assert_eq!(step3, 96);
    assert_eq!(spread_to_shadow_boost_hysteresis(0.173, Some(step3)), step3);
    let step4 = spread_to_shadow_boost_hysteresis(0.177, Some(step3));
    assert_eq!(step4, 128);
    // 升至第 4 档后，在原边界 0.165 附近回摆至 0.157 不得回弹到第 3 档。
    assert_eq!(spread_to_shadow_boost_hysteresis(0.157, Some(step4)), step4);
    assert_eq!(spread_to_shadow_boost_hysteresis(0.153, Some(step4)), step3);

    // 端到端通过 Surface::ink_for_preset 验证 1Hz 临界防抖。
    let base = Surface {
        mean: 0.25,
        spread: 0.15,
    }
    .ink_for_preset(0.0, false, Tones::EMBER, WARM_GOLD);
    assert_eq!(base.shadow_boost, step3);
    let jitter_up = Surface {
        mean: 0.25,
        spread: 0.173,
    }
    .ink_for_preset(0.0, false, Tones::EMBER, base);
    assert_eq!(jitter_up.shadow_boost, step3);
    let crossed = Surface {
        mean: 0.25,
        spread: 0.178,
    }
    .ink_for_preset(0.0, false, Tones::EMBER, jitter_up);
    assert_eq!(crossed.shadow_boost, step4);
    let jitter_down = Surface {
        mean: 0.25,
        spread: 0.158,
    }
    .ink_for_preset(0.0, false, Tones::EMBER, crossed);
    assert_eq!(jitter_down.shadow_boost, step4);
}

#[test]
fn mixed_lyrics_preserve_the_full_palette_for_each_background() {
    let pair = [Tones::SILVER, Tones::EMBER];
    let dark = Surface {
        mean: 0.1,
        spread: 0.,
    };
    let bright = Surface {
        mean: 0.95,
        spread: 0.,
    };
    let left = dark.ink_for_pair(0., false, pair, LIGHT);
    let right = bright.ink_for_pair(0., false, pair, left);
    assert_eq!(left, Ink::for_theme(pair[0], false));
    assert_eq!(right, Ink::for_theme(pair[1], true));
}
