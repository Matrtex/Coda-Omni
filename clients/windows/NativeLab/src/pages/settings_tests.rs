// 设置页布局节奏、可见裁剪、节能玻璃与动画帧率偏好持久化单元测试。
use super::*;
use crate::{gpu::AnimationFps, proxy::proxy_card_layout};

#[test]
fn settings_sections_match_wpf_vertical_rhythm() {
    let general_card_top = 142. + SECTION_HEAD_H;
    let general_card_h = stacked_card_height(4);
    assert_eq!((general_card_top, general_card_h), (178., 268.));
    assert_eq!(stacked_divider_y(general_card_top, 0), 246.);
    assert_eq!(stacked_divider_y(general_card_top, 1), 312.);
    assert_eq!(stacked_divider_y(general_card_top, 2), 378.);

    let proxy_top = general_card_top + general_card_h + SECTION_GAP;
    assert_eq!(proxy_top, 468.);
    let proxy = proxy_card_layout(proxy_top, 928., true, false, 0);
    assert_eq!((proxy.card_top, proxy.next_top), (504., 723.));
    assert_eq!(proxy.next_top + SECTION_HEAD_H, 759.);
}

#[test]
fn settings_copy_avoids_legacy_hot_terms_and_covers_all_modes() {
    assert!(close_behavior_desc(false, false).contains("每次关闭时询问"));
    assert!(close_behavior_desc(true, false).contains("系统托盘"));
    assert!(close_behavior_desc(false, true).contains("停止播放"));
    assert!(animation_fps_desc(AnimationFps::Fps60).contains("60 Hz"));
    assert!(animation_fps_desc(AnimationFps::Fps120).contains("120 Hz"));
    assert!(animation_fps_desc(AnimationFps::Native).contains("240 Hz"));
    assert!(desktop_style_desc(crate::shell::DesktopLyricsStyle::Classic).contains("居中"));
    assert!(desktop_style_desc(crate::shell::DesktopLyricsStyle::LeftFisheye).contains("圆柱透视"));
    assert!(desktop_preset_desc(crate::shell::DesktopLyricsPreset::WarmGold).contains("暖金"));
    assert!(desktop_preset_desc(crate::shell::DesktopLyricsPreset::PureMoon).contains("纯白"));
    assert!(desktop_preset_desc(crate::shell::DesktopLyricsPreset::ClearCyan).contains("青金"));

    let samples = [
        update_status_text("", "0.1.19"),
        update_status_text("已是最新版本", "0.1.19"),
        update_notes_text("").to_owned(),
        runtime_channel_text(false).to_owned(),
        runtime_channel_text(true).to_owned(),
    ];
    let banned = [concat!("热", "更新"), concat!("热", "刷新")];
    for text in samples {
        for word in banned {
            assert!(!text.contains(word), "包含禁用词: {text}");
        }
    }
}

#[test]
fn viewport_culling_skips_offscreen_elements() {
    assert!(!visible_in_viewport(-40., 0., 840.));
    assert!(!visible_in_viewport(840., 880., 840.));
    assert!(visible_in_viewport(-10., 20., 840.));
    assert!(visible_in_viewport(820., 860., 840.));
    assert!(visible_in_viewport(178., 446., 840.));
}

#[test]
fn eco_glass_and_animation_fps_preferences_default_and_persist() {
    let mut m = Model::new();
    assert!(!m.shell.prefs.eco_glass);
    assert_eq!(m.shell.prefs.animation_fps, AnimationFps::Fps120);
    m.command(Cmd::Preferences(4));
    m.command(Cmd::AnimationFps(AnimationFps::Native));
    assert!(m.shell.prefs.eco_glass);
    assert_eq!(m.shell.prefs.animation_fps, AnimationFps::Native);
    let json = serde_json::to_string(&m.shell.prefs).unwrap();
    let parsed: crate::shell::Prefs = serde_json::from_str(&json).unwrap();
    assert!(parsed.eco_glass);
    assert_eq!(parsed.animation_fps, AnimationFps::Native);
    // 旧版配置缺少 eco_glass 与 animation_fps 字段时分别安全回退 false 与 120 Hz。
    let legacy: crate::shell::Prefs = serde_json::from_str("{}").unwrap();
    assert!(!legacy.eco_glass);
    assert_eq!(legacy.animation_fps, AnimationFps::Fps120);
}
