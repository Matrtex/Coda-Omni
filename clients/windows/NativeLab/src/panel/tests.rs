// 核对音量胶囊位置、听歌笔记及音质选项与命令的映射。
use super::*;
use crate::online::QualityOption;

#[test]
fn volume_pill_aligns_inside_right_edge_of_floating_bar() {
    let bar = rect(400., 772., 644., 52.);
    let collapsed = volume_pill_rect(Some(bar), 1300., 840., 0.);
    let expanded = volume_pill_rect(Some(bar), 1300., 840., 1.);
    assert_eq!(expanded.right, bar.right - 12.);
    assert_eq!(expanded.right - expanded.left, 156.);
    assert_eq!(expanded.bottom - expanded.top, 36.);
    assert_eq!((expanded.top + expanded.bottom) * 0.5, 798.);
    assert!(collapsed.right == expanded.right && collapsed.left > expanded.left);
}

#[test]
fn quality_rows_map_selectable_ids_and_dim_unavailable_options() {
    let mut m = Model::new();
    m.online.current_quality_id = "lossless".into();
    m.online.qualities = vec!["standard".into(), "lossless".into()];
    m.online.quality_options = vec![
        QualityOption {
            id: "hires".into(),
            label: "Hi-Res".into(),
            available: false,
            selectable: false,
            reason: "需会员".into(),
            ..Default::default()
        },
        QualityOption {
            id: "lossless".into(),
            label: "无损 FLAC".into(),
            badge: "FLAC".into(),
            available: true,
            selectable: true,
            ..Default::default()
        },
        QualityOption {
            id: "standard".into(),
            label: "标准".into(),
            detail: "128k".into(),
            available: true,
            selectable: true,
            ..Default::default()
        },
    ];
    let rows = build_quality_rows(&m);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].cmd_index, None);
    assert_eq!(rows[0].right, "需会员");
    assert!(!rows[0].selected);
    assert_eq!(rows[1].cmd_index, Some(1));
    assert!(rows[1].selected);
    assert_eq!(rows[1].right, "FLAC");
    assert_eq!(rows[2].cmd_index, Some(0));
    assert_eq!(rows[2].right, "128k");
}
#[test]
fn note_is_local_and_cannot_move_to_a_new_track() {
    let mut m = Model::fixture();
    let current = m.index();
    m.submit(Edit::Note(current), "第一句");
    m.submit(Edit::Note(current + 1), "不应显示");
    assert_eq!(m.online.local_notes.len(), 1);
    assert!(m.online.comments.is_empty());
    m.online.cancel_playback();
    assert!(m.online.local_notes.is_empty());
}

#[test]
fn overlay_panel_keeps_floating_drawer_off_stage_and_skips_stage_inline_modes() {
    let mut m = Model::fixture();
    // 浮动播放条在非舞台打开队列：仍作为独立浮层抽屉展示。
    m.show_panel(Panel::Queue);
    assert_eq!(overlay_panel(&m), Some(Panel::Queue));

    // 主舞台打开后，评论/队列交由舞台右栏内联，不再以浮层抽屉绘制；音质与定时仍走浮层。
    m.click(Action::Stage);
    m.tick(0.5);
    m.show_panel(Panel::Comments);
    assert_eq!(overlay_panel(&m), None);
    m.show_panel(Panel::Queue);
    assert_eq!(overlay_panel(&m), None);
    m.show_panel(Panel::Quality);
    assert_eq!(overlay_panel(&m), Some(Panel::Quality));
    m.show_panel(Panel::Sleep);
    assert_eq!(overlay_panel(&m), Some(Panel::Sleep));
}

#[test]
fn centered_popover_animates_scale_and_glide_into_rest_rect() {
    let entering = centered_popover_rect(1300., 840., 300., 200., 0.);
    let settled = centered_popover_rect(1300., 840., 300., 200., 1.);
    assert!((settled.left - 500.).abs() < 1e-3);
    assert!((settled.top - 320.).abs() < 1e-3);
    assert!((settled.right - settled.left - 300.).abs() < 1e-3);
    assert!((entering.right - entering.left) < (settled.right - settled.left));
    assert!(entering.top > settled.top);
}
