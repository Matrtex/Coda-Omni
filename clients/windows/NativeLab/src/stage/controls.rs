// 正在播放舞台左栏：封面淡入、标题操作、音质胶囊、五键播控、音量条与底栏模式切换。
use super::{layout::StageLayout, theme::Theme};
use crate::{
    interactions::{scaled, Kind},
    media::PlayMode,
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Panel},
    slider::{self, Style},
    view::time,
    widgets::circle_button,
};
use windows::core::Result;

pub(super) fn repeat_glyph(mode: PlayMode) -> &'static str {
    match mode {
        PlayMode::RepeatOne => "\u{e8ed}",
        PlayMode::Sequence => "\u{e8ab}",
        PlayMode::RepeatAll | PlayMode::Shuffle => "\u{e8ee}",
    }
}

pub(super) fn quality_badge_text(m: &Model, remote: bool) -> String {
    if !remote {
        return "本地播放".into();
    }
    let current_id = if !m.online.current_quality_id.is_empty() {
        m.online.current_quality_id.as_str()
    } else {
        m.preferred_quality()
    };
    if !current_id.is_empty() {
        if let Some(opt) = m
            .online
            .quality_options
            .iter()
            .find(|o| o.id == current_id && !o.label.is_empty())
        {
            return opt.label.clone();
        }
        return current_id.to_owned();
    }
    "自动音质".into()
}

pub(super) fn has_quality_menu(m: &Model, remote: bool) -> bool {
    remote && m.online.supports_quality_switch && !m.online.qualities.is_empty()
}

pub(super) fn comment_badge_text(count: usize) -> Option<String> {
    if count == 0 {
        None
    } else if count > 999 {
        Some("999+".into())
    } else {
        Some(count.to_string())
    }
}

pub(super) fn render_left_column(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    id: usize,
    current: bool,
    h: f32,
) -> Result<()> {
    let light = theme.light;
    let ink = theme.ink;
    let hover_tint = if light { 0x141620 } else { 0xffffff };
    let cover = layout.cover;
    let side = layout.side;

    // 阴影色板的原始透明度为 50/255，投影不透明度 0.52，深度 18。
    for i in 0..12 {
        let d = i as f32 * 3.0;
        p.fill(
            rect(
                cover.left - d,
                cover.top + 18. - d,
                side + 2. * d,
                side + 2. * d,
            ),
            16. + d,
            0,
            0.016 * (-0.5 * (d / 16.).powi(2)).exp(),
        );
    }
    let has_cover = m.demo() || p.albums.bitmap(id, false).is_some();
    super::theme::sleeve(p, cover, if current { m.info(id).0 } else { "" })?;
    if !has_cover {
        p.text("\u{e8d6}", cover, 62., Icon, 0xffffff, 54. / 255.)?;
    }
    if current && m.crossfade < 1. {
        super::history(p, m, cover, 16., false)?;
    }
    if has_cover {
        p.image(id, cover, 16., false, m.crossfade)?;
    }
    if current {
        m.register(cover, Action::Toggle);
    }

    // 标题、歌手专辑、红心与睡眠定时。
    let top = layout.top;
    let x = layout.x;
    let right = layout.right;
    let span = layout.span;
    let (title, artist) = m.info(id);
    let sub_text = m
        .media
        .tracks
        .get(id)
        .filter(|t| !t.album.is_empty() && !t.artist.is_empty())
        .map(|t| format!("{} · {}", t.artist, t.album))
        .unwrap_or_else(|| artist.to_owned());
    let has_artist = m
        .media
        .tracks
        .get(id)
        .is_some_and(|t| !t.artist.trim().is_empty());
    let subtitle = rect(x, top + 29., (span - 75.).max(1.), 22.);
    p.text(
        title,
        rect(x, top, (span - 75.).max(1.), 28.),
        20.,
        Bold,
        ink,
        theme.primary,
    )?;
    if has_artist {
        let artist_action = Action::Do(Cmd::Go(Page::Artist(id)));
        let (_, sub_hover, sub_press) = m.effect(Kind::Button, artist_action, subtitle);
        let sub_alpha = (theme.secondary + 0.22 * sub_hover - 0.14 * sub_press).clamp(0., 1.);
        p.text(
            &sub_text,
            subtitle,
            13.5,
            Text,
            if sub_hover > 0.25 { ink } else { theme.sub },
            sub_alpha,
        )?;
        m.register(subtitle, artist_action);
    } else {
        p.text(&sub_text, subtitle, 13.5, Text, theme.sub, theme.secondary)?;
    }
    if current {
        let liked = m.media.favorites.contains(&id);
        let (heart_col, heart_a) = if liked {
            (0xfa2d48, 1.)
        } else if light {
            (0x181b26, 136. / 255.)
        } else {
            (0xffffff, 144. / 255.)
        };
        circle_button(
            p,
            m,
            Action::Do(Cmd::Favorite(id)),
            rect(right - 70., top + 7., 34., 34.),
            "\u{eb51}",
            heart_col,
            heart_a,
            17.5,
            hover_tint,
            light,
        )?;
    }
    let sleep_rect = rect(right - 34., top + 7., 34., 34.);
    let sleep_on = m.media.sleep_left() > 0;
    let active_bg = if light { 24. / 255. } else { 40. / 255. };
    stage_circle_button(
        p,
        m,
        Action::Do(Cmd::Pop(Panel::Sleep)),
        sleep_rect,
        "\u{e9d2}",
        if sleep_on { ink } else { theme.sub },
        if sleep_on {
            theme.primary
        } else {
            theme.secondary
        },
        16.,
        hover_tint,
        ink,
        if sleep_on { active_bg } else { 0. },
        light,
    )?;

    // 进度条、双端时间与音质切换胶囊。
    if current {
        slider::draw(p, m, rect(x, top + 61., span, 22.), Style::Stage, light)?;
    } else {
        p.fill(rect(x, top + 70., span, 4.), 2., ink, 0.14);
    }
    p.text(
        &time(m.time()),
        rect(x, top + 85., 54., 22.),
        11.5,
        Text,
        theme.muted,
        theme.small,
    )?;
    let dur_label = time(m.duration());
    p.text(
        &dur_label,
        layout.duration_rect(&dur_label),
        11.5,
        Text,
        theme.muted,
        theme.small,
    )?;
    let remote = m.shell.streams.contains_key(&id);
    if current {
        let can_pick = has_quality_menu(m, remote);
        let quality_text = quality_badge_text(m, remote);
        let text_w = (quality_text.chars().count() as f32 * 9.5 + 22.).clamp(66., 136.);
        let quality_w = text_w + if can_pick { 14. } else { 0. };
        let quality = layout.quality_badge(quality_w);
        let quality_action = Action::Do(Cmd::Pop(Panel::Quality));
        let (visual, q_hover, q_press) = if can_pick {
            let (_, h, pr) = m.effect(Kind::Quality, quality_action, quality);
            (scaled(quality, 1. + 0.07 * h - 0.06 * pr, 0.), h, pr)
        } else {
            (quality, 0., 0.)
        };
        p.fill(
            visual,
            9.,
            ink,
            (theme.badge + 0.055 * q_hover + 0.04 * q_press).min(0.45),
        );
        p.text(
            &quality_text,
            Rect {
                right: visual.right - if can_pick { 13. } else { 0. },
                ..visual
            },
            10.5,
            Center,
            ink,
            theme.primary,
        )?;
        if can_pick {
            let chevron = if m.shell.panel == Some(Panel::Quality) {
                "\u{e70e}"
            } else {
                "\u{e70d}"
            };
            p.text(
                chevron,
                rect(visual.right - 18., visual.top + 0.5, 10., 20.),
                9.5,
                Icon,
                theme.sub,
                theme.secondary,
            )?;
            m.register(quality, quality_action);
        }
    }

    // 五键播控：随机、上一首、播放/暂停、下一首、循环/顺序。
    let center = layout.transport_y;
    let step = layout.transport_step;
    let play = if m.playing() { "\u{e769}" } else { "\u{e768}" };
    for (dx, a, glyph, size, hit) in [
        (-step, Action::Step(-1), "\u{e892}", 21., 46.),
        (0., Action::Toggle, play, 30., 56.),
        (step, Action::Step(1), "\u{e893}", 21., 46.),
    ] {
        if !current && a != Action::Toggle {
            continue;
        }
        let hit = f32::min(hit, step);
        circle_button(
            p,
            m,
            a,
            rect(layout.cx + dx - hit / 2., center - hit / 2., hit, hit),
            glyph,
            ink,
            theme.primary,
            size,
            hover_tint,
            light,
        )?;
    }
    let mode = m.media.mode;
    let edge = layout.transport_edge;
    let (active_col, active_a) = if light {
        (0x3a3a3c, 220. / 255.)
    } else {
        (0xffffff, 1.)
    };
    let (idle_col, idle_a) = if light {
        (0x58585e, 142. / 255.)
    } else {
        (0xffffff, 150. / 255.)
    };
    for (pos, cmd, glyph, active) in [
        (
            layout.cx - edge,
            Cmd::Shuffle,
            "\u{e8b1}",
            mode == PlayMode::Shuffle,
        ),
        (
            layout.cx + edge,
            Cmd::Mode,
            repeat_glyph(mode),
            matches!(mode, PlayMode::RepeatOne | PlayMode::RepeatAll),
        ),
    ] {
        let face = rect(pos - 18., center - 18., 36., 36.);
        stage_circle_button(
            p,
            m,
            Action::Do(cmd),
            face,
            glyph,
            if active { active_col } else { idle_col },
            if active { active_a } else { idle_a },
            16.,
            hover_tint,
            ink,
            if active { active_bg } else { 0. },
            light,
        )?;
    }

    // 音量条与左右扬声器图标。
    let vol = layout.volume_bar;
    circle_button(
        p,
        m,
        Action::Do(Cmd::Mute),
        rect(x - 5., vol.top - 3., 27., 28.),
        if m.media.volume() > 0.001 {
            "\u{e992}"
        } else {
            "\u{e74f}"
        },
        theme.muted,
        theme.small,
        13.,
        hover_tint,
        light,
    )?;
    p.text(
        "\u{e995}",
        rect(right - 16., vol.top, 16., 22.),
        15.,
        Icon,
        theme.muted,
        theme.small,
    )?;
    slider::draw(p, m, vol, Style::Volume, light)?;

    // 左栏底部工具带：平台来源 + 评论（含数量角标）、队列、同步歌词三态切换。
    let platform = m
        .shell
        .streams
        .get(&id)
        .and_then(|s| m.online.plugins.iter().find(|p| p.id == s.source))
        .map_or(
            if !current {
                "Coda-Omni"
            } else if remote {
                "在线音乐"
            } else {
                "本地音乐"
            },
            |p| p.name.as_str(),
        );
    p.text(
        platform,
        rect(x, h - 66., (span - 134.).max(1.), 32.),
        12.,
        Text,
        theme.muted,
        theme.small,
    )?;
    let comments_open = m.shell.panel == Some(Panel::Comments) && !m.shell.leaving;
    let queue_open = m.shell.panel == Some(Panel::Queue) && !m.shell.leaving;
    let lyrics_active = !comments_open && !queue_open;
    let panel_fade = m.shell.fade.v.clamp(0., 1.);
    let active_weight = |panel: Panel| -> f32 {
        if m.shell.panel != Some(panel) {
            0.
        } else if m.shell.leaving {
            panel_fade
        } else {
            0.25 + 0.75 * panel_fade
        }
    };
    let comments_w = active_weight(Panel::Comments);
    let queue_w = active_weight(Panel::Queue);
    let lyrics_w = if matches!(m.shell.panel, Some(Panel::Comments | Panel::Queue)) {
        if m.shell.leaving {
            (1. - panel_fade).clamp(0., 1.)
        } else {
            (1. - comments_w.max(queue_w)).clamp(0., 1.)
        }
    } else {
        1.
    };
    let mode_buttons = [
        (
            right - 124.,
            "\u{e90a}",
            Cmd::Pop(Panel::Comments),
            comments_open,
            comments_w,
            current,
        ),
        (
            right - 74.,
            "\u{e8fd}",
            Cmd::Pop(Panel::Queue),
            queue_open,
            queue_w,
            true,
        ),
        (
            right - 34.,
            "\u{e8f0}",
            if comments_open || queue_open {
                Cmd::Dismiss
            } else {
                Cmd::Block
            },
            lyrics_active,
            lyrics_w,
            true,
        ),
    ];
    for (idx, (pos, glyph, c, active, weight, visible)) in mode_buttons.into_iter().enumerate() {
        if !visible {
            continue;
        }
        let face = rect(pos, h - 66., 34., 32.);
        stage_circle_button(
            p,
            m,
            Action::Do(c),
            face,
            glyph,
            if active { ink } else { theme.sub },
            if active {
                theme.primary
            } else {
                theme.secondary
            },
            16.,
            hover_tint,
            ink,
            active_bg * weight,
            light,
        )?;
        if idx == 0 {
            if let Some(badge) = comment_badge_text(
                m.online
                    .comment_total
                    .saturating_add(m.online.local_notes.len()),
            ) {
                let bw = (badge.len() as f32 * 5.6 + 10.).max(18.);
                let br = rect(face.right - 6., face.top - 5., bw, 14.);
                p.fill(br, 7., ink, theme.badge);
                p.text(&badge, br, 9., CenterBold, ink, theme.primary)?;
            }
        }
    }
    Ok(())
}

/// 舞台圆角图标键：将激活底色、悬停微提亮与按压回缩合入单次弹性变换。
#[allow(clippy::too_many_arguments)]
fn stage_circle_button(
    p: &Paint,
    m: &mut Model,
    action: Action,
    r: Rect,
    glyph: &str,
    color: u32,
    alpha: f32,
    size: f32,
    hover_tint: u32,
    active_tint: u32,
    active_alpha: f32,
    light: bool,
) -> Result<()> {
    m.register(r, action);
    let (_, hover, press) = m.effect(Kind::Button, action, r);
    let scale = 1. + 0.11 * hover - 0.10 * press;
    let face = scaled(r, scale, 0.);
    let radius = (face.bottom - face.top) * 0.5;
    if active_alpha > 0.001 {
        p.fill(face, radius, active_tint, active_alpha);
    }
    if hover > 0.001 || press > 0.001 {
        let base_hover = if light { 0.055 } else { 0.085 };
        let feedback = (base_hover * hover + 0.06 * press) * alpha.max(0.65);
        p.fill(face, radius, hover_tint, feedback);
    }
    p.text(
        glyph,
        face,
        size * scale,
        Icon,
        color,
        (alpha + 0.12 * hover).min(1.),
    )
}
