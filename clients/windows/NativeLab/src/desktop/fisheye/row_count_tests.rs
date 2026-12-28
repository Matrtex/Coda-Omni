// 左侧鱼眼按窗口高度动态计算可见行数（5~11 行）、两端平滑淡出缩放与全尺寸零重叠单元测试。

use super::{
    geometry::{
        row_transform_for_metrics, visible_half_rows_for_height, FisheyeMetrics, ACTIVE_REST_SCALE,
        TOOLBAR_HEIGHT,
    },
    FisheyeState,
};
use crate::model::Model;
use std::time::{Duration, Instant};

#[test]
fn visible_row_count_adapts_from_5_7_on_small_windows_to_9_11_on_tall_windows() {
    // 小窗口（< 700 DIP）自动缩回 5~7 行，保持清晰不拥挤。
    for h in [190.0, 260.0, 360.0, 429.0] {
        assert_eq!(visible_half_rows_for_height(h), 2, "height={h} 应展示 5 行");
        assert_eq!(FisheyeMetrics::compute(340.0, h, 1.0).visible_row_count(), 5);
    }
    for h in [430.0, 540.0, 699.0] {
        assert_eq!(visible_half_rows_for_height(h), 3, "height={h} 应展示 7 行");
        assert_eq!(FisheyeMetrics::compute(360.0, h, 1.0).visible_row_count(), 7);
    }
    // 全高屏/大窗口（>= 700 DIP）展示 9~11 行（上 4~5 / 当前 1 / 下 4~5）。
    for h in [700.0, 780.0, 899.0] {
        assert_eq!(visible_half_rows_for_height(h), 4, "height={h} 应展示 9 行");
        assert_eq!(FisheyeMetrics::compute(380.0, h, 1.0).visible_row_count(), 9);
    }
    for h in [900.0, 1040.0, 1400.0] {
        assert_eq!(visible_half_rows_for_height(h), 5, "height={h} 应展示 11 行");
        assert_eq!(FisheyeMetrics::compute(420.0, h, 1.0).visible_row_count(), 11);
    }
}

#[test]
fn dynamic_ribbon_has_zero_overlap_smooth_taper_and_stays_in_bounds_across_all_sizes() {
    for &w in &[260.0, 360.0, 420.0, 720.0, 960.0] {
        for &h in &[190.0, 280.0, 430.0, 560.0, 700.0, 820.0, 900.0, 1040.0, 1400.0] {
            for &scale in &[0.8, 1.0, 1.25, 1.6] {
                let m = FisheyeMetrics::compute(w, h, scale);
                let half = m.visible_half_rows as i32;
                let mut rows = Vec::new();
                for d in -half..=half {
                    let xf = row_transform_for_metrics(d as f32, d == 0, ACTIVE_REST_SCALE, &m);
                    assert!(
                        xf.visible && xf.opacity >= 0.12,
                        "可见行 d={d} 不应消失 (w={w}, h={h}, scale={scale}, half={half}, op={})",
                        xf.opacity
                    );
                    assert!(
                        m.left_margin + xf.dx >= 2.0,
                        "左侧弧度偏移不应越界 (w={w}, h={h}, dx={})",
                        xf.dx
                    );
                    rows.push((d, xf));
                }

                // 紧邻可见范围外的一行必须彻底淡出不可见。
                let out_pos = row_transform_for_metrics(
                    (half + 1) as f32,
                    false,
                    ACTIVE_REST_SCALE,
                    &m,
                );
                let out_neg = row_transform_for_metrics(
                    -(half + 1) as f32,
                    false,
                    ACTIVE_REST_SCALE,
                    &m,
                );
                assert!(!out_pos.visible && out_pos.opacity == 0.0);
                assert!(!out_neg.visible && out_neg.opacity == 0.0);

                // 相邻两行纵向间距必须严格大于两者渲染半高之和（零重叠），且整体落于裁剪区内。
                for pair in rows.windows(2) {
                    let (d0, a) = pair[0];
                    let (d1, b) = pair[1];
                    let gap = b.dy - a.dy;
                    let half_h_a = 0.5 * m.base_font * 1.12 * a.scale_y;
                    let half_h_b = 0.5 * m.base_font * 1.12 * b.scale_y;
                    assert!(
                        gap > half_h_a + half_h_b,
                        "相邻行 d={d0}->{d1} 发生重叠: gap={gap:.2} <= {:.2} (w={w}, h={h}, scale={scale}, font={:.1})",
                        half_h_a + half_h_b,
                        m.base_font
                    );
                }
                let top_xf = rows.first().unwrap().1;
                let bot_xf = rows.last().unwrap().1;
                let outer_half_h = 0.5 * m.base_font * top_xf.scale_y;
                assert!(
                    m.center_y + top_xf.dy - outer_half_h >= TOOLBAR_HEIGHT,
                    "最顶行不应侵入工具条区 (w={w}, h={h}, scale={scale})"
                );
                assert!(
                    m.center_y + bot_xf.dy + outer_half_h <= h,
                    "最底行不应裁出窗口底边 (w={w}, h={h}, scale={scale})"
                );

                // 由中心向两端：缩放、透明度、间距严格单调递减，倾角绝对值单调递增且上下反向。
                let mut prev_gap = f32::INFINITY;
                for step in 1..=half {
                    let cur = row_transform_for_metrics(step as f32, false, ACTIVE_REST_SCALE, &m);
                    let prev = row_transform_for_metrics(
                        (step - 1) as f32,
                        step == 1,
                        ACTIVE_REST_SCALE,
                        &m,
                    );
                    let up = row_transform_for_metrics(-step as f32, false, ACTIVE_REST_SCALE, &m);
                    assert!(cur.scale_x < prev.scale_x && cur.opacity < prev.opacity);
                    assert!(cur.tilt_rad > prev.tilt_rad && (cur.tilt_rad + up.tilt_rad).abs() < 1e-5);
                    let gap = cur.dy - prev.dy;
                    assert!(gap < prev_gap, "圆柱透视间距应向两端平滑收紧 (h={h}, step={step})");
                    prev_gap = gap;
                }
            }
        }
    }
}

#[test]
fn fisheye_state_emits_exact_dynamic_row_window_and_converges_to_idle() {
    let mut m = Model::new();
    m.media.lyrics = (0..20)
        .map(|i| (i as f64 * 2.0, format!("第{:02}句测试歌词", i + 1)))
        .collect();
    m.media.lyric_end = (0..20).map(|i| (i + 1) as f64 * 2.0).collect();
    m.media.lyrics_revision = 1;
    m.media.playing = true;
    m.media.position = 20.5; // 激活第 10 句（索引 10），上下各有充足歌词

    let mut state = FisheyeState::default();
    let t0 = Instant::now();
    for (height, expected_rows) in [(260.0, 5), (520.0, 7), (760.0, 9), (1040.0, 11)] {
        let half = visible_half_rows_for_height(height);
        let snap = state.sync_with_half(&m, t0, half);
        assert_eq!(snap.active_index, Some(10));
        assert!(!snap.animating);
        assert_eq!(
            snap.rows.len(),
            expected_rows,
            "height={height} 静息态应输出精确 {expected_rows} 行"
        );
        assert_eq!(snap.rows.first().unwrap().index, 10 - half);
        assert_eq!(snap.rows.last().unwrap().index, 10 + half);
    }

    // 播放中切行触发弹性滚动，过渡帧包含额外 1 行缓冲供边缘淡入，停稳后严格回归 11 行且零重绘。
    let half_11 = visible_half_rows_for_height(1040.0);
    m.media.position = 22.5;
    let mut now = t0 + Duration::from_millis(16);
    let moving = state.sync_with_half(&m, now, half_11);
    assert!(moving.line_changed && moving.animating);
    assert_eq!(moving.rows.len(), 13);

    let mut settled = moving;
    for _ in 0..90 {
        now += Duration::from_millis(16);
        settled = state.sync_with_half(&m, now, half_11);
        if !settled.animating {
            break;
        }
    }
    assert!(!settled.animating, "切行动画结束后必须停稳零重绘");
    assert_eq!(settled.active_index, Some(11));
    assert_eq!(settled.rows.len(), 11);
}
