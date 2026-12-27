// 声源选择、动态音质与播放列表/评论等浮层内容绘制，对齐原生 WPF 布局与选中态。
use crate::{
    glass, glyphs,
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::Cmd,
    view::time,
    widgets::*,
};
use windows::core::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct QualityRow {
    pub label: String,
    pub right: String,
    pub selected: bool,
    pub cmd_index: Option<usize>,
}

/// 将在线插件返回的动态音质目录映射为可绘制项，保留不可用档位原因且严格对齐 Cmd::Quality 索引。
pub(crate) fn build_quality_rows(m: &Model) -> Vec<QualityRow> {
    let active_id = m.online.current_quality_id.trim();
    if !m.online.quality_options.is_empty() {
        return m
            .online
            .quality_options
            .iter()
            .map(|opt| {
                let cmd_index = (opt.available && opt.selectable)
                    .then(|| m.online.qualities.iter().position(|id| id == &opt.id))
                    .flatten();
                let selected = !active_id.is_empty() && opt.id.eq_ignore_ascii_case(active_id);
                let right = if selected && m.online.current_preview {
                    "当前试听".into()
                } else if cmd_index.is_none() && !opt.reason.is_empty() {
                    opt.reason.clone()
                } else if !opt.badge.is_empty() {
                    opt.badge.clone()
                } else if opt.requires_vip && opt.detail.is_empty() {
                    "需会员".into()
                } else {
                    opt.detail.clone()
                };
                QualityRow {
                    label: crate::stage::localized_quality_label(&opt.id, &opt.label).to_owned(),
                    right,
                    selected,
                    cmd_index,
                }
            })
            .collect();
    }
    let mut rows = Vec::with_capacity(m.online.qualities.len());
    for (i, id) in m.online.qualities.iter().enumerate() {
        rows.push(QualityRow {
            label: crate::stage::localized_quality_label(id, "").to_owned(),
            right: String::new(),
            selected: id.eq_ignore_ascii_case(active_id),
            cmd_index: Some(i),
        });
    }
    rows
}

pub(crate) fn quality_source_name(m: &Model) -> Option<&str> {
    let id = m.display_index();
    let stream = m.shell.streams.get(&id)?;
    m.online
        .plugins
        .iter()
        .find(|p| p.id == stream.source)
        .map(|p| p.name.as_str())
}

pub(super) fn render_sources_body(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    light: bool,
    t: &mut f32,
    start: f32,
) -> Result<()> {
    let (c, alpha) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let sel_tint = if light { 0x0f172a } else { 0xffffff };
    let sel_alpha = if light { 22. / 255. } else { 24. / 255. };
    let hover_alpha = if light { 0.055 } else { 0.085 };
    let x = r.left + 7.;
    let w = (r.right - r.left - 14.).max(1.);
    let is_all =
        m.online.selected.is_empty() || m.online.selected.eq_ignore_ascii_case("aggregate");

    // 全部声源聚合选项（35px 整行可点 + 选中底纹 + 悬停按压微动效 + 对勾）。
    let all_row = rect(x, *t, w, 35.);
    if all_row.bottom > start && all_row.top < r.bottom {
        let action = Action::Do(Cmd::Choose(None));
        let (_, hover, press) = m.effect(Kind::Row, action, all_row);
        let face = scaled(all_row, 1. - 0.015 * press, 0.);
        if is_all {
            p.fill(face, 11., sel_tint, sel_alpha);
        }
        if hover > 0.001 || press > 0.001 {
            p.fill(face, 11., c, hover_alpha * hover + 0.045 * press);
        }
        p.text(
            "\u{e80a}",
            rect(face.left + 10., face.top, 14.5, 35.),
            14.5,
            Icon,
            if is_all || hover > 0.3 { c } else { sub },
            if is_all { alpha } else { sub_a },
        )?;
        p.text(
            "全部声源",
            rect(face.left + 33.5, face.top, (w - 58.).max(1.), 35.),
            12.5,
            if is_all { Bold } else { Text },
            if is_all || hover > 0.3 { c } else { sub },
            if is_all { alpha } else { sub_a },
        )?;
        if is_all {
            glyphs::draw_checkmark(
                &p.dc,
                rect(face.right - 23., face.top + 12.5, 11., 10.),
                rgba(c, alpha),
            )?;
        }
        m.register(all_row, action);
    }
    *t += 39.;
    if *t > start && *t < r.bottom {
        p.fill(rect(x + 8., *t, (w - 16.).max(1.), 0.7), 0., c, 0.09);
    }
    *t += 5.;

    let primary_id = m.online.primary_source_id().map(str::to_owned);
    let star_col = if light { 0xd97706 } else { 0xffb340 };
    let enabled: Vec<(usize, String, String, bool)> = m
        .online
        .plugins
        .iter()
        .enumerate()
        .filter(|(_, pl)| pl.enabled)
        .map(|(i, pl)| (i, pl.id.clone(), pl.name.clone(), pl.logged_in))
        .collect();
    for (idx, id, name, logged_in) in enabled {
        let row = rect(x, *t, w, 34.);
        if row.bottom > start && row.top < r.bottom {
            let selected = id == m.online.selected;
            let is_primary = primary_id.as_deref() == Some(id.as_str());
            let action = Action::Do(Cmd::Choose(Some(idx)));
            let (_, hover, press) = m.effect(Kind::Row, action, row);
            let face = scaled(row, 1. - 0.015 * press, 0.);
            if selected {
                p.fill(face, 11., sel_tint, sel_alpha);
            }
            if hover > 0.001 || press > 0.001 {
                p.fill(face, 11., c, hover_alpha * hover + 0.045 * press);
            }
            let dot = if logged_in {
                0x22c55e
            } else if light {
                0x6b7280
            } else {
                0x9ca3af
            };
            p.fill(
                rect(face.left + 13., face.top + 13.75, 6.5, 6.5),
                3.25,
                dot,
                1.,
            );
            let right_reserve =
                (if logged_in { 58. } else { 26. }) + if is_primary { 16. } else { 0. };
            p.text(
                &name,
                rect(
                    face.left + 29.5,
                    face.top,
                    (w - 29.5 - right_reserve).max(1.),
                    34.,
                ),
                12.5,
                if selected { Bold } else { Text },
                if selected || hover > 0.3 { c } else { sub },
                if selected { alpha } else { sub_a },
            )?;
            if is_primary {
                let star_x = if logged_in {
                    if selected {
                        face.right - 74.
                    } else {
                        face.right - 60.
                    }
                } else if selected {
                    face.right - 39.
                } else {
                    face.right - 24.
                };
                p.text(
                    "\u{e735}",
                    rect(star_x, face.top, 14., 34.),
                    10.5,
                    Icon,
                    star_col,
                    0.92,
                )?;
            }
            if logged_in {
                let badge_x = if selected {
                    face.right - 58.
                } else {
                    face.right - 44.
                };
                p.text(
                    "已登录",
                    rect(badge_x, face.top, 34., 34.),
                    10.,
                    Center,
                    0x22c55e,
                    0.95,
                )?;
            }
            if selected {
                glyphs::draw_checkmark(
                    &p.dc,
                    rect(face.right - 23., face.top + 12., 11., 10.),
                    rgba(c, alpha),
                )?;
            }
            m.register(row, action);
        }
        *t += 36.;
    }
    Ok(())
}

pub(super) fn render_quality_body(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    light: bool,
    t: &mut f32,
    start: f32,
) -> Result<()> {
    let (c, alpha) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let x = r.left + 6.;
    let w = (r.right - r.left - 12.).max(1.);
    let rows = build_quality_rows(m);
    for item in rows {
        let row = rect(x, *t, w, 29.);
        if row.bottom > start && row.top < r.bottom {
            let can_click = item.cmd_index.is_some();
            let opacity = if can_click { 1. } else { 0.45 };
            let (face, hover, press) = if let Some(cmd_idx) = item.cmd_index {
                let (_, h, pr) = m.effect(Kind::Row, Action::Do(Cmd::Quality(cmd_idx)), row);
                (scaled(row, 1. - 0.015 * pr, 0.), h, pr)
            } else {
                (row, 0., 0.)
            };
            if item.selected {
                p.fill(
                    face,
                    10.,
                    c,
                    (if light { 0.08 } else { 0.13 }) + 0.04 * hover + 0.03 * press,
                );
            } else if can_click && (hover > 0.001 || press > 0.001) {
                p.fill(
                    face,
                    10.,
                    c,
                    (if light { 0.055 } else { 0.085 }) * hover + 0.045 * press,
                );
            }
            let text_x = if item.selected {
                p.fill(
                    rect(face.left + 10., face.top + 11.75, 5.5, 5.5),
                    2.75,
                    c,
                    alpha * opacity,
                );
                face.left + 23.5
            } else {
                face.left + 10.
            };
            let right_w = if item.right.is_empty() {
                0.
            } else {
                (item.right.chars().count() as f32 * 8.2 + 8.).min(92.)
            };
            p.text(
                &item.label,
                rect(
                    text_x,
                    face.top,
                    (face.right - text_x - right_w - 8.).max(1.),
                    29.,
                ),
                12.5,
                if item.selected { Bold } else { Text },
                c,
                alpha * opacity,
            )?;
            if !item.right.is_empty() {
                p.text(
                    &item.right,
                    rect(face.right - right_w - 8., face.top, right_w, 29.),
                    10.5,
                    Center,
                    sub,
                    sub_a * opacity,
                )?;
            }
            if let Some(cmd_idx) = item.cmd_index {
                m.register(row, Action::Do(Cmd::Quality(cmd_idx)));
            }
        }
        *t += 31.;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_queue_body(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    x: f32,
    w: f32,
    light: bool,
    t: &mut f32,
    start: f32,
) -> Result<()> {
    let (c, alpha) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let hover_tint = if light { 0x000000 } else { 0xffffff };
    let n = m.media.queue.len();
    if n == 0 {
        let mid_y = start + ((r.bottom - start - 160.) * 0.45).max(16.);
        let badge = rect(x + (w - 54.) * 0.5, mid_y, 54., 54.);
        p.fill(badge, 16., c, if light { 0.04 } else { 0.07 });
        p.text("\u{e8d6}", badge, 24., Icon, sub, sub_a)?;
        p.text(
            "播放列表还是空的",
            rect(x, mid_y + 68., w, 24.),
            15.,
            Bold,
            c,
            alpha,
        )?;
        p.text(
            "在主页或搜索中点击任意歌曲即可加入待播队列",
            rect(x, mid_y + 96., w, 22.),
            12.,
            Center,
            sub,
            sub_a,
        )?;
        label(
            p,
            m,
            rect(x + (w - 132.) * 0.5, mid_y + 130., 132., 34.),
            "去主页发现音乐",
            Cmd::Go(Page::Home),
        )?;
        return Ok(());
    }
    if m.shell.scrolling.queue_focus && n > 0 {
        m.shell.scrolling.queue_focus = false;
        if let Some(target) = crate::model::scrolling::queue_focus_offset(
            &m.media.queue,
            m.index(),
            (r.bottom - start - 10.).max(1.),
            56.,
            0.,
        ) {
            m.shell.offset = target;
            m.shell.scroll_to = target;
            m.shell.scrolling.panel = Default::default();
            *t = start - target;
        }
    }
    let first = (m.shell.offset / 56.).floor().max(0.) as usize;
    let end = n.min(first + ((r.bottom - start) / 56.).ceil() as usize + 1);
    let playing = m.playing();
    let phase = m.time();
    for j in first..end {
        let i = m.media.queue[j];
        let y = *t + j as f32 * 56.;
        let row = rect(x, y, w, 54.);
        let row_action = Action::Do(Cmd::QueuePlay(i));
        let (_, row_hover, row_press) = m.effect(Kind::Row, row_action, row);
        let face = scaled(row, 1. - 0.014 * row_press, 0.);
        let hover = inside(row, m.cursor.0, m.cursor.1) || row_hover > 0.25;
        let is_current = i == m.index();
        let bg_a = if is_current {
            0.085 + 0.04 * row_hover + 0.03 * row_press
        } else {
            0.055 * row_hover + 0.045 * row_press
        };
        if bg_a > 0.001 {
            p.fill(face, 9., c, bg_a);
        }
        m.register(row, row_action);
        let cover = rect(face.left + 4., face.top + 7., 40., 40.);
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
        let trailing = if hover { 100. } else { 72. };
        let text_w = (face.right - face.left - 54. - trailing).max(1.);
        p.text(
            title,
            rect(face.left + 54., face.top + 7., text_w, 20.),
            13.,
            Bold,
            if is_current { 0xfa2d48 } else { c },
            if is_current { 1. } else { alpha },
        )?;
        p.text(
            sub_line.as_deref().unwrap_or(artist),
            rect(face.left + 54., face.top + 28., text_w, 18.),
            11.,
            Text,
            sub,
            sub_a,
        )?;
        if hover {
            if j > 0 {
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Move(j, -1)),
                    rect(face.right - 88., face.top + 14., 26., 26.),
                    "\u{e70e}",
                    sub,
                    sub_a,
                    11.,
                    hover_tint,
                    light,
                )?;
            }
            if j + 1 < n {
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Move(j, 1)),
                    rect(face.right - 60., face.top + 14., 26., 26.),
                    "\u{e70d}",
                    sub,
                    sub_a,
                    11.,
                    hover_tint,
                    light,
                )?;
            }
        } else if dur > 0. {
            p.text(
                &time(dur),
                rect(face.right - 68., face.top + 15., 36., 24.),
                11.,
                Center,
                sub,
                sub_a * 0.85,
            )?;
        }
        circle_button(
            p,
            m,
            Action::Do(Cmd::Remove(i)),
            rect(face.right - 30., face.top + 15., 24., 24.),
            "\u{e711}",
            sub,
            sub_a,
            9.5,
            hover_tint,
            light,
        )?;
    }
    *t += n as f32 * 56.;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_comments_body(
    p: &Paint,
    m: &mut Model,
    r: Rect,
    x: f32,
    w: f32,
    light: bool,
    t: &mut f32,
    start: f32,
) -> Result<()> {
    let (c, alpha) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    if m.online.comments.is_empty() && m.online.local_notes.is_empty() {
        p.text(
            if m.online.loading_comments() {
                "正在加载歌曲评论…"
            } else {
                "当前歌曲暂无评论"
            },
            rect(x, *t + 24., w, 38.),
            13.5,
            Center,
            sub,
            sub_a,
        )?;
        return Ok(());
    }
    let note_count = m.online.local_notes.len();
    let total = note_count + m.online.comments.len();
    for idx in 0..total {
        if *t < r.bottom && *t + 76. > start {
            let (author, body, avatar_url) = if idx < note_count {
                let raw = &m.online.local_notes[idx];
                if let Some((head, body)) = raw.split_once("    ") {
                    (head.trim().to_string(), body.trim().to_string(), String::new())
                } else {
                    ("我的听歌笔记".to_string(), raw.trim().to_string(), String::new())
                }
            } else {
                let item = &m.online.comments[idx - note_count];
                (item.author.clone(), item.body.clone(), item.avatar.clone())
            };
            let avatar = rect(x, *t + 4., 32., 32.);
            let mut drew_photo = false;
            if !avatar_url.is_empty() {
                let key = p.queue_remote_sized(&mut m.online, &avatar_url, crate::online::CoverSize::Thumb160);
                if p.albums.bitmap(key, false).is_some() {
                    p.image(key, avatar, 16., false, 1.)?;
                    drew_photo = true;
                }
            }
            if !drew_photo {
                p.fill(avatar, 16., c, if light { 0.08 } else { 0.14 });
                let initial = author.chars().next().unwrap_or('评').to_string();
                p.text(&initial, avatar, 12.5, CenterBold, c, alpha)?;
            }
            let text_w = (w - 42.).max(1.);
            p.text(&author, rect(x + 42., *t, text_w, 18.), 12.5, Bold, c, alpha)?;
            p.wrapped(
                &body,
                rect(x + 42., *t + 20., text_w, 50.),
                12.5,
                c,
                alpha * 0.92,
            )?;
            p.fill(rect(x, *t + 75., w, 0.7), 0., c, 0.08);
        }
        *t += 84.;
    }
    if m.online.comments_loading_more || m.online.comments_has_more {
        if *t < r.bottom && *t + 30. > start {
            p.text(
                if m.online.comments_loading_more {
                    "正在加载更多评论…"
                } else {
                    "下滑加载更多评论"
                },
                rect(x, *t + 4., w, 24.),
                12.,
                Center,
                sub,
                sub_a,
            )?;
        }
        *t += 34.;
    }
    let est_limit = (*t + m.shell.offset - (r.bottom - 10.)).max(0.);
    if !m.online.comments.is_empty()
        && m.online.comments_has_more
        && !m.online.comments_loading_more
        && (est_limit <= 1. || m.shell.offset >= est_limit - 160.)
    {
        m.online.more_comments();
    }
    Ok(())
}
