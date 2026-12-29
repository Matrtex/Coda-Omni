// 播放大屏液态玻璃水珠内部面板绘制：音源/音质目录、垂直音量液柱与聚合工具面板。
use super::controls::{comment_badge_text, play_mode_glyph};
use crate::{
    glass,
    interactions::{scaled, Kind},
    media::PlayMode,
    model::{Action, Model},
    paint::{Font::*, *},
    panel::{build_quality_rows, quality_source_name},
    shell::{Cmd, Panel},
};
use windows::core::Result;

pub(super) fn render_quality_droplet(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    light: bool,
    dot_col: u32,
    interactive: bool,
) -> Result<Option<(Rect, String)>> {
    let (fg, fg_a) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let src = quality_source_name(m).unwrap_or("在线音乐");
    p.fill(rect(r.left + 12., r.top + 15.5, 6.5, 6.5), 3.25, dot_col, 1.);
    p.text(
        src,
        rect(r.left + 23., r.top + 8., (r.right - r.left - 84.).max(1.), 20.),
        11.,
        Bold,
        fg,
        fg_a,
    )?;
    p.text(
        "播放音质",
        rect(r.right - 64., r.top + 8., 52., 20.),
        10.5,
        Center,
        sub,
        sub_a,
    )?;
    p.fill(
        rect(r.left + 10., r.top + 32., (r.right - r.left - 20.).max(1.), 0.7),
        0.,
        fg,
        if light { 0.09 } else { 0.12 },
    );

    let start = r.top + 37.;
    let clip = rect(r.left, start, r.right - r.left, (r.bottom - start - 6.).max(1.));
    let rows = build_quality_rows(m);
    if rows.is_empty() {
        p.text(
            "正在获取音质...",
            rect(r.left + 12., start + 6., (r.right - r.left - 24.).max(1.), 24.),
            11.5,
            Center,
            sub,
            sub_a,
        )?;
        m.shell.droplet.scroll_limit = 0.;
        return Ok(None);
    }
    p.clip(clip);
    let cursor = m.hotspots.len();
    let x = r.left + 7.;
    let w = (r.right - r.left - 14.).max(1.);
    let mut t = start - m.shell.droplet.scroll;
    let mut hovered_tip = None;
    for item in rows {
        let row = rect(x, t, w, 29.);
        if row.bottom > clip.top && row.top < clip.bottom {
            let can_click = item.cmd_index.is_some();
            let opacity = if can_click || item.selected { 1. } else { 0.45 };
            let (face, hover, press) = if interactive {
                if let Some(cmd_idx) = item.cmd_index {
                    let (_, h, pr) = m.effect(Kind::Row, Action::Do(Cmd::Quality(cmd_idx)), row);
                    (scaled(row, 1. - 0.015 * pr, 0.), h, pr)
                } else {
                    (row, 0., 0.)
                }
            } else {
                (row, 0., 0.)
            };
            if item.selected {
                p.fill(
                    face,
                    10.,
                    fg,
                    (if light { 0.09 } else { 0.14 }) + 0.04 * hover + 0.03 * press,
                );
            } else if can_click && (hover > 0.001 || press > 0.001) {
                p.fill(
                    face,
                    10.,
                    fg,
                    (if light { 0.055 } else { 0.085 }) * hover + 0.045 * press,
                );
            }
            let text_x = if item.selected {
                p.fill(
                    rect(face.left + 10., face.top + 11.75, 5.5, 5.5),
                    2.75,
                    fg,
                    fg_a * opacity,
                );
                face.left + 23.
            } else {
                face.left + 10.
            };
            let right_w = if item.right.is_empty() {
                0.
            } else {
                (item.right.chars().count() as f32 * 7.8 + 8.).min(86.)
            };
            p.text(
                &item.label,
                rect(
                    text_x,
                    face.top,
                    (face.right - text_x - right_w - 8.).max(1.),
                    29.,
                ),
                12.,
                if item.selected { Bold } else { Text },
                fg,
                fg_a * opacity,
            )?;
            if !item.right.is_empty() {
                p.text(
                    &item.right,
                    rect(face.right - right_w - 8., face.top, right_w, 29.),
                    10.,
                    Center,
                    sub,
                    sub_a * opacity,
                )?;
            }
            if interactive {
                if let Some(cmd_idx) = item.cmd_index {
                    m.register(row, Action::Do(Cmd::Quality(cmd_idx)));
                } else {
                    m.register(row, Action::Do(Cmd::Block));
                    let visible = Rect {
                        top: row.top.max(clip.top),
                        bottom: row.bottom.min(clip.bottom),
                        ..row
                    };
                    if visible.bottom > visible.top
                        && inside(visible, m.cursor.0, m.cursor.1)
                        && !item.tooltip.is_empty()
                    {
                        hovered_tip = Some((visible, item.tooltip));
                    }
                }
            }
        }
        t += 31.;
    }
    let mut keep = cursor;
    for idx in cursor..m.hotspots.len() {
        let (mut hit, action) = m.hotspots[idx];
        hit.top = hit.top.max(clip.top);
        hit.bottom = hit.bottom.min(clip.bottom);
        if hit.bottom > hit.top {
            m.hotspots[keep] = (hit, action);
            keep += 1;
        }
    }
    m.hotspots.truncate(keep);
    m.shell.droplet.scroll_limit = (t + m.shell.droplet.scroll - clip.bottom).max(0.);
    m.shell.droplet.scroll_to = m.shell.droplet.scroll_to.min(m.shell.droplet.scroll_limit);
    p.unclip();
    Ok(hovered_tip)
}

pub(super) fn render_volume_droplet(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    light: bool,
    interactive: bool,
) -> Result<()> {
    let (fg, fg_a) = glass::ink(light, false);
    let vol = m.media.volume().clamp(0., 1.);
    let pct = format!("{:.0}%", vol * 100.);
    p.text(
        &pct,
        rect(r.left, r.top + 8., r.right - r.left, 20.),
        10.5,
        CenterBold,
        fg,
        fg_a,
    )?;

    let cx = (r.left + r.right) * 0.5;
    let track_top = r.top + 34.;
    let track_h = (r.bottom - track_top - 14.).max(24.);
    let hit = rect(cx - 17., track_top - 4., 34., track_h + 8.);
    if interactive {
        m.register(hit, Action::Volume);
    }
    let hover = m.shell.volume.v;
    let drag = m.shell.expansion.v;
    let track_w = 7.0 + 1.5 * hover + 1.0 * drag;
    let rail_alpha = if light { 0.14 } else { 0.22 };
    let rail = rect(cx - track_w * 0.5, track_top, track_w, track_h);
    p.fill(rail, track_w * 0.5, fg, rail_alpha);

    let fill_h = (track_h * vol).clamp(0., track_h);
    if fill_h > 0.5 {
        p.fill(
            rect(cx - track_w * 0.5, rail.bottom - fill_h, track_w, fill_h),
            track_w * 0.5,
            fg,
            fg_a,
        );
    }
    if hover > 0.05 || drag > 0.05 {
        let knob_r = (5.5 + 1.2 * drag) * hover.max(drag);
        let ky = (rail.bottom - fill_h).clamp(rail.top + knob_r, rail.bottom - knob_r);
        p.fill(
            rect(cx - knob_r, ky - knob_r, knob_r * 2., knob_r * 2.),
            knob_r,
            if light { 0xffffff } else { 0xf4f7ff },
            0.94,
        );
    }
    Ok(())
}

pub(super) fn render_tools_droplet(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    light: bool,
    current: bool,
    interactive: bool,
) -> Result<()> {
    let (fg, fg_a) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let pad = 12.;
    let inner_w = (r.right - r.left - pad * 2.).max(1.);
    let x0 = r.left + pad;

    let comments_open = m.shell.panel == Some(Panel::Comments) && !m.shell.leaving;
    let queue_open = m.shell.panel == Some(Panel::Queue) && !m.shell.leaving;
    let lyrics_active = !comments_open && !queue_open;
    let desktop_on = m.shell.prefs.desktop;
    let comment_badge = comment_badge_text(
        m.online
            .comment_total
            .saturating_add(m.online.local_notes.len()),
    );

    let tile_y = r.top + 12.;
    let tile_h = 54.;
    let tile_gap = 6.;
    let tile_w = (inner_w - tile_gap * 3.) / 4.;
    let tiles = [
        ("歌词", "\u{e8f0}", Cmd::StageView(0), lyrics_active, true, false, None),
        ("队列", "\u{e8fd}", Cmd::StageView(1), queue_open, true, false, None),
        (
            "评论",
            "\u{e90a}",
            Cmd::StageView(2),
            comments_open,
            current,
            false,
            comment_badge,
        ),
        ("桌词", "词", Cmd::Desktop, desktop_on, true, true, None),
    ];
    for (idx, (label, glyph, cmd, active, enabled, text_glyph, badge)) in
        tiles.into_iter().enumerate()
    {
        let tile = rect(x0 + idx as f32 * (tile_w + tile_gap), tile_y, tile_w, tile_h);
        let action = Action::Do(cmd);
        let (face, hover, press) = if interactive && enabled {
            let (_, h, pr) = m.effect(Kind::Button, action, tile);
            (scaled(tile, 1. + 0.03 * h - 0.05 * pr, 0.), h, pr)
        } else {
            (tile, 0., 0.)
        };
        let idle_a = if light { 0.055 } else { 0.075 };
        let active_a = if light { 0.12 } else { 0.18 };
        let bg_a = if active {
            active_a + 0.04 * hover + 0.03 * press
        } else {
            idle_a + (if light { 0.055 } else { 0.075 }) * hover + 0.04 * press
        };
        let dim = if enabled { 1. } else { 0.42 };
        p.fill(face, 12., fg, bg_a * dim);
        if active {
            p.edge(face, 12., fg, if light { 0.14 } else { 0.22 });
        }
        let icon_col = if active || hover > 0.3 { fg } else { sub };
        let icon_a = if active { fg_a } else { sub_a } * dim;
        p.text(
            glyph,
            rect(face.left, face.top + 8., face.right - face.left, 20.),
            if text_glyph { 13.5 } else { 15. },
            if text_glyph { CenterBold } else { Icon },
            icon_col,
            icon_a,
        )?;
        p.text(
            label,
            rect(face.left, face.top + 31., face.right - face.left, 16.),
            10.5,
            if active { CenterBold } else { Center },
            icon_col,
            icon_a,
        )?;
        if let Some(b) = badge {
            let text_w: f32 = b
                .chars()
                .map(|c| if c.is_ascii() { 5.2 } else { 8.4 })
                .sum();
            let pill_w = (text_w + 8.).clamp(16., (face.right - face.left - 6.).max(16.));
            let pill = rect(face.right - pill_w - 3., face.top + 3., pill_w, 13.5);
            let pill_bg = if active { fg } else { 0x5e9eff };
            let pill_a = if active {
                if light { 0.16 } else { 0.24 }
            } else if light {
                0.15
            } else {
                0.24
            };
            p.fill(pill, 6.75, pill_bg, pill_a * dim);
            p.text(
                &b,
                pill,
                8.2,
                CenterBold,
                if active { fg } else if light { 0x1e5fd6 } else { 0xd8e8ff },
                0.95 * dim,
            )?;
        }
        if interactive && enabled {
            m.register(tile, action);
        }
    }

    let div_y = tile_y + tile_h + 10.;
    p.fill(
        rect(x0, div_y, inner_w, 0.7),
        0.,
        fg,
        if light { 0.09 } else { 0.12 },
    );

    let row_y = div_y + 10.;
    let chip_h = 28.;
    let mode = m.media.mode;
    let off_right = r.right - pad;
    let has_offset = m.shell.prefs.offset != 0;
    let offset_w = if has_offset { 42. } else { 0. };
    let mode_w = (off_right - 114. - offset_w - 10. - x0).max(94.);
    draw_tool_chip(
        p,
        m,
        rect(x0, row_y, mode_w, chip_h),
        Some(play_mode_glyph(mode)),
        mode.label(),
        Cmd::Mode,
        play_mode_chip_active(mode),
        light,
        interactive,
    )?;
    if has_offset {
        let off = m.shell.prefs.offset as f32 * 0.5;
        p.text(
            &format!("{off:+.1}s"),
            rect(off_right - 114. - offset_w, row_y, offset_w - 2., chip_h),
            10.,
            Center,
            fg,
            fg_a * 0.82,
        )?;
    }

    draw_tool_chip(
        p,
        m,
        rect(off_right - 114., row_y, 54., chip_h),
        None,
        "−0.5s",
        Cmd::Offset(-1),
        false,
        light,
        interactive,
    )?;
    draw_tool_chip(
        p,
        m,
        rect(off_right - 54., row_y, 54., chip_h),
        None,
        "+0.5s",
        Cmd::Offset(1),
        false,
        light,
        interactive,
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn draw_tool_chip(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    glyph: Option<&str>,
    label: &str,
    cmd: Cmd,
    active: bool,
    light: bool,
    interactive: bool,
) -> Result<()> {
    let (fg, fg_a) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let action = Action::Do(cmd);
    let (face, hover, press) = if interactive {
        let (_, h, pr) = m.effect(Kind::Button, action, r);
        (scaled(r, 1. + 0.03 * h - 0.05 * pr, 0.), h, pr)
    } else {
        (r, 0., 0.)
    };
    let bg_a = if active {
        (if light { 0.12 } else { 0.18 }) + 0.04 * hover + 0.03 * press
    } else {
        (if light { 0.055 } else { 0.075 })
            + (if light { 0.055 } else { 0.075 }) * hover
            + 0.04 * press
    };
    let rad = (face.bottom - face.top) * 0.5;
    p.fill(face, rad, fg, bg_a);
    let col = if active || hover > 0.3 { fg } else { sub };
    let alpha = if active { fg_a } else { sub_a };
    if let Some(icon) = glyph {
        let text_w: f32 = label
            .chars()
            .map(|ch| if ch.is_ascii() { 6.2 } else { 11. })
            .sum();
        let pair_w = 13. + 5. + text_w;
        let start_x = ((face.left + face.right - pair_w) * 0.5).max(face.left + 10.);
        p.text(
            icon,
            rect(start_x, face.top, 13., face.bottom - face.top),
            11.5,
            Icon,
            col,
            alpha,
        )?;
        p.text(
            label,
            rect(
                start_x + 18.,
                face.top,
                (face.right - start_x - 24.).max(1.),
                face.bottom - face.top,
            ),
            11.,
            if active { Bold } else { Text },
            col,
            alpha,
        )?;
    } else {
        p.text(
            label,
            face,
            10.5,
            if active { CenterBold } else { Center },
            col,
            alpha,
        )?;
    }
    if interactive {
        m.register(r, action);
    }
    Ok(())
}

/// 舞台工具水珠内四种播放模式统一使用中性按钮底色（与右侧 −0.5s / +0.5s 视觉完全一致）。
pub(super) fn play_mode_chip_active(_mode: PlayMode) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_tools_play_mode_chip_uses_uniform_neutral_surface_across_all_modes() {
        for mode in [
            PlayMode::Sequence,
            PlayMode::RepeatAll,
            PlayMode::Shuffle,
            PlayMode::RepeatOne,
        ] {
            assert!(!play_mode_chip_active(mode));
        }
    }
}
