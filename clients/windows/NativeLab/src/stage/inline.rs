// 主舞台右栏内联调度、共享滚动羽化辅助与虚拟化播放列表视图。
use super::{inline_comments, layout::StageLayout, theme::Theme};
use crate::{
    glyphs,
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Panel},
    view::time,
    widgets::circle_button,
};
use std::mem::ManuallyDrop;
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};

/// 判断评论或播放列表是否由主舞台右栏内联承载，非舞台浮动播放条继续使用独立玻璃抽屉。
pub(crate) fn inline_panel(m: &Model) -> Option<Panel> {
    match m.shell.panel {
        Some(p @ (Panel::Comments | Panel::Queue))
            if m.stage.open
                || (m.stage.frame.opacity > 0.001 && (m.shell.leaving || p == Panel::Comments)) =>
        {
            Some(p)
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_right_panel(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    panel: Panel,
    current: bool,
    h: f32,
    opacity: f32,
    dy: f32,
    interactive: bool,
) -> Result<()> {
    let opacity = opacity.clamp(0., 1.);
    if opacity <= 0.001 && !interactive {
        return Ok(());
    }
    let col = layout.right_column(h);
    let shifted = Rect {
        left: col.left,
        top: col.top + dy,
        right: col.right,
        bottom: col.bottom + dy,
    };
    let layer_alpha = if interactive {
        opacity.max(0.002)
    } else {
        opacity
    };
    let needs_layer = layer_alpha < 0.999;
    if needs_layer {
        p.layer(shifted, 0., layer_alpha)?;
    }
    let res = match panel {
        Panel::Comments => {
            inline_comments::render_comments(p, m, shifted, theme, current, interactive)
        }
        Panel::Queue => render_queue(p, m, shifted, theme, interactive),
        _ => Ok(()),
    };
    if needs_layer {
        p.pop();
    }
    res
}

fn render_queue(
    p: &Paint,
    m: &mut Model,
    col: Rect,
    theme: Theme,
    interactive: bool,
) -> Result<()> {
    let x = col.left + 4.;
    let w = (col.right - col.left - 8.).max(1.);
    let header_y = col.top + 6.;
    let n = m.media.queue.len();
    let hover_tint = if theme.light { 0x141620 } else { 0xffffff };

    // 1. 顶栏：播放列表标题、曲目数、播放模式切换与清空按钮。
    p.text(
        "播放列表",
        rect(x, header_y, 92., 30.),
        20.,
        Bold,
        theme.ink,
        theme.primary,
    )?;
    if n > 0 {
        p.text(
            &format!("{n} 首"),
            rect(x + 92., header_y + 3., 68., 26.),
            12.,
            Text,
            theme.muted,
            theme.small,
        )?;
        stage_pill_button(
            p,
            m,
            rect(x + w - 142., header_y + 1., 78., 28.),
            m.media.mode.label(),
            Cmd::Mode,
            theme,
            interactive,
        )?;
        stage_pill_button(
            p,
            m,
            rect(x + w - 58., header_y + 1., 58., 28.),
            "清空",
            Cmd::Clear,
            theme,
            interactive,
        )?;
    }

    // 2. 虚拟化歌曲队列清单（对齐 QueueStagePanel，支持切歌、上移/下移与移除）。
    let list_top = col.top + 50.;
    let clip = rect(
        col.left,
        list_top,
        (col.right - col.left).max(1.),
        (col.bottom - list_top).max(1.),
    );
    if m.shell.scrolling.queue_focus && n > 0 {
        m.shell.scrolling.queue_focus = false;
        if let Some(target) = crate::model::scrolling::queue_focus_offset(
            &m.media.queue,
            m.index(),
            clip.bottom - clip.top,
            56.,
            16.,
        ) {
            m.shell.offset = target;
            m.shell.scroll_to = target;
            m.shell.scrolling.panel = Default::default();
        }
    }
    let cursor = m.hotspots.len();
    let mut t = list_top - m.shell.offset;

    p.clip(clip);
    let masked = push_bottom_fade_mask(p, clip)?;
    if n == 0 {
        let mid_y = list_top + ((clip.bottom - list_top - 168.) * 0.45).max(16.);
        let badge = rect(x + (w - 54.) * 0.5, mid_y, 54., 54.);
        p.fill(badge, 16., theme.ink, theme.surface);
        p.text("\u{e8d6}", badge, 24., Icon, theme.sub, theme.secondary)?;
        p.text(
            "播放列表暂无歌曲",
            rect(x, mid_y + 66., w, 24.),
            16.,
            CenterBold,
            theme.sub,
            theme.secondary,
        )?;
        p.text(
            "返回主页或搜索轻点任意曲目即可加入待播列表",
            rect(x, mid_y + 94., w, 22.),
            12.5,
            Center,
            theme.muted,
            theme.small,
        )?;
        stage_pill_button(
            p,
            m,
            rect(x + (w - 136.) * 0.5, mid_y + 128., 136., 34.),
            "去主页发现音乐",
            Cmd::Go(Page::Home),
            theme,
            interactive,
        )?;
    } else {
        let pitch = 56.;
        let row_w = (w - 10.).max(1.);
        let first = (m.shell.offset / pitch).floor().max(0.) as usize;
        let end = n.min(first + ((clip.bottom - list_top) / pitch).ceil() as usize + 2);
        let playing = m.playing();
        let phase = m.time();
        for j in first..end {
            let i = m.media.queue[j];
            let y = t + j as f32 * pitch;
            let row = rect(x, y, row_w, 52.);
            let row_action = Action::Do(Cmd::QueuePlay(i));
            let (_, row_hover, row_press) = if interactive {
                m.effect(Kind::Row, row_action, row)
            } else {
                (row, 0., 0.)
            };
            let face = scaled(row, 1. - 0.014 * row_press, 0.);
            let is_current = i == m.index();
            let pointer_over =
                interactive && (inside(row, m.cursor.0, m.cursor.1) || row_hover > 0.25);
            let bg_a = if is_current {
                (if theme.light { 0.095 } else { 0.125 }) + 0.045 * row_hover + 0.03 * row_press
            } else {
                theme.surface * (0.85 * row_hover + 0.55 * row_press)
            };
            if bg_a > 0.001 {
                p.fill(face, 10., theme.ink, bg_a);
            }
            if interactive {
                m.register(row, row_action);
            }
            let cover = rect(face.left + 6., face.top + 7., 38., 38.);
            p.image(i, cover, 8., false, 1.)?;
            if is_current {
                p.fill(cover, 8., 0x000000, 106. / 255.);
                glyphs::draw_wave_indicator(&p.dc, cover, playing, phase, rgba(0xffffff, 1.))?;
            }
            let (title, artist) = m.info(i);
            let sub_line = m
                .media
                .tracks
                .get(i)
                .filter(|tr| !tr.artist.is_empty() && !tr.album.is_empty())
                .map(|tr| format!("{} · {}", tr.artist, tr.album));
            let dur = m
                .media
                .tracks
                .get(i)
                .map(|tr| tr.duration as f32)
                .unwrap_or(0.);
            let trailing = if pointer_over { 104. } else { 74. };
            let text_w = (face.right - face.left - 54. - trailing).max(1.);
            p.text(
                title,
                rect(face.left + 54., face.top + 6., text_w, 20.),
                13.5,
                Bold,
                if is_current { 0xfa2d48 } else { theme.ink },
                if is_current { 1. } else { theme.primary },
            )?;
            p.text(
                sub_line.as_deref().unwrap_or(artist),
                rect(face.left + 54., face.top + 27., text_w, 18.),
                11.5,
                Text,
                theme.sub,
                theme.secondary,
            )?;
            if pointer_over {
                if j > 0 {
                    circle_button(
                        p,
                        m,
                        Action::Do(Cmd::Move(j, -1)),
                        rect(face.right - 90., face.top + 13., 26., 26.),
                        "\u{e70e}",
                        theme.sub,
                        theme.secondary,
                        11.,
                        hover_tint,
                        theme.light,
                    )?;
                }
                if j + 1 < n {
                    circle_button(
                        p,
                        m,
                        Action::Do(Cmd::Move(j, 1)),
                        rect(face.right - 62., face.top + 13., 26., 26.),
                        "\u{e70d}",
                        theme.sub,
                        theme.secondary,
                        11.,
                        hover_tint,
                        theme.light,
                    )?;
                }
            } else if dur > 0. {
                p.text(
                    &time(dur),
                    rect(face.right - 68., face.top + 14., 38., 24.),
                    11.5,
                    Center,
                    theme.muted,
                    theme.small,
                )?;
            }
            if interactive {
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Remove(i)),
                    rect(face.right - 30., face.top + 14., 24., 24.),
                    "\u{e711}",
                    theme.muted,
                    theme.small,
                    9.5,
                    hover_tint,
                    theme.light,
                )?;
            } else {
                p.text(
                    "\u{e711}",
                    rect(face.right - 30., face.top + 14., 24., 24.),
                    9.5,
                    Icon,
                    theme.muted,
                    theme.small,
                )?;
            }
        }
        t += n as f32 * pitch + 16.;
    }
    if masked {
        p.pop();
    }
    p.unclip();

    let limit = (t + m.shell.offset - clip.bottom).max(0.);
    m.shell.panel_limit = limit;
    m.shell.scroll_to = m.shell.scroll_to.min(limit);
    clamp_clipped_hotspots(&mut m.hotspots, cursor, clip);
    draw_overlay_scrollbar(p, m, clip, limit, theme, interactive);
    Ok(())
}

fn stage_pill_button(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    text: &str,
    cmd: Cmd,
    theme: Theme,
    interactive: bool,
) -> Result<()> {
    let action = Action::Do(cmd);
    let (_, hover, press) = if interactive {
        m.effect(Kind::Button, action, r)
    } else {
        (r, 0., 0.)
    };
    let face = scaled(r, 1. + 0.032 * hover - 0.065 * press, -hover);
    let radius = (face.bottom - face.top) * 0.5;
    p.fill(
        face,
        radius,
        theme.ink,
        theme.surface * (0.9 + 0.55 * hover + 0.45 * press),
    );
    p.text(
        text,
        face,
        11.5,
        Center,
        if hover > 0.3 { theme.ink } else { theme.sub },
        (theme.secondary + 0.22 * hover).min(1.),
    )?;
    if interactive {
        m.register(r, action);
    }
    Ok(())
}

pub(super) fn clamp_clipped_hotspots(
    hotspots: &mut Vec<(Rect, Action)>,
    cursor: usize,
    clip: Rect,
) {
    let mut keep = cursor;
    for idx in cursor..hotspots.len() {
        let (mut hit, action) = hotspots[idx];
        hit.top = hit.top.max(clip.top);
        hit.bottom = hit.bottom.min(clip.bottom);
        if hit.bottom > hit.top {
            hotspots[keep] = (hit, action);
            keep += 1;
        }
    }
    hotspots.truncate(keep);
}

pub(super) fn draw_overlay_scrollbar(
    p: &Paint,
    m: &mut Model,
    clip: Rect,
    limit: f32,
    theme: Theme,
    interactive: bool,
) {
    let offset = m.shell.offset;
    if limit <= 0.5 {
        return;
    }
    let track_h = (clip.bottom - clip.top - 16.).max(24.);
    let view_h = (clip.bottom - clip.top).max(1.);
    let thumb_h = (track_h * view_h / (view_h + limit)).clamp(28_f32.min(track_h), track_h);
    let ratio = (offset / limit).clamp(0., 1.);
    let y = clip.top + 4. + (track_h - thumb_h) * ratio;
    if interactive && track_h > thumb_h {
        m.shell.panel_thumb = Some(crate::view::ScrollThumb {
            travel: (track_h - thumb_h) * m.stage.frame.scale.max(0.1),
            limit,
        });
        m.register(
            rect(clip.right - 11., y, 14., thumb_h),
            Action::Do(Cmd::PanelThumb),
        );
    }
    p.fill(
        rect(clip.right - 5.5, y, 4., thumb_h),
        2.,
        theme.ink,
        if theme.light { 0.22 } else { 0.28 },
    );
}

/// 压入与 WPF CommentsScrollViewer.OpacityMask 一致的底部 10% 羽化遮罩层。
pub(super) fn push_bottom_fade_mask(p: &Paint, r: Rect) -> Result<bool> {
    if r.right <= r.left || r.bottom <= r.top {
        return Ok(false);
    }
    let stops_data =
        [(0.0, 1.0), (0.90, 1.0), (1.0, 0.0)].map(|(position, alpha)| D2D1_GRADIENT_STOP {
            position,
            color: rgba(0xffffff, alpha),
        });
    unsafe {
        let rt: &ID2D1RenderTarget = &p.dc;
        let stops =
            rt.CreateGradientStopCollection(&stops_data, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush: ID2D1Brush =
            p.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: r.left,
                        Y: r.top,
                    },
                    endPoint: Vector2 {
                        X: r.left,
                        Y: r.bottom,
                    },
                },
                None,
                &stops,
            )?
            .cast()?;
        let mut params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: r,
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(Some(brush)),
            maskTransform: Matrix3x2::identity(),
            ..Default::default()
        };
        p.dc.PushLayer(&params, None);
        ManuallyDrop::drop(&mut params.opacityBrush);
    }
    Ok(true)
}
