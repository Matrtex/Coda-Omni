// 主窗口布局与输入共用有效 DPI，原生系统窗口和桌面歌词保持各自显示器的 DPI。
use std::cell::Cell;

pub const OPTIONS: [(u16, &str); 10] = [
    (0, "自动跟随系统"),
    (75, "75%"),
    (85, "85%"),
    (90, "90%"),
    (100, "100%"),
    (110, "110%"),
    (125, "125%"),
    (150, "150%"),
    (175, "175%"),
    (200, "200%"),
];

pub const MIN_W: u32 = 920;
pub const MIN_H: u32 = 520;

thread_local! {
    static CURRENT: Cell<u32> = const { Cell::new(96) };
}

pub fn current() -> u32 {
    CURRENT.get()
}

pub fn normalize(percent: u16) -> u16 {
    OPTIONS
        .iter()
        .find(|entry| entry.0 == percent)
        .map_or(0, |entry| entry.0)
}

pub fn requested(system: u32, percent: u16) -> u32 {
    match normalize(percent) {
        0 => system.max(96),
        pct => (96 * pct as u32 + 50) / 100,
    }
}

pub fn fit(w: u32, h: u32, desired: u32, shadow: bool) -> u32 {
    // 尺寸不足时仅限制本帧的有效值。两侧阴影按物理像素取整后仍须留够布局空间。
    let margin = if shadow {
        crate::window_rect::SHADOW_MARGIN as u32
    } else {
        0
    };
    let limit = |px: u32, min: u32| px.saturating_mul(96) / (min + margin * 2);
    let dpi = desired.min(limit(w, MIN_W)).min(limit(h, MIN_H)).max(1);
    let padding = 2 * ((dpi * margin + 48) / 96);
    if (w.saturating_sub(padding) * 96 < MIN_W * dpi
        || h.saturating_sub(padding) * 96 < MIN_H * dpi)
        && dpi > 1
    {
        dpi - 1
    } else {
        dpi
    }
}

pub fn sync(w: u32, h: u32, system: u32, percent: u16, shadow: bool) {
    if w > 0 && h > 0 {
        CURRENT.set(fit(w, h, requested(system, percent), shadow));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::Model,
        shell::{Cmd, Prefs},
        stage::layout::StageLayout,
        window_rect::FrameLayout,
    };

    #[test]
    fn all_scales_reflow_within_work_area_and_keep_stage_controls_visible() {
        for (w, h) in [
            (1280, 672),
            (1366, 728),
            (1920, 1040),
            (2560, 1392),
            (3840, 2064),
        ] {
            for system in [96, 120, 144, 168, 192] {
                for (pct, _) in OPTIONS {
                    let desired = requested(system, pct);
                    for zoomed in [false, true] {
                        let dpi = fit(w, h, desired, !zoomed);
                        assert!(dpi <= desired);
                        let f = FrameLayout::new(w, h, dpi, true, zoomed);
                        let (width, height) = (f.content_w_dip, f.content_h_dip);
                        assert!(width >= MIN_W as f32 - 0.01 && height >= MIN_H as f32 - 0.01);
                        let stage = StageLayout::compute(width, height);
                        assert!(stage.cover.right < stage.viewport.left);
                        assert!(stage.top + 54. <= stage.bottom_top);
                        for r in [
                            stage.cover,
                            stage.progress_bar,
                            stage.volume_trigger,
                            stage.tools_trigger,
                            stage.viewport,
                            stage.volume_droplet(width, height),
                            stage.tools_droplet(width, height),
                            StageLayout::quality_popover(width, height, 12),
                            crate::panel::input_pill(width, height),
                            crate::widgets::bar_rect(width, height),
                        ] {
                            assert!(
                                r.left >= 0.
                                    && r.top >= 0.
                                    && r.right <= width
                                    && r.bottom <= height,
                                "{w}x{h} @ {system} / {pct}% {r:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn auto_tracks_monitor_and_manual_scale_recovers_after_small_screen() {
        for (pct, _) in OPTIONS {
            for system in [96, 120, 192, 144, 96] {
                let dpi = requested(system, pct);
                if pct == 0 {
                    assert_eq!(dpi, system);
                } else {
                    assert_eq!((dpi * 100 + 48) / 96, pct as u32);
                }
                assert_eq!(fit(3840, 2064, dpi, true), dpi);
            }
        }
        assert!(fit(1280, 680, 192, true) < 192);
        assert_eq!(fit(1920, 1040, 192, false), 192);
    }

    #[test]
    fn commands_round_trip_and_unknown_scales_keep_other_preferences() {
        let mut m = Model::new();
        assert_eq!(m.shell.prefs.ui_scale, 0);
        for (pct, _) in OPTIONS.into_iter().rev() {
            m.command(Cmd::UiScale(pct));
            let saved = serde_json::to_string(&m.shell.prefs).unwrap();
            let prefs: Prefs = serde_json::from_str(&saved).unwrap();
            assert_eq!(prefs.ui_scale, pct);
        }
        for json in [
            r#"{"compact":true}"#,
            r#"{"compact":true,"ui_scale":88}"#,
            r#"{"compact":true,"ui_scale":"oops"}"#,
        ] {
            let prefs: Prefs = serde_json::from_str(json).unwrap();
            assert_eq!(prefs.ui_scale, 0);
            assert!(prefs.compact);
        }
    }
}
