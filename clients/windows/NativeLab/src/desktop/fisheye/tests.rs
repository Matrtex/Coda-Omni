// 左侧鱼眼桌面歌词的分词断行、时间轴分配、圆柱透视几何、弹性弹簧与配置持久化单元测试。

use super::{
    geometry::{
        clamp_fisheye, compute_resized_rect, default_fisheye_anchor, dip_size_from_rect,
        immersive_left_dimensions, quantize_pop, quantize_scroll, resolve_fisheye_dimensions,
        row_matrix, row_transform, window_dimensions, FisheyeMetrics, Spring, ACTIVE_REST_SCALE,
        MAX_FISHEYE_WIDTH, MIN_FISHEYE_HEIGHT, MIN_FISHEYE_WIDTH, VISIBLE_DISTANCE,
    },
    lexicon::{char_display_width, grapheme_display_width, is_cjk, is_fullwidth},
    segment::{display_width, split_lyric_line, MAX_DISPLAY_UNITS},
    timeline::{active_segment_index, build_segments, refine_segments_by_width},
    FisheyeState,
};
use crate::{
    desktop::{
        layout::{EDGE_BOTTOM, EDGE_LEFT, EDGE_RIGHT, EDGE_TOP},
        tests::select_fixture,
    },
    model::Model,
    shell::{Cmd, DesktopLyricsStyle, Prefs},
};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{POINT, RECT};

#[test]
fn english_word_boundary_splitting_never_breaks_words_and_caps_width() {
    let line = "I'm pushing a new pen when bottles are on me tonight";
    let pieces = split_lyric_line(line, MAX_DISPLAY_UNITS, &[]);
    assert!(pieces.len() >= 3, "长英文句应按宽度拆分为多段: {pieces:?}");
    let joined: Vec<&str> = pieces.iter().map(|p| p.text.as_str()).collect();
    assert_eq!(joined.join(" "), line);
    for p in &pieces {
        assert!(
            display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001,
            "片段超宽: {:?} (w={})",
            p.text,
            display_width(&p.text)
        );
        assert!(!p.text.starts_with(' ') && !p.text.ends_with(' '));
    }
    // 确认缩写词 I'm 与完整词 bottles/pushing 未被拦腰拆开。
    assert!(pieces.iter().any(|p| p.text.contains("I'm")));
    assert!(pieces.iter().any(|p| p.text.contains("pushing")));
    assert!(pieces.iter().any(|p| p.text.contains("bottles")));

    // 连字符复合词与超长单 token 保底切分仍严格受最大宽度约束。
    let ultra = "supercalifragilistic-expialidocious";
    let split = split_lyric_line(ultra, MAX_DISPLAY_UNITS, &[]);
    assert!(split.len() >= 2);
    for p in &split {
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }
}

#[test]
fn chinese_smart_segmentation_preserves_phrases_particles_and_punctuation() {
    // 9 个汉字恰好在 18.0 宽度内，不拆分。
    let intact = split_lyric_line("原谅我这是我的习惯", MAX_DISPLAY_UNITS, &[]);
    assert_eq!(intact.len(), 1);
    assert_eq!(intact[0].text, "原谅我这是我的习惯");

    // 12 个汉字应均衡切分且不拆断“说过”“漂亮”也不以助词“过/得”起行。
    let balanced = split_lyric_line("有没有人说过你笑得很漂亮", MAX_DISPLAY_UNITS, &[]);
    assert_eq!(balanced.len(), 2, "实际分段: {balanced:?}");
    assert_eq!(balanced[0].text, "有没有人说过");
    assert_eq!(balanced[1].text, "你笑得很漂亮");

    // 含逗号的长句优先在标点后断开，且标点绝不出现在行首。
    let punct = split_lyric_line("我太坦白的话，原谅我这是我的习惯", MAX_DISPLAY_UNITS, &[]);
    assert_eq!(punct.len(), 2, "实际分段: {punct:?}");
    assert_eq!(punct[0].text, "我太坦白的话，");
    assert_eq!(punct[1].text, "原谅我这是我的习惯");
    for p in &punct {
        assert!(!p.text.starts_with('，') && !p.text.starts_with('。'));
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }
    // 逗号后半句若也超宽，依然先在逗号处断开而不跨逗号硬拼前句。
    let punct_long = split_lyric_line("我太坦白的话，原谅我这是我的习惯。", MAX_DISPLAY_UNITS, &[]);
    assert_eq!(punct_long[0].text, "我太坦白的话，", "不应跨逗号拼接下句: {punct_long:?}");
    for p in &punct_long {
        assert!(!p.text.starts_with('，') && !p.text.starts_with('。'));
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }

    // 开引号/左书名号绝不孤立留在行尾。
    let open_p = split_lyric_line("我轻轻哼起《认识你》这首温柔的老歌", MAX_DISPLAY_UNITS, &[]);
    assert!(open_p.len() >= 2);
    for p in &open_p {
        assert!(!p.text.ends_with('《'), "开书名号不应孤悬行尾: {open_p:?}");
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }

    // 中英混排不拆英文词且严格限宽。
    let mixed = split_lyric_line("认识你 hidden track 住在我的附近", MAX_DISPLAY_UNITS, &[]);
    assert!(mixed.len() >= 2);
    assert!(mixed.iter().any(|p| p.text.contains("hidden")));
    assert!(mixed.iter().any(|p| p.text.contains("track")));
    for p in &mixed {
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }
}

#[test]
fn plain_lrc_allocates_monotonic_proportional_timeline_across_segments() {
    let lines = vec![
        (10.0, "有没有人说过你笑得很漂亮".to_owned()),
        (16.0, "原谅我这是我的习惯".to_owned()),
    ];
    let ends = vec![16.0, 20.0];
    let segs = build_segments(&lines, &ends, &[], |_| &[], &[], false, MAX_DISPLAY_UNITS);
    assert_eq!(segs.len(), 3);
    assert_eq!(segs[0].text, "有没有人说过");
    assert_eq!(segs[1].text, "你笑得很漂亮");
    assert_eq!(segs[2].text, "原谅我这是我的习惯");
    assert!((segs[0].begin - 10.0).abs() < 1e-6);
    assert!((segs[0].end - 13.0).abs() < 1e-6);
    assert!((segs[1].begin - 13.0).abs() < 1e-6);
    assert!((segs[1].end - 16.0).abs() < 1e-6);
    assert_eq!(active_segment_index(&segs, 10.5), Some(0));
    assert_eq!(active_segment_index(&segs, 13.5), Some(1));
    assert_eq!(active_segment_index(&segs, 16.2), Some(2));
    // 纯行级片段无伪逐字跨度，采用 sung_cursor 平滑覆盖推进并在句末收敛至 1.0。
    assert!(segs[0].verbatim_span(11.0).is_none());
    let mid_p = segs[0].fallback_progress(11.0);
    assert!(mid_p > 0.35 && mid_p < 0.65, "普通 LRC 句中应有平滑覆盖进度，实际={mid_p}");
    assert_eq!(segs[0].fallback_progress(12.5), 1.0);
}

#[test]
fn verbatim_lyrics_preserve_exact_word_timing_and_utf16_offsets_across_splits() {
    let mut m = Model::new();
    let packet = serde_json::json!({
        "main": "[2000,4000](2000,1000,0)The (3000,1000,0)teapot (4000,1000,0)counts (5000,1000,0)raindrops\n[6000,2000](6000,2000,0)Is on me"
    });
    select_fixture(&mut m, "verbatim-split", &packet.to_string());
    let segs = build_segments(
        m.lines(),
        &m.media.lyric_end,
        &m.media.translations,
        |i| m.media.line_words(i),
        m.media.backing_indices(),
        false,
        MAX_DISPLAY_UNITS,
    );
    assert_eq!(segs.len(), 3, "英文逐字长句应拆为两段 + 末行一段: {segs:?}");
    assert_eq!(segs[0].text, "The teapot");
    assert_eq!(segs[1].text, "counts raindrops");
    assert_eq!(segs[2].text, "Is on me");
    // 第一段 3.5s 处于 "teapot" 中点（重映射后 utf16_start == 4）。
    let span0 = segs[0].verbatim_span(3.5).unwrap();
    assert_eq!((span0.utf16_start, span0.utf16_len), (4, 6));
    assert!((span0.frac - 0.5).abs() < 0.02);
    // 第二段 4.5s 处于 "counts" 中点（重映射后从 0 开始）。
    assert_eq!(active_segment_index(&segs, 4.5), Some(1));
    let span1 = segs[1].verbatim_span(4.5).unwrap();
    assert_eq!(span1.utf16_start, 0);
    assert!((span1.frac - 0.5).abs() < 0.02);
}

#[test]
fn fisheye_cylinder_transform_has_center_pop_opposing_tilts_and_monotonic_falloff() {
    let center = row_transform(0.0, true, ACTIVE_REST_SCALE);
    assert!(center.visible);
    assert_eq!(center.dy, 0.0);
    assert_eq!(center.tilt_rad, 0.0);
    assert_eq!(center.opacity, 1.0);
    assert!((center.scale_x - ACTIVE_REST_SCALE).abs() < 1e-5);
    assert!((center.scale_y - ACTIVE_REST_SCALE).abs() < 1e-5);

    let up1 = row_transform(-1.0, false, ACTIVE_REST_SCALE);
    let up2 = row_transform(-2.0, false, ACTIVE_REST_SCALE);
    let dn1 = row_transform(1.0, false, ACTIVE_REST_SCALE);
    let dn2 = row_transform(2.0, false, ACTIVE_REST_SCALE);
    let far = row_transform(VISIBLE_DISTANCE + 0.1, false, ACTIVE_REST_SCALE);

    assert!(!far.visible && far.opacity == 0.0);
    // 上方行向上移且负角度（向右上翘），下方行向下移且正角度（向右下倾）。
    assert!(up2.dy < up1.dy && up1.dy < 0.0 && 0.0 < dn1.dy && dn1.dy < dn2.dy);
    assert!(up2.tilt_rad < up1.tilt_rad && up1.tilt_rad < 0.0);
    assert!(dn2.tilt_rad > dn1.tilt_rad && dn1.tilt_rad > 0.0);
    assert!((up1.tilt_rad + dn1.tilt_rad).abs() < 1e-5);
    // 圆柱投影间距随距离压缩，缩放与透明度严格单调衰减。
    assert!((dn2.dy - dn1.dy) < (dn1.dy - center.dy));
    assert!(center.scale_x > dn1.scale_x && dn1.scale_x > dn2.scale_x);
    assert!(center.opacity > dn1.opacity && dn1.opacity > dn2.opacity);
    // 凸弧 X 偏移中心略靠前，远行微收。
    assert!(center.dx > dn1.dx && dn1.dx > dn2.dx);

    // 验证 2D 仿射矩阵将局部左缘 (0,0) 映至锚点，正 X 随倾角方向偏转。
    let m_up = row_matrix(24.0, 100.0, up1);
    assert!((m_up.M31 - 24.0).abs() < 1e-5 && (m_up.M32 - 100.0).abs() < 1e-5);
    assert!(m_up.M12 < 0.0, "上方行正 X 方向应向上（负 Y）偏转");
    let m_dn = row_matrix(24.0, 200.0, dn1);
    assert!(m_dn.M12 > 0.0, "下方行正 X 方向应向下（正 Y）偏转");
}

#[test]
fn spring_pop_overshoots_on_line_change_and_converges_to_zero_redraw_idle() {
    let mut pop = Spring::pop();
    assert!(!pop.moving());
    pop.trigger_pop();
    assert!(pop.moving());
    let mut peak = 0.0f32;
    let mut settled_at = None;
    for step in 1..=90 {
        let moving = pop.step(0.016);
        peak = peak.max(pop.value);
        if !moving {
            settled_at = Some(step);
            break;
        }
    }
    assert!(
        peak > ACTIVE_REST_SCALE + 0.025,
        "切行弹出动画应有明显弹性过冲，实际峰值={peak}"
    );
    assert!(settled_at.is_some(), "弹簧应在合理时间内彻底停稳");
    assert_eq!(pop.value, ACTIVE_REST_SCALE);
    assert_eq!(pop.velocity, 0.0);
    assert!(!pop.moving());

    // 验证状态机在切行后触发动画，收敛与暂停时立刻静息停止持续重绘。
    let mut m = Model::new();
    m.media.lyrics = vec![
        (0.0, "第一句歌词".into()),
        (3.0, "第二句歌词".into()),
        (6.0, "第三句歌词".into()),
    ];
    m.media.lyric_end = vec![3.0, 6.0, 9.0];
    m.media.lyrics_revision = 1;
    m.media.playing = true;
    m.media.position = 0.5;

    let mut state = FisheyeState::default();
    let t0 = Instant::now();
    let s0 = state.sync(&m, t0);
    assert_eq!(s0.active_index, Some(0));
    assert!(!s0.animating, "首帧直接落位不空转动画");

    m.media.position = 3.2;
    let s1 = state.sync(&m, t0 + Duration::from_millis(16));
    assert_eq!(s1.active_index, Some(1));
    assert!(s1.line_changed && s1.animating, "播放中切行应启动弹性动画");

    let mut now = t0 + Duration::from_millis(16);
    let mut final_snap = s1;
    for _ in 0..80 {
        now += Duration::from_millis(16);
        final_snap = state.sync(&m, now);
        if !final_snap.animating {
            break;
        }
    }
    assert!(!final_snap.animating, "动画结束后必须停止重绘");
    assert_eq!(quantize_scroll(final_snap.scroll_pos), quantize_scroll(1.0));
    assert_eq!(
        quantize_pop(final_snap.pop_scale),
        quantize_pop(ACTIVE_REST_SCALE)
    );

    // 暂停时切行立即收敛停稳，不触发持续重绘。
    m.media.playing = false;
    m.media.position = 6.2;
    let paused = state.sync(&m, now + Duration::from_millis(16));
    assert_eq!(paused.active_index, Some(2));
    assert!(!paused.animating);
}

#[test]
fn desktop_style_preference_defaults_toggles_persists_and_places_left_anchor() {
    let mut m = Model::new();
    assert_eq!(m.shell.prefs.desktop_style, DesktopLyricsStyle::Classic);
    assert_eq!(DesktopLyricsStyle::Classic.toggle(), DesktopLyricsStyle::LeftFisheye);
    assert_eq!(DesktopLyricsStyle::LeftFisheye.toggle(), DesktopLyricsStyle::Classic);

    m.command(Cmd::DesktopStyle(DesktopLyricsStyle::LeftFisheye));
    assert_eq!(m.shell.prefs.desktop_style, DesktopLyricsStyle::LeftFisheye);
    assert!(m.shell.toast.contains("左侧鱼眼"));

    let json = serde_json::to_string(&m.shell.prefs).unwrap();
    let parsed: Prefs = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed.desktop_style, DesktopLyricsStyle::LeftFisheye);

    // 旧版配置缺失 desktop_style 字段时安全回退 Classic。
    let legacy: Prefs = serde_json::from_str("{}").unwrap();
    assert_eq!(legacy.desktop_style, DesktopLyricsStyle::Classic);

    // 左侧鱼眼首次默认即贴合屏幕最左侧边缘、占满工作区完整高度，宽度紧凑适中（320~420 DIP）。
    let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
    let (w, h, size) = window_dimensions(work, 96);
    assert!((320.0..=420.0).contains(&w), "1080p 宽度应紧凑适中，实际 {w}");
    assert_eq!((h, size.cy), (1040.0, 1040));
    let pos = clamp_fisheye(default_fisheye_anchor(work, 96, size), size, work);
    assert_eq!((pos.x, pos.y), (0, 0), "应严格贴合工作区左上角（0 像素留白）");

    // 悬停工具条胶囊严格紧凑（仅顶部 32 DIP 高度，不铺满窗口）。
    let pill = crate::desktop::render::fisheye_toolbar_pill(w);
    assert!(pill.right - pill.left <= 220.0 && pill.bottom - pill.top == 32.0 && pill.bottom <= 40.0);
}

#[test]
fn fisheye_resize_clamping_immersive_left_and_adaptive_font_scaling() {
    let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
    // 1. 无自定义尺寸时采用贴左全高沉浸尺寸，有自定义尺寸时精确还原并夹紧到工作区。
    let (imm_w, imm_h, _) = immersive_left_dimensions(work, 96);
    assert_eq!(resolve_fisheye_dimensions(work, 96, None).0, imm_w);
    assert_eq!((resolve_fisheye_dimensions(work, 96, None).1, imm_h), (1040.0, 1040.0));
    let (custom_w, custom_h, _) = resolve_fisheye_dimensions(work, 96, Some((420, 300)));
    assert_eq!((custom_w, custom_h), (420.0, 300.0));

    // 2. 拖拽右下角放大与左上角缩小时遵守最小/最大宽高且对边不动、可贴合屏幕边界。
    let start = RECT { left: 20, top: 80, right: 420, bottom: 380 };
    let enlarged = compute_resized_rect(
        start,
        POINT { x: 420, y: 380 },
        POINT { x: 1600, y: 1500 },
        EDGE_RIGHT | EDGE_BOTTOM,
        work,
        96,
    );
    assert_eq!((enlarged.left, enlarged.top), (20, 80));
    assert_eq!((enlarged.right - enlarged.left, enlarged.bottom), (MAX_FISHEYE_WIDTH as i32, work.bottom));

    let shrunk = compute_resized_rect(
        start,
        POINT { x: 20, y: 80 },
        POINT { x: 400, y: 360 },
        EDGE_LEFT | EDGE_TOP,
        work,
        96,
    );
    assert_eq!((shrunk.right, shrunk.bottom), (420, 380));
    assert_eq!((shrunk.right - shrunk.left, shrunk.bottom - shrunk.top), (MIN_FISHEYE_WIDTH as i32, MIN_FISHEYE_HEIGHT as i32));
    assert_eq!(dip_size_from_rect(shrunk, 96), (MIN_FISHEYE_WIDTH as u16, MIN_FISHEYE_HEIGHT as u16));

    // 3. 窗口放大与字号挡位同步放大字号与透视圆柱半径，且配置可持久化。
    let small_m = FisheyeMetrics::compute(280.0, 220.0, 1.0);
    let big_m = FisheyeMetrics::compute(imm_w, imm_h, 1.0);
    let boosted_m = FisheyeMetrics::compute(imm_w, imm_h, 1.25);
    assert!(big_m.base_font > small_m.base_font + 6.0 && big_m.radius_y > small_m.radius_y + 60.0);
    assert!(boosted_m.base_font > big_m.base_font);

    let mut m = Model::new();
    m.command(Cmd::DesktopFontScale(125));
    m.shell.prefs.desktop_fisheye_size = Some((460, 330));
    let parsed: Prefs = serde_json::from_str(&serde_json::to_string(&m.shell.prefs).unwrap()).unwrap();
    assert!((parsed.desktop_font_scale - 1.25).abs() < 1e-5 && parsed.desktop_fisheye_size == Some((460, 330)));
}

#[test]
fn fullwidth_extended_cjk_and_grapheme_clusters_preserve_width_and_never_split_sequences() {
    // 全角拉丁字母与全角数字按宽字符 2.0 计，12 个全角字符（24.0 > 18.0）必须正确断行。
    for ch in ['Ａ', 'ｚ', '０', '９', '￥'] {
        assert!(is_fullwidth(ch));
        assert_eq!(char_display_width(ch), 2.0);
    }
    let fullwidth = "ＡＢＣＤＥＦＧＨＩＪＫＬ";
    assert_eq!(display_width(fullwidth), 24.0);
    let fw_pieces = split_lyric_line(fullwidth, MAX_DISPLAY_UNITS, &[]);
    assert!(fw_pieces.len() >= 2, "全角拉丁超宽应断行: {fw_pieces:?}");
    for p in &fw_pieces {
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }

    // 扩展汉字（Ext B / Ext C / Ext G / Ext I 首尾 / 兼容补充区）全部识别为 CJK 并按 2.0 计宽。
    for ch in ['𠮷', '𪜀', '𰻞', '你', '\u{2EBF0}', '\u{2EE5F}'] {
        assert!(is_cjk(ch), "扩展汉字应识别为 CJK: U+{:X}", ch as u32);
        assert_eq!(char_display_width(ch), 2.0);
        let s = ch.to_string();
        assert_eq!(grapheme_display_width(&s), 2.0);
    }
    let ext_i_10: String = ['\u{2EBF0}', '\u{2EE5F}'].into_iter().cycle().take(10).collect();
    assert_eq!(display_width(&ext_i_10), 20.0);
    let ext_i_pieces = split_lyric_line(&ext_i_10, MAX_DISPLAY_UNITS, &[]);
    assert!(ext_i_pieces.len() >= 2, "连续 10 个扩展 I 区汉字应断行: {ext_i_pieces:?}");
    for p in &ext_i_pieces {
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }
    let ext_line = "𠮷𪜀𰻞𠮷𪜀𰻞𠮷𪜀𰻞𠮷𪜀𰻞";
    assert_eq!(display_width(ext_line), 24.0);
    let ext_pieces = split_lyric_line(ext_line, MAX_DISPLAY_UNITS, &[]);
    assert!(ext_pieces.len() >= 2);
    for p in &ext_pieces {
        assert!(display_width(&p.text) <= MAX_DISPLAY_UNITS + 0.001);
    }

    // 组合音标（e + U+0301）与 ZWJ 复合表情（👨‍👩‍👧‍👦）按字素簇计宽且绝不被拆开。
    let combining = "cafe\u{0301}";
    assert_eq!(grapheme_display_width("e\u{0301}"), 1.0);
    assert_eq!(display_width(combining), 4.0);
    let long_comb = "cafe\u{0301}cafe\u{0301}cafe\u{0301}cafe\u{0301}cafe\u{0301}cafe\u{0301}";
    let comb_pieces = split_lyric_line(long_comb, 10.0, &[]);
    assert!(comb_pieces.len() >= 2);
    for p in &comb_pieces {
        assert!(!p.text.starts_with('\u{0301}'), "不得拆开组合字符: {comb_pieces:?}");
    }

    let zwj = "👨\u{200d}👩\u{200d}👧\u{200d}👦";
    assert_eq!(grapheme_display_width(zwj), 2.0);
    let emoji_line = format!("{zwj}{zwj}{zwj}{zwj}{zwj}{zwj}");
    let emoji_pieces = split_lyric_line(&emoji_line, 6.0, &[]);
    assert_eq!(emoji_pieces.len(), 2, "ZWJ 表情应按 3+3 完整切分: {emoji_pieces:?}");
    for p in &emoji_pieces {
        assert_eq!(p.text.matches(zwj).count(), 3, "不得拆断 ZWJ 序列: {p:?}");
    }
}

#[test]
fn measured_width_refinement_resplits_overflowing_segments_without_losing_verbatim_sweep() {
    use crate::media::LyricWord;
    use unicode_segmentation::UnicodeSegmentation;

    // 模拟极宽字形（每字实测 24 DIP）落在窄列（120 DIP，最多容 5 字），估算阶段未拆但实测必须再断行。
    let mut m = Model::new();
    let packet = serde_json::json!({
        "main": "[1000,4000](1000,1000,0)WWWW (2000,1000,0)MMMM (3000,1000,0)WWWW (4000,1000,0)MMMM"
    });
    select_fixture(&mut m, "wide-verbatim", &packet.to_string());
    let raw = build_segments(
        m.lines(),
        &m.media.lyric_end,
        &m.media.translations,
        |i| m.media.line_words(i),
        m.media.backing_indices(),
        false,
        MAX_DISPLAY_UNITS,
    );
    let max_px = 120.0;
    let measure = |s: &str| s.graphemes(true).count() as f32 * 24.0;
    let refined = refine_segments_by_width(raw, max_px, measure);
    assert!(refined.len() >= 4, "18 DIP 实测超宽时应继续拆分: {refined:?}");
    for seg in &refined {
        assert!(
            measure(&seg.text) <= max_px + 0.001,
            "二次断行后仍超宽: {:?}",
            seg.text
        );
        assert!(!seg.words.is_empty(), "逐字时间轴应完整保留");
    }
    // 确认尾段（原句最后词 MMMM）未被省略且在 4.5s 仍有精确逐字扫光。
    let last = refined.last().unwrap();
    assert_eq!(last.text, "MMMM");
    let span = last.verbatim_span(4.5).unwrap();
    assert_eq!(span.utf16_start, 0);
    assert!((span.frac - 0.5).abs() < 0.02);

    // 同步测试超长无空格组合字符在极端窄宽下仍沿字素簇边界切分。
    let words: Vec<LyricWord> = Vec::new();
    let tight = build_segments(
        &[(0.0, "e\u{0301}e\u{0301}e\u{0301}e\u{0301}e\u{0301}e\u{0301}".to_owned())],
        &[6.0],
        &[],
        |_| &words,
        &[],
        false,
        MAX_DISPLAY_UNITS,
    );
    let refined_tight = refine_segments_by_width(tight, 48.0, measure);
    assert_eq!(refined_tight.len(), 3);
    for seg in &refined_tight {
        assert_eq!(seg.text, "e\u{0301}e\u{0301}");
        assert!(measure(&seg.text) <= 48.0 + 0.001);
    }
}

#[test]
#[ignore = "需要 Windows 分层窗和 DirectWrite，始终隐藏"]
fn fisheye_directwrite_narrow_column_resplits_wide_text_without_ellipsis() -> windows::core::Result<()> {
    use super::render::FisheyeCanvas;

    // 窄工作区（280 DIP -> max_text_width=202 DIP）中，16 个粗体 W 在 18 DIP 下仍超过列宽，必须按实测再断行。
    let narrow_work = RECT {
        left: 0,
        top: 0,
        right: 280,
        bottom: 600,
    };
    let canvas = FisheyeCanvas::new(96, narrow_work)?;
    let max_fit_w = (canvas.metrics.max_text_width - 2.0).max(1.0);
    let mut m = Model::new();
    m.media.lyrics = vec![(0.0, "WWWWWWWWWWWWWWWW".to_owned())];
    m.media.lyric_end = vec![4.0];
    m.media.lyrics_revision = 1;
    let mut state = FisheyeState::default();
    let snap = state.sync_measured(
        &m,
        Instant::now(),
        MAX_DISPLAY_UNITS,
        max_fit_w,
        canvas.metrics.visible_half_rows,
        |s| canvas.measure_min_font_width(s),
    );
    assert!(
        snap.rows.len() >= 2,
        "DirectWrite 实测超宽时应二次断行: rows={:?}, max_fit_w={max_fit_w}",
        snap.rows
    );
    for row in &snap.rows {
        let w = canvas.measure_min_font_width(&row.text);
        assert!(
            w <= max_fit_w + 0.5,
            "二次断行后 DirectWrite 实测宽 {w} 不应超过 {max_fit_w}: {:?}",
            row.text
        );
    }
    Ok(())
}

#[test]
#[ignore = "需要 Windows 分层窗和 DirectWrite，始终隐藏"]
fn fisheye_layered_window_renders_switches_style_and_skips_idle_repaints() -> windows::core::Result<()> {
    use super::render::FisheyeCanvas;
    use crate::desktop::{contrast, layout::monitor_work_and_dpi, tests::bilingual, Overlay};

    let mut m = bilingual();
    m.shell.prefs.desktop_style = DesktopLyricsStyle::LeftFisheye;
    m.media.seek(3.5);

    // 预建鱼眼画布，保持测试分层窗始终隐藏不闪烁且不受真实鼠标位置干扰。
    let mut win = Overlay::open(None, DesktopLyricsStyle::LeftFisheye, None)?;
    let (work, dpi) = monitor_work_and_dpi(win.anchor);
    win.fisheye.canvas = Some(FisheyeCanvas::new_configured(dpi, work, None, 1.0)?);

    // 1. 渲染首帧，确认鱼眼画布按贴左全高默认沉浸尺寸建立，且空白背景 100% 透明（alpha == 0）。
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.style, DesktopLyricsStyle::LeftFisheye);
    assert!(win.fisheye.canvas.is_some() && win.canvas.is_none());
    let immersive_size = win.fisheye.canvas.as_ref().unwrap().size;
    assert_eq!(immersive_size.cy, work.bottom - work.top);
    assert!(matches!(win.timer_ms, 32 | contrast::IDLE_MS));
    {
        let c = win.fisheye.canvas.as_ref().unwrap();
        let _ = unsafe { windows::Win32::Graphics::Gdi::GdiFlush() };
        let blank = unsafe { c.buffer.pixel(12, c.size.cy - 40) }.unwrap();
        assert_eq!(blank >> 24, 0, "常态空白背景必须 100% 全透明，实际 alpha={}", blank >> 24);
    }

    // 1b. 验证悬停态（hover=1.0）下只在顶部绘制紧凑工具条，正文下方空白区依然 100% 透明无暗色大底板。
    {
        let snap = win.fisheye.state.sync(&m, Instant::now());
        let hover_frame = crate::desktop::render::Frame { hover: 1.0, ..win.frame };
        let c = win.fisheye.canvas.as_mut().unwrap();
        c.present(win.hwnd, POINT::default(), &hover_frame, &snap)?;
        let _ = unsafe { windows::Win32::Graphics::Gdi::GdiFlush() };
        let blank_hover = unsafe { c.buffer.pixel(12, c.size.cy - 40) }.unwrap();
        assert_eq!(blank_hover >> 24, 0, "悬停态空白背景不得出现暗色大底板，实际 alpha={}", blank_hover >> 24);
        let top_pill = unsafe { c.buffer.pixel(c.size.cx / 2, (22 * dpi as i32) / 96) }.unwrap();
        assert!(top_pill >> 24 > 100, "悬停态顶部紧凑工具条应清晰可见");
    }
    win.redraw = true;
    win.update(&m, false, 0, 0, false, false, false)?;
    let first_present = win.clock;

    // 2. 暂停静息态再次调用 update 不得重复呈帧（严格零无用重绘）。
    std::thread::sleep(Duration::from_millis(40));
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.clock, first_present, "暂停静息态不应重复呈帧");

    // 3. 缩放到自定义小尺寸后画布无缝重配，点击自适应放大后恢复占满左半屏。
    m.shell.prefs.desktop_fisheye_size = Some((360, 260));
    win.update(&m, false, 0, 0, false, false, false)?;
    let custom_size = win.fisheye.canvas.as_ref().unwrap().size;
    assert!(custom_size.cx < immersive_size.cx || custom_size.cy < immersive_size.cy);
    win.fit_fisheye_left_half(&mut m);
    assert_eq!(m.shell.prefs.desktop_fisheye_size, None);
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.fisheye.canvas.as_ref().unwrap().size, immersive_size);

    // 4. 播放中切到下一段应启动 16ms 弹性切行动画，并在随后暂停时立即收敛停稳。
    m.media.playing = true;
    m.media.position = 4.5;
    win.update(&m, false, 0, 0, false, false, false)?;
    assert!(win.clock > first_present);
    assert_eq!(win.timer_ms, 16);

    m.media.playing = false;
    win.update(&m, false, 0, 0, false, false, false)?;
    let paused_present = win.clock;
    assert!(matches!(win.timer_ms, 32 | contrast::IDLE_MS));
    std::thread::sleep(Duration::from_millis(40));
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.clock, paused_present);

    // 5. 运行期无缝切回经典居中模式，释放鱼眼画布并恢复经典画布。
    m.shell.prefs.desktop_style = DesktopLyricsStyle::Classic;
    win.sync_style(DesktopLyricsStyle::Classic, None);
    let (c_work, c_dpi) = monitor_work_and_dpi(win.anchor);
    win.canvas = Some(crate::desktop::render::Canvas::new(
        c_dpi,
        crate::desktop::layout::width_limit(c_work, c_dpi),
    )?);
    win.update(&m, false, 0, 0, false, false, false)?;
    assert_eq!(win.style, DesktopLyricsStyle::Classic);
    assert!(win.canvas.is_some());
    assert!(win.fisheye.canvas.is_none());
    Ok(())
}
