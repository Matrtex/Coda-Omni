// 设置页布局节奏、可见裁剪、节能玻璃与动画帧率偏好持久化单元测试。
use super::*;
use crate::{gpu::AnimationFps, proxy::proxy_card_layout};

#[test]
fn settings_sections_match_index_rhythm() {
    let top = 92. + SECTION_HEAD_H;
    assert_eq!(stacked_card_height(4), 192.);
    for i in 0..3 {
        assert_eq!(stacked_divider_y(top, i), top + (i + 1) as f32 * 48.);
        assert!(stacked_row_y(top, i) + ROW_H < stacked_divider_y(top, i));
    }
    let proxy = proxy_card_layout(top + 192. + SECTION_GAP, 928., true, false, 0);
    assert!(proxy.next_top > proxy.card_top);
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
    assert_eq!(
        crate::shell::DesktopLyricsPreset::ALL.map(|p| p.label()),
        [
            "极简灰白",
            "晨曦暖金",
            "珊瑚樱粉",
            "森林翡翠",
            "海洋冰蓝",
            "丁香紫霞",
            "跟随封面",
        ]
    );

    let samples = [
        update_status_text("", "0.1.20"),
        update_status_text("已是最新版本", "0.1.20"),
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
