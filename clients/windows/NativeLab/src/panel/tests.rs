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

#[test]
fn track_context_menu_anchors_at_cursor_clamps_to_bounds_and_stays_compact() {
    let mut m = Model::fixture();
    let entries = track_menu_entries(&m, 0);
    let (mw, mh) = track_menu_dimensions(&entries);
    // 紧凑菜单尺寸：宽度 184，7 项 + 2 细分隔线 + 上下 6px 边距 = 254px（远小于旧居中弹窗 293×420）。
    assert_eq!(mw, 184.);
    assert_eq!(mh, 254.);

    // 常规位置直接锚定在鼠标右下方，不居中。
    let normal = track_menu_rect(1300., 840., Some((360., 220.)), mw, mh);
    assert_eq!((normal.left, normal.top), (360., 220.));
    assert_eq!((normal.right - normal.left, normal.bottom - normal.top), (mw, mh));

    // 靠右靠底右键时自动向左上方翻折并夹紧在窗口边界内，不裁切。
    let corner = track_menu_rect(1300., 840., Some((1260., 810.)), mw, mh);
    assert_eq!(corner.right, 1260.);
    assert_eq!(corner.bottom, 810.);
    assert!(corner.left >= 10. && corner.top >= 10.);
    assert!(corner.right <= 1290. && corner.bottom <= 830.);

    // 极小窗口仍安全夹紧在视口内。
    let tight = track_menu_rect(260., 280., Some((250., 270.)), mw, mh);
    assert!(tight.left >= 10. && tight.right <= 250.);
    assert!(tight.top >= 10. && tight.bottom <= 270.);

    // 歌单页面追加「从歌单移除」，高度精确增加一行 32px，且所有菜单图标均走统一矢量轮廓。
    m.page = Page::Playlist(0);
    let playlist_entries = track_menu_entries(&m, 0);
    let (_, pl_h) = track_menu_dimensions(&playlist_entries);
    assert_eq!(pl_h, mh + 32.);
    for item in playlist_entries.into_iter().flatten() {
        assert!(
            crate::glyphs::resolve(item.glyph).is_some(),
            "未映射菜单图标: {}",
            item.label
        );
    }
}

#[test]
fn track_context_menu_records_right_click_anchor_and_passes_through_outside_input() {
    let mut m = Model::fixture();
    m.shell.content_h = 2000.;
    let row0 = rect(300., 200., 400., 48.);
    let row1 = rect(300., 260., 400., 48.);
    m.register(row0, Action::Do(Cmd::Play(0)));
    m.register(row1, Action::Do(Cmd::Play(1)));
    crate::platform::menu(&mut m, 412., 224.);
    assert_eq!(m.shell.panel, Some(Panel::Track(0)));
    assert_eq!(m.shell.track_menu_anchor, Some((412., 224.)));
    m.shell.track_menu_rect = Some(rect(412., 224., 184., 254.));

    // 1. 外部左键点击另一首歌：同步关闭右键菜单并立即穿透触发目标歌曲，无需额外空点击。
    m.down(340., 280.);
    assert_eq!(m.shell.panel, None);
    assert_eq!(m.shell.track_menu_anchor, None);
    m.up(340., 280., false);
    assert_eq!(m.index(), 1);
    m.stage.set_open(false);

    // 2. 外部右键点击另一首歌：同步关闭旧菜单并立即在新光标处打开目标歌曲菜单。
    m.show_track_menu(0, Some((412., 224.)));
    m.shell.track_menu_rect = Some(rect(412., 224., 184., 254.));
    crate::platform::menu(&mut m, 340., 280.);
    assert_eq!(m.shell.panel, Some(Panel::Track(1)));
    assert_eq!(m.shell.track_menu_anchor, Some((340., 280.)));

    // 3. 滚轮滚动：同步关闭右键菜单并立即放行工作区滚动。
    m.shell.track_menu_rect = Some(rect(340., 280., 184., 254.));
    m.cursor = (600., 400.);
    m.wheel(1.0, 840.);
    assert_eq!(m.shell.panel, None);
    assert!(m.target > 0.);

    // 4. Esc 仍可正常关闭菜单；模态面板（如 Queue）滚轮仍被自身拦截不穿透。
    m.show_track_menu(0, Some((500., 300.)));
    m.tick(0.3);
    m.escape();
    assert!(m.shell.leaving);
    m.tick(0.4);
    assert_eq!(m.shell.panel, None);

    let before = m.target;
    m.show_panel(Panel::Queue);
    m.shell.panel_limit = 300.;
    m.wheel(1.0, 840.);
    assert_eq!(m.shell.panel, Some(Panel::Queue));
    assert_eq!(m.target, before);
    assert!(m.shell.scroll_to > 0.);
}
