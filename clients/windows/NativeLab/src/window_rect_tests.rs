// 验证最大化工作区边界钳制、DPI 外框布局、标题栏返回键与舞台收起键命中测试。
use super::*;

#[test]
fn snap_hit_follows_actual_pill_and_leaves_grabber_draggable() {
    for dpi in [72, 82, 86, 96, 106, 120, 144, 168, 192] {
        for maximized in [false, true] {
            let layout = FrameLayout::new(1800, 1200, dpi, true, maximized);
            let w = layout.content_w_dip;
            let inset = layout.inset_dip;
            let slots = crate::sidebar::caption_slots(w, maximized, 1.0);
            let state = Caption {
                maximize: Some(slots.max),
                interactive: [None; 8],
                stage: true,
            };
            let hit = |x, y| control_hit(layout, (x + inset, y + inset), true, state);
            let mid = |r: crate::paint::Rect| ((r.left + r.right) * 0.5, (r.top + r.bottom) * 0.5);
            // 最小化、最大化、关闭三键四边与中心点在恢复/最大化双态下全部精确对齐。
            let (mx, my) = mid(slots.max);
            assert_eq!(hit(mx, my), HTMAXBUTTON);
            assert_eq!(hit(slots.max.left + 1., slots.max.top + 1.), HTMAXBUTTON);
            assert_eq!(hit(slots.max.right - 1., slots.max.bottom - 1.), HTMAXBUTTON);
            let (minx, miny) = mid(slots.min);
            assert_eq!(hit(minx, miny), HTCLIENT);
            let (cx, cy) = mid(slots.close);
            assert_eq!(hit(cx, cy), HTCLIENT);
            assert_eq!(hit(slots.close.right - 1., slots.close.top + 1.), HTCLIENT);
            if !maximized {
                assert_eq!(hit(mx, 4.), HTTOP);
            }
            assert_eq!(hit(w * 0.5, 16.), HTCLIENT);
            assert_eq!(hit(w * 0.25, 16.), HTCAPTION);
        }
    }
}

#[test]
fn compact_work_areas_keep_controls_above_taskbar() {
    for (x, y, width, height, dpi) in [
        (0, 0, 1366, 728, 96),
        (0, 0, 1920, 1020, 144),
        (-2560, -240, 2560, 1400, 120),
        (0, 0, 3840, 2100, 192),
    ] {
        let r = centered(
            RECT {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            },
            dpi,
        );
        assert!(r.left >= x && r.right <= x + width && r.top >= y && r.bottom <= y + height);
        assert!(((r.left - x) - (x + width - r.right)).abs() <= 1);
        assert!(((r.top - y) - (y + height - r.bottom)).abs() <= 1);
    }
}

#[test]
fn frame_layout_tracks_dpi_and_maximize_restore() {
    for (dpi, expected_inset_px) in [(96, 10), (120, 13), (144, 15), (168, 18), (192, 20)] {
        let w = (1300 * dpi) / 96;
        let h = (840 * dpi) / 96;
        let normal = FrameLayout::new(w, h, dpi, true, false);
        assert!(normal.has_chrome());
        assert_eq!(normal.inset_px, expected_inset_px);
        assert_eq!(normal.content_w_px + normal.inset_px * 2, w);
        assert_eq!(normal.content_h_px + normal.inset_px * 2, h);
        assert_eq!(normal.radius_dip, 24.0);

        let max = FrameLayout::new(w, h, dpi, true, true);
        assert!(!max.has_chrome());
        assert_eq!(max.inset_px, 0);
        assert_eq!(max.inset_dip, 0.0);
        assert_eq!(max.radius_dip, 0.0);
        assert_eq!((max.content_w_px, max.content_h_px), (w, h));
    }
    assert_eq!(ceil_dip(1000, 96), 1000);
    assert_eq!(ceil_dip(1000, 120), 1250);
    assert_eq!(ceil_dip(660, 144), 990);
    assert_eq!(ceil_dip(1000, 125), 1303);
}

#[test]
fn hit_test_matches_wpf_inset_slack_corners_and_maximize() {
    for dpi in [96, 120, 144, 192] {
        let w = 1300 * dpi / 96;
        let h = 840 * dpi / 96;
        let normal = FrameLayout::new(w, h, dpi, true, false);
        let i = normal.inset_dip;
        let fw = normal.content_w_dip;
        let fh = normal.content_h_dip;

        // 10 DIP 外阴影留白超出 4 DIP 容差后不响应命中。
        assert_eq!(hit_test_local((0.5, 0.5), normal, false), HTNOWHERE);
        assert_eq!(
            hit_test_local((i - 4.5, i + 100.0), normal, false),
            HTNOWHERE
        );
        assert_eq!(
            hit_test_local((i + fw + 4.5, i + 100.0), normal, false),
            HTNOWHERE
        );

        // 八方向缩放与 4 DIP 外容差。
        assert_eq!(hit_test_local((i - 3.5, i - 3.5), normal, false), HTTOPLEFT);
        assert_eq!(hit_test_local((i + 6.5, i + 6.5), normal, false), HTTOPLEFT);
        assert_eq!(
            hit_test_local((i + fw + 3.5, i - 3.5), normal, false),
            HTTOPRIGHT
        );
        assert_eq!(
            hit_test_local((i - 3.5, i + fh + 3.5), normal, false),
            HTBOTTOMLEFT
        );
        assert_eq!(
            hit_test_local((i + fw + 3.5, i + fh + 3.5), normal, false),
            HTBOTTOMRIGHT
        );
        assert_eq!(hit_test_local((i - 2.0, i + 200.0), normal, false), HTLEFT);
        assert_eq!(
            hit_test_local((i + fw + 2.0, i + 200.0), normal, false),
            HTRIGHT
        );
        assert_eq!(hit_test_local((i + 400.0, i + 5.0), normal, false), HTTOP);
        assert_eq!(
            hit_test_local((i + 400.0, i + fh - 5.0), normal, false),
            HTBOTTOM
        );

        // 顶栏拖拽区覆盖侧栏静态 Logo 区与主区顶栏，避开右上角控制簇与播放舞台。
        assert_eq!(
            hit_test_local((i + 400.0, i + 20.0), normal, false),
            HTCAPTION
        );
        assert_eq!(
            hit_test_local((i + 400.0, i + 20.0), normal, true),
            HTCLIENT
        );
        assert_eq!(
            hit_test_local((i + 120.0, i + 20.0), normal, false),
            HTCAPTION
        );
        assert_eq!(
            hit_test_local((i + 120.0, i + 40.0), normal, false),
            HTCAPTION
        );
        assert_eq!(
            hit_test_local((i + fw - 80.0, i + 20.0), normal, false),
            HTCLIENT
        );
        assert_eq!(
            hit_test_local((i + 400.0, i + 200.0), normal, false),
            HTCLIENT
        );

        // 最大化态：无缩放边框，顶部 0..36 DIP 直接可拖放还原。
        let max = FrameLayout::new(w, h, dpi, true, true);
        assert_eq!(hit_test_local((1.0, 1.0), max, false), HTCLIENT);
        assert_eq!(hit_test_local((400.0, 2.0), max, false), HTCAPTION);
        assert_eq!(hit_test_local((400.0, 2.0), max, true), HTCLIENT);
        assert_eq!(
            hit_test_local((max.content_w_dip - 1.0, 200.0), max, false),
            HTCLIENT
        );
    }
}

#[test]
fn maximized_bounds_stay_strictly_inside_work_area_and_never_cover_taskbar() {
    let cases = [
        // 底部任务栏（1920x1080，工作区 1920x1040）
        (
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            144,
        ),
        // 顶部任务栏副屏（负坐标）
        (
            RECT {
                left: -2560,
                top: 48,
                right: 0,
                bottom: 1440,
            },
            RECT {
                left: -2560,
                top: 0,
                right: 0,
                bottom: 1440,
            },
            120,
        ),
        // 左侧任务栏
        (
            RECT {
                left: 64,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            96,
        ),
    ];
    for (work, mon, dpi) in cases {
        let (pos, size, min_track) = maximized_limits_for(work, mon, dpi);
        assert_eq!(pos.x, work.left - mon.left);
        assert_eq!(pos.y, work.top - mon.top);
        assert_eq!(size.x, work.right - work.left);
        assert_eq!(size.y, work.bottom - work.top);
        assert!(min_track.x <= size.x && min_track.y <= size.y);
        let (cx_l, cy_t, cx_w, cy_h) = clamp_maximized_rect(work);
        assert_eq!(
            (cx_l, cy_t, cx_l + cx_w, cy_t + cy_h),
            (work.left, work.top, work.right, work.bottom)
        );
        assert!(cy_t + cy_h <= work.bottom);
    }
}

#[test]
fn caption_drag_strip_carves_out_back_button_and_stage_collapse_chevron() {
    let back = crate::paint::rect(262., 18., 34., 34.);
    let stage_chevron = crate::paint::rect(18., 14., 34., 34.);
    for dpi in [96, 120, 144, 192] {
        for maximized in [false, true] {
            let layout = FrameLayout::new(1920, 1040, dpi, true, maximized);
            let ins = layout.inset_dip;
            let mut state = Caption::default();
            state.interactive[0] = Some(back);
            // 歌手/专辑详情返回圆钮整个上半圆 (y=19..35) 与下半圆全部返回 HTCLIENT，绝不被 HTCAPTION 吞掉。
            for (lx, ly) in [(279., 19.), (265., 24.), (292., 30.), (279., 35.), (279., 48.)] {
                assert_eq!(
                    control_hit(layout, (lx + ins, ly + ins), false, state),
                    HTCLIENT
                );
            }
            // 紧邻返回圆钮右侧的空白顶栏仍可拖拽移动窗口。
            assert_eq!(
                control_hit(layout, (360. + ins, 20. + ins), false, state),
                HTCAPTION
            );

            // 舞台左上收起键同样保持完整可点击，右侧空白顶栏仍可拖拽。
            let mut stage_state = Caption {
                maximize: None,
                interactive: [None; 8],
                stage: true,
            };
            stage_state.interactive[0] = Some(stage_chevron);
            for (lx, ly) in [(35., 16.), (22., 28.), (48., 44.)] {
                assert_eq!(
                    control_hit(layout, (lx + ins, ly + ins), true, stage_state),
                    HTCLIENT
                );
            }
            assert_eq!(
                control_hit(layout, (220. + ins, 20. + ins), true, stage_state),
                HTCAPTION
            );
        }
    }
}

#[test]
fn search_wall_top_row_album_tiles_never_hijack_caption_drag_strip() {
    let mut m = crate::model::Model::new();
    m.page = crate::model::Page::Wall;
    let layout = FrameLayout::new(1300, 840, 96, true, false);
    let ins = layout.inset_dip;
    let slots = crate::sidebar::caption_slots(layout.content_w_dip, false, 1.0);
    // 即使旧路径向顶部 0..36 DIP 注册了 WallAlbum 热点，remember_controls 也必须忽略它并保留窗口拖拽。
    for i in 0..7 {
        let x = 240. + i as f32 * 164.;
        m.hotspots.push((
            crate::paint::rect(x, 0., 164., 149.4),
            crate::model::Action::WallAlbum(i),
        ));
    }
    m.hotspots.push((
        slots.max,
        crate::model::Action::Do(crate::shell::Cmd::Maximize),
    ));
    m.hotspots.push((
        slots.close,
        crate::model::Action::Do(crate::shell::Cmd::Close),
    ));
    remember_controls(&m);
    let state = CAPTION.get();
    for lx in [260., 480., 760., 1020.] {
        assert_eq!(
            control_hit(layout, (lx + ins, 20. + ins), false, state),
            HTCAPTION,
            "搜索专辑墙顶部拖动区 x={lx} 不得被 WallAlbum 劫持"
        );
    }
    let max_cx = (slots.max.left + slots.max.right) * 0.5;
    let max_cy = (slots.max.top + slots.max.bottom) * 0.5;
    assert_eq!(
        control_hit(layout, (max_cx + ins, max_cy + ins), false, state),
        HTMAXBUTTON
    );
}

#[test]
fn sidebar_logo_acts_as_caption_drag_while_update_badge_stays_clickable() {
    let mut m = crate::model::Model::new();
    let layout = FrameLayout::new(1300, 840, 96, true, false);
    let ins = layout.inset_dip;
    let badge = crate::paint::rect(152., 18., 74., 25.);
    m.hotspots.push((
        badge,
        crate::model::Action::Do(crate::shell::Cmd::Go(crate::model::Page::Sources)),
    ));
    remember_controls(&m);
    let state = CAPTION.get();
    // 左侧静态 Logo 与应用名称区均返回 HTCAPTION，方便拖窗；更新徽标保持 HTCLIENT 可点击。
    assert_eq!(
        control_hit(layout, (35. + ins, 30. + ins), false, state),
        HTCAPTION
    );
    assert_eq!(
        control_hit(layout, (95. + ins, 28. + ins), false, state),
        HTCAPTION
    );
    assert_eq!(
        control_hit(layout, (180. + ins, 28. + ins), false, state),
        HTCLIENT
    );
}

#[test]
fn oversized_dpi_suggestion_stays_in_target_work_area() {
    let work = RECT { left: -1366, top: -160, right: 0, bottom: 568 };
    let large = RECT { left: -1440, top: -200, right: 480, bottom: 880 };
    assert_eq!(fit_to_work(large, work), work);
    let small = RECT { left: -900, top: 0, right: 100, bottom: 660 };
    assert_eq!(fit_to_work(small, work), RECT { left: -1000, top: -92, right: 0, bottom: 568 });
}
