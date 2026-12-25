// 主舞台右栏内联歌曲评论视图，含热门/最新排序切换、结构化评论列表与底部听歌笔记入口。
use super::{
    inline::{clamp_clipped_hotspots, draw_overlay_scrollbar, push_bottom_fade_mask},
    theme::Theme,
};
use crate::{
    interactions::{scaled, Kind},
    model::{Action, Model},
    paint::{Font::*, *},
    shell::{Cmd, Edit},
};
use windows::core::Result;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CommentEntry<'a> {
    pub author: &'a str,
    pub subtitle: Option<&'a str>,
    pub body: &'a str,
    pub initial: char,
}

/// 解析本地听歌笔记或在线评论条目，保留昵称、可见范围提示与正文结构。
pub(super) fn parse_comment_entry(raw: &str, is_note: bool) -> CommentEntry<'_> {
    if let Some((head, body)) = raw.split_once("    ") {
        let head = head.trim();
        let body = body.trim();
        if is_note {
            let (author, subtitle) = head
                .split_once(" · ")
                .map(|(a, s)| (a.trim(), Some(s.trim())))
                .unwrap_or((
                    if head.is_empty() {
                        "我的听歌笔记"
                    } else {
                        head
                    },
                    None,
                ));
            return CommentEntry {
                author,
                subtitle,
                body,
                initial: '笔',
            };
        }
        let author = if head.is_empty() { "听友" } else { head };
        return CommentEntry {
            author,
            subtitle: None,
            body,
            initial: author.chars().next().unwrap_or('评'),
        };
    }
    let trimmed = raw.trim();
    CommentEntry {
        author: if is_note {
            "我的听歌笔记"
        } else {
            "听友"
        },
        subtitle: is_note.then_some("仅本机可见"),
        body: trimmed,
        initial: if is_note {
            '笔'
        } else {
            trimmed.chars().next().unwrap_or('评')
        },
    }
}

/// 格式化评论点赞数为克制中文数字（如 `128`、`1.2万`、`1.2亿`），0 赞不展示。
pub(super) fn format_like_count(likes: u64) -> Option<String> {
    if likes == 0 {
        None
    } else if likes < 10_000 {
        Some(likes.to_string())
    } else if likes < 100_000_000 {
        let tenths = likes / 1_000;
        if tenths.is_multiple_of(10) || tenths >= 1000 {
            Some(format!("{}万", tenths / 10))
        } else {
            Some(format!("{}.{}万", tenths / 10, tenths % 10))
        }
    } else {
        let tenths = likes / 10_000_000;
        if tenths.is_multiple_of(10) || tenths >= 1000 {
            Some(format!("{}亿", tenths / 10))
        } else {
            Some(format!("{}.{}亿", tenths / 10, tenths % 10))
        }
    }
}

/// 估算折行评论正文高度，避免长评截断或行间重叠。
pub(super) fn estimate_comment_body_height(body: &str, width: f32) -> f32 {
    let max_w = width.max(80.);
    let mut lines = 0usize;
    for para in body.split('\n') {
        let mut units = 0f32;
        for ch in para.chars() {
            units += if ch.is_ascii() { 7.6 } else { 13.8 };
        }
        lines += ((units / max_w).ceil() as usize).max(1);
    }
    (lines.clamp(1, 6) as f32 * 21.).max(24.)
}

pub(super) fn render_comments(
    p: &Paint,
    m: &mut Model,
    col: Rect,
    theme: Theme,
    current: bool,
    interactive: bool,
) -> Result<()> {
    let x = col.left + 4.;
    let w = (col.right - col.left - 8.).max(1.);
    let header_y = col.top + 6.;
    let total = m
        .online
        .comment_total
        .saturating_add(m.online.local_notes.len());

    // 1. 顶栏：歌曲评论标题、总数与热门/最新分段切换胶囊。
    p.text(
        "歌曲评论",
        rect(x, header_y, 92., 30.),
        20.,
        Bold,
        theme.ink,
        theme.primary,
    )?;
    if total > 0 {
        p.text(
            &format!("{total} 条"),
            rect(x + 92., header_y + 3., 78., 26.),
            12.5,
            Text,
            theme.muted,
            theme.small,
        )?;
    }
    let sort_pill = rect(x + w - 116., header_y, 116., 30.);
    if w >= 360. {
        p.text(
            "评论排序",
            rect(sort_pill.left - 62., header_y + 1., 54., 28.),
            12.,
            Text,
            theme.muted,
            theme.small,
        )?;
    }
    p.fill(sort_pill, 15., theme.ink, theme.surface);
    let latest = m.online.comments_latest;
    for (idx, (label_text, is_latest, active)) in [("热门", false, !latest), ("最新", true, latest)]
        .into_iter()
        .enumerate()
    {
        let r = rect(
            sort_pill.left + 3. + idx as f32 * 56.,
            sort_pill.top + 3.,
            54.,
            24.,
        );
        let action = Action::Do(Cmd::Comments(is_latest));
        let (_, hover, press) = if interactive {
            m.effect(Kind::Button, action, r)
        } else {
            (r, 0., 0.)
        };
        let face = scaled(r, 1. + 0.03 * hover - 0.06 * press, 0.);
        let bg_a = if active {
            theme.active_sort + 0.05 * hover + 0.04 * press
        } else {
            theme.surface * (0.85 * hover + 0.65 * press)
        };
        if bg_a > 0.001 {
            p.fill(face, 12., theme.ink, bg_a);
        }
        p.text(
            label_text,
            face,
            11.5,
            if active { CenterBold } else { Center },
            if active || hover > 0.3 {
                theme.ink
            } else {
                theme.sub
            },
            if active {
                theme.primary
            } else {
                (theme.secondary + 0.18 * hover).min(1.)
            },
        )?;
        if interactive {
            m.register(r, action);
        }
    }

    // 2. 评论列表区：底部柔和羽化遮罩 + 加载/空态提示。
    let list_top = col.top + 50.;
    let show_composer = current && m.count() > 0;
    let composer_y = col.bottom - 40.;
    let list_bottom = if show_composer {
        (composer_y - 10.).max(list_top + 1.)
    } else {
        col.bottom.max(list_top + 1.)
    };
    let clip = rect(
        col.left,
        list_top,
        (col.right - col.left).max(1.),
        list_bottom - list_top,
    );
    let cursor = m.hotspots.len();
    let mut t = list_top - m.shell.offset;

    p.clip(clip);
    let masked = push_bottom_fade_mask(p, clip)?;
    let has_items = !m.online.local_notes.is_empty() || !m.online.comments.is_empty();
    if !has_items {
        let mid_y = (clip.top + clip.bottom) * 0.5 - 18.;
        let msg = if m.online.loading_comments() {
            "正在加载歌曲评论..."
        } else {
            "当前曲目暂无公开听友评论，写下你的第一条听歌笔记吧"
        };
        p.text(
            msg,
            rect(x + 8., mid_y, (w - 16.).max(1.), 42.),
            13.5,
            Paragraph,
            theme.muted,
            theme.small,
        )?;
    } else {
        let body_w = (w - 56.).max(80.);
        let note_count = m.online.local_notes.len();
        let total_rows = note_count + m.online.comments.len();
        for idx in 0..total_rows {
            let (author, subtitle, body, avatar_url, initial, likes) = if idx < note_count {
                let raw = m.online.local_notes[idx].clone();
                let parsed = parse_comment_entry(&raw, true);
                (
                    parsed.author.to_string(),
                    parsed.subtitle.map(str::to_string),
                    parsed.body.to_string(),
                    String::new(),
                    parsed.initial,
                    0u64,
                )
            } else {
                let c = &m.online.comments[idx - note_count];
                let author = if c.author.is_empty() {
                    "听友".to_string()
                } else {
                    c.author.clone()
                };
                let initial = author.chars().next().unwrap_or('评');
                let sub = (!c.time.is_empty()).then(|| c.time.clone());
                (
                    author,
                    sub,
                    c.body.clone(),
                    c.avatar.clone(),
                    initial,
                    c.likes,
                )
            };
            let header_h = if subtitle.is_some() { 34. } else { 20. };
            let body_h = estimate_comment_body_height(&body, body_w);
            let row_h = 13. + header_h + 6. + body_h + 15.;
            if t + row_h > clip.top && t < clip.bottom {
                let avatar = rect(x, t + 14., 34., 34.);
                let mut drew_photo = false;
                if !avatar_url.is_empty() {
                    let key = p.queue_remote_sized(
                        &mut m.online,
                        &avatar_url,
                        crate::online::CoverSize::Thumb160,
                    );
                    if p.albums.bitmap(key, false).is_some() {
                        p.image(key, avatar, 17., false, 1.)?;
                        drew_photo = true;
                    }
                }
                if !drew_photo {
                    p.fill(avatar, 17., theme.ink, theme.surface_strong);
                    let mut glyph_buf = [0u8; 4];
                    let glyph = initial.encode_utf8(&mut glyph_buf);
                    p.text(glyph, avatar, 13., CenterBold, theme.ink, theme.primary)?;
                }
                let tx = x + 46.;
                let like_label = format_like_count(likes);
                let like_w = like_label.as_ref().map_or(0., |text| {
                    let text_w: f32 = text
                        .chars()
                        .map(|c| if c.is_ascii() { 6.8 } else { 11.5 })
                        .sum();
                    (16. + text_w).min(body_w * 0.42)
                });
                let author_w = if like_w > 0. {
                    (body_w - like_w - 10.).max(40.)
                } else {
                    body_w
                };
                p.text(
                    &author,
                    rect(tx, t + 12., author_w, 20.),
                    13.,
                    Bold,
                    theme.ink,
                    theme.primary,
                )?;
                if let Some(like_text) = like_label.as_deref() {
                    let badge_left = tx + body_w - like_w;
                    p.text(
                        "\u{e8e1}",
                        rect(badge_left, t + 12., 13., 20.),
                        11.,
                        Icon,
                        theme.muted,
                        theme.small,
                    )?;
                    p.text(
                        like_text,
                        rect(badge_left + 15., t + 12., (like_w - 15.).max(1.), 20.),
                        11.5,
                        Text,
                        theme.muted,
                        theme.small,
                    )?;
                }
                if let Some(sub) = subtitle.as_deref() {
                    p.text(
                        sub,
                        rect(tx, t + 31., body_w, 16.),
                        11.,
                        Text,
                        theme.muted,
                        theme.small,
                    )?;
                }
                p.wrapped(
                    &body,
                    rect(tx, t + 13. + header_h + 5., body_w, body_h + 4.),
                    13.5,
                    theme.ink,
                    theme.primary,
                )?;
                p.fill(
                    rect(x, t + row_h - 0.8, (w - 10.).max(1.), 0.8),
                    0.,
                    theme.ink,
                    theme.divider,
                );
            }
            t += row_h;
        }
        if m.online.comments_loading_more || m.online.comments_has_more {
            let footer_h = 34.;
            if t + footer_h > clip.top && t < clip.bottom {
                let text = if m.online.comments_loading_more {
                    "正在加载更多评论…"
                } else {
                    "下滑加载更多评论"
                };
                p.text(
                    text,
                    rect(x, t + 4., w, 24.),
                    12.,
                    Center,
                    theme.muted,
                    theme.small,
                )?;
            }
            t += footer_h;
        }
        t += 16.;
    }
    if masked {
        p.pop();
    }
    p.unclip();

    let limit = (t + m.shell.offset - clip.bottom).max(0.);
    m.shell.panel_limit = limit;
    m.shell.scroll_to = m.shell.scroll_to.min(limit);
    if interactive
        && !m.online.comments.is_empty()
        && m.online.comments_has_more
        && !m.online.comments_loading_more
        && (limit <= 1. || m.shell.offset >= limit - 160.)
    {
        m.online.more_comments();
    }
    clamp_clipped_hotspots(&mut m.hotspots, cursor, clip);
    draw_overlay_scrollbar(p, m, clip, limit, theme, interactive);

    // 3. 底部半透明听歌感受输入框 + 圆形发送键（对齐 CommentComposerBorder）。
    if show_composer {
        render_composer(p, m, x, w, composer_y, theme, interactive)?;
    }
    Ok(())
}

fn render_composer(
    p: &Paint,
    m: &mut Model,
    x: f32,
    w: f32,
    composer_y: f32,
    theme: Theme,
    interactive: bool,
) -> Result<()> {
    let note_action = Action::Do(Cmd::Input(Edit::Note(m.index())));
    let pill = rect(x, composer_y, (w - 48.).max(80.), 40.);
    let (_, pill_hover, pill_press) = if interactive {
        m.effect(Kind::Row, note_action, pill)
    } else {
        (pill, 0., 0.)
    };
    let pill_face = scaled(pill, 1. - 0.01 * pill_press, 0.);
    p.fill(
        pill_face,
        20.,
        theme.ink,
        theme.surface + 0.045 * pill_hover + 0.04 * pill_press,
    );
    let border_a = theme.border + 0.08 * pill_hover;
    if border_a > 0.005 {
        p.edge(pill_face, 20., theme.ink, border_a);
    }
    p.text(
        "写下你的感受...",
        rect(
            pill_face.left + 16.,
            pill_face.top,
            (pill_face.right - pill_face.left - 32.).max(1.),
            40.,
        ),
        13.,
        Text,
        theme.muted,
        (theme.small + 0.18 * pill_hover).min(1.),
    )?;
    if interactive {
        m.register(pill, note_action);
    }

    let send = rect(pill.right + 10., composer_y + 1., 38., 38.);
    let (_, send_hover, send_press) = if interactive {
        m.effect(Kind::Button, note_action, send)
    } else {
        (send, 0., 0.)
    };
    let send_scale = 1. + 0.08 * send_hover - 0.09 * send_press;
    let send_face = scaled(send, send_scale, 0.);
    p.fill(
        send_face,
        19. * send_scale,
        theme.ink,
        theme.surface_strong + 0.08 * send_hover + 0.06 * send_press,
    );
    p.text(
        "\u{e74a}",
        send_face,
        15.5 * send_scale,
        Icon,
        theme.ink,
        theme.primary,
    )?;
    if interactive {
        m.register(send, note_action);
    }
    Ok(())
}
