// 双栏播放舞台的切歌混合、控制区、歌词景深和手势命中。
#[cfg(test)]
mod tests;
mod theme;
use crate::{
    media::PlayMode,
    model::{Action, Model, Page, ROW},
    motion,
    paint::{Font::*, *},
    shell::{Cmd, Panel},
    slider::{self, Style},
    view::{button, time, Scene},
};
use theme::Theme;
use unicode_segmentation::UnicodeSegmentation;
use windows::core::Result;

pub fn render(scene: &mut Scene, m: &mut Model) -> Result<()> {
    let (w, h, p) = (scene.w, scene.h, &scene.p);
    let f = m.stage.frame;
    let base = transform(
        f.scale,
        w * (1. - f.scale) * 0.5,
        h * (1. - f.scale) * 0.5 + f.y,
    );
    p.matrix(base);
    let area = rect(0., 0., w, h);
    let layered = f.radius > 0. || f.opacity < 1.;
    if layered {
        p.layer(area, f.radius, f.opacity)?;
    }
    let id = m.display_index();
    let current = id != usize::MAX;
    let theme = Theme::new(p.albums.stage_luminance(id));
    let ink = theme.ink;
    let light = theme.light;
    p.depth.palette(light, &p.ramp);
    p.fill(area, 0., 0x12131a, 1.);
    if m.demo() {
        if m.crossfade < 1. {
            history(p, m, area, 0., true)?;
        }
        p.image(id, area, 0., true, m.crossfade)?;
    } else if current {
        p.albums.render_backdrop(&p.dc, area);
    }
    // WPF 弹层的取景源是 StageBokehCacheHost，在柔光和颗粒之前截取。
    if !layered && m.stage.open {
        if let Some(bounds) = scene.overlay_bounds(m) {
            scene.gpu.capture_backdrop(bounds)?;
        }
    }
    theme.scrim(p, area)?;
    let handle = rect(w * 0.5 - 42., 6., 84., 26.);
    m.register(handle, Action::Grab);
    let (_, hover, _) = m.effect(crate::interactions::Kind::Grab, Action::Grab, handle);
    let span = 44. * (1. + 0.18 * hover);
    let grip = 4.5 * (1. + 0.12 * hover);
    p.fill(
        rect((w - span) / 2., 19. - grip / 2., span, grip),
        grip / 2.,
        ink,
        if light {
            (56. + 46. * hover) / 255.
        } else {
            (72. + 64. * hover) / 255.
        },
    );
    button(
        p,
        m,
        Action::Stage,
        rect(18., 14., 36., 36.),
        "\u{e70d}",
        theme.sub,
        16.,
    )?;
    // 正式版双栏最多占 1160 DIP，列间距 64 DIP。小窗只缩短封面，不挤占底栏。
    let body = (w - 136.).clamp(340., 1160.);
    let left = (body - 64.) * 0.44;
    let cx = (w - body + left) * 0.5;
    let side = left.min(348.).min(h - 374.).max(96.);
    let y = 52. + ((h - 130. - side - 244.) * 0.5).max(0.);
    let cover = rect(cx - side / 2., y, side, side);
    let span = left.clamp(228., 348.) - 36.;
    let x = cx - span / 2.;
    let right = cx + span / 2.;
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
    theme::sleeve(p, cover, if current { m.info(id).0 } else { "" })?;
    if !has_cover {
        p.text("\u{e8d6}", cover, 62., Icon, 0xffffff, 54. / 255.)?;
    }
    if current && m.crossfade < 1. {
        history(p, m, cover, 16., false)?;
    }
    if has_cover {
        p.image(id, cover, 16., false, m.crossfade)?;
    }
    if current {
        m.register(cover, Action::Toggle);
    }
    let top = cover.bottom + 26.;
    let (title, artist) = m.info(id);
    let sub = m
        .media
        .tracks
        .get(id)
        .filter(|t| !t.album.is_empty() && !t.artist.is_empty())
        .map(|t| format!("{} · {}", t.artist, t.album));
    let subtitle = rect(x, top + 29., span - 75., 22.);
    p.text(
        title,
        rect(x, top, span - 75., 28.),
        20.,
        Bold,
        ink,
        theme.primary,
    )?;
    p.text(
        sub.as_deref().unwrap_or(artist),
        subtitle,
        13.5,
        Text,
        theme.sub,
        theme.secondary,
    )?;
    if m.media
        .tracks
        .get(id)
        .is_some_and(|t| !t.artist.trim().is_empty())
    {
        m.register(subtitle, Action::Do(Cmd::Go(Page::Artist(id))));
    }
    if current {
        let liked = m.media.favorites.contains(&id);
        button(
            p,
            m,
            Action::Do(Cmd::Favorite(id)),
            rect(right - 70., top + 7., 34., 34.),
            "\u{eb51}",
            if liked { 0xfa2d48 } else { theme.sub },
            17.5,
        )?;
    }
    button(
        p,
        m,
        Action::Do(Cmd::Pop(Panel::Sleep)),
        rect(right - 34., top + 7., 34., 34.),
        "\u{e9d2}",
        theme.sub,
        16.,
    )?;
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
    p.text(
        &time(m.duration()),
        rect(right - 43., top + 85., 54., 22.),
        11.5,
        Text,
        theme.muted,
        theme.small,
    )?;
    let remote = m.shell.streams.contains_key(&id);
    if current {
        let quality_width = if remote { 91. } else { 68. };
        let quality = rect(cx - quality_width / 2., top + 85., quality_width, 21.);
        let quality_action = Action::Do(Cmd::Pop(Panel::Quality));
        let visual = if remote {
            m.effect(crate::interactions::Kind::Quality, quality_action, quality)
                .0
        } else {
            quality
        };
        let quality_text = if remote && !m.shell.prefs.quality.is_empty() {
            m.shell.prefs.quality.as_str()
        } else if remote {
            "自动音质"
        } else {
            "本地播放"
        };
        p.fill(visual, 9., ink, theme.badge);
        p.text(
            quality_text,
            Rect {
                right: visual.right - if remote { 12. } else { 0. },
                ..visual
            },
            10.5,
            Center,
            ink,
            theme.primary,
        )?;
        if remote {
            p.text(
                "\u{e70d}",
                rect(visual.right - 19., visual.top, 11., 21.),
                9.5,
                Icon,
                theme.sub,
                theme.secondary,
            )?;
            m.register(quality, quality_action);
        }
    }
    let center = top + 147.;
    let step = (span / 4.2).min(75.);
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
        button(
            p,
            m,
            a,
            rect(cx + dx - hit / 2., center - hit / 2., hit, hit),
            glyph,
            ink,
            size,
        )?;
    }
    let mode = m.media.mode;
    let edge = (span * 0.5 - 18.).min(130.);
    for (pos, cmd, glyph, active) in [
        (
            cx - edge,
            Cmd::Shuffle,
            "\u{e8b1}",
            mode == PlayMode::Shuffle,
        ),
        (
            cx + edge,
            Cmd::Mode,
            if mode == PlayMode::RepeatOne {
                "\u{e8ed}"
            } else {
                "\u{e8ee}"
            },
            matches!(mode, PlayMode::RepeatOne | PlayMode::RepeatAll),
        ),
    ] {
        let face = rect(pos - 18., center - 18., 36., 36.);
        if active {
            p.fill(face, 18., ink, if light { 24. / 255. } else { 40. / 255. });
        }
        button(
            p,
            m,
            Action::Do(cmd),
            face,
            glyph,
            if active { ink } else { theme.sub },
            16.,
        )?;
    }
    let vol = rect(x + 24., top + 189., span - 48., 22.);
    button(
        p,
        m,
        Action::Do(Cmd::Mute),
        rect(x - 5., vol.top - 3., 27., 28.),
        if m.media.volume() > 0. {
            "\u{e992}"
        } else {
            "\u{e74f}"
        },
        theme.muted,
        13.5,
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
        rect(x, h - 66., (span - 128.).max(1.), 32.),
        12.,
        Text,
        theme.muted,
        theme.small,
    )?;
    for (pos, glyph, c) in [
        (right - 122., "\u{e90a}", Cmd::Pop(Panel::Comments)),
        (right - 74., "\u{e8fd}", Cmd::Pop(Panel::Queue)),
        (right - 34., "\u{e7f4}", Cmd::Desktop),
    ] {
        if !current && c == Cmd::Pop(Panel::Comments) {
            continue;
        }
        button(
            p,
            m,
            Action::Do(c),
            rect(pos, h - 66., 34., 32.),
            glyph,
            theme.sub,
            16.,
        )?;
    }
    let lx = (w - body) * 0.5 + left + 76.;
    let end_x = (w + body) * 0.5;
    let offset = m.shell.prefs.offset as f32 * 0.5;
    let clock = m.time() + offset;
    if current && !m.lines().is_empty() {
        for (n, step) in [-1, 1].into_iter().enumerate() {
            let r = rect(end_x - 138. + n as f32 * 69., h - 61., 62., 29.);
            p.fill(r, 14.5, ink, 0.1);
            p.text(
                if step < 0 { "−0.5s" } else { "+0.5s" },
                r,
                12.,
                Center,
                ink,
                0.87,
            )?;
            m.register(r, Action::Do(Cmd::Offset(step)));
        }
        if offset != 0. {
            p.text(
                &format!("{offset:+.1}s"),
                rect(end_x - 210., h - 61., 65., 29.),
                12.,
                Center,
                ink,
                0.76,
            )?;
        }
    }
    let origin = 52. + (h - 130.) * 0.38;
    let viewport = rect(lx - 12., 52., end_x - lx + 12., h - 130.);
    p.clip(viewport);
    if !current || m.lines().is_empty() {
        let middle = (viewport.top + viewport.bottom) * 0.5;
        p.text(
            "暂无同步歌词",
            rect(lx, middle - 36., end_x - lx, 40.),
            28.,
            Bold,
            theme.sub,
            theme.secondary,
        )?;
        p.text(
            "轻点任意支持歌词的曲目，享受景深聚焦同步歌词",
            rect(lx, middle + 12., end_x - lx, 23.),
            13.5,
            Text,
            theme.muted,
            theme.small,
        )?;
    }
    let line_count = if current { m.lines().len() } else { 0 };
    let current = m.active();
    let lo = ((m.lyrics.offset - origin) / ROW).floor().max(0.) as usize;
    let last = ((m.lyrics.offset + h - origin) / ROW).ceil() as usize;
    for i in lo..last.min(line_count) {
        let d = i as f32 - m.lyrics.offset / ROW;
        let center = origin + d * ROW;
        if center < viewport.top - 26. || center > viewport.bottom + 26. {
            continue;
        }
        let active = i == current
            && !m.lyrics.manual
            && clock >= m.lines()[i].0 as f32
            && m.media
                .lyric_end
                .get(i)
                .is_none_or(|end| clock < *end as f32);
        let (scale, alpha, blur) = m.lyrics.focus(d, active);
        let fraction = (center - viewport.top) / (viewport.bottom - viewport.top).max(1.);
        let fade = (fraction / 0.14).min((1. - fraction) / 0.18).clamp(0., 1.);
        if fade <= 0. {
            continue;
        }
        let r = rect(lx, center - ROW * 0.5, end_x - lx, ROW);
        m.register(
            Rect {
                top: r.top.max(viewport.top),
                bottom: r.bottom.min(viewport.bottom),
                ..r
            },
            Action::Lyric(i),
        );
        let (start, line) = &m.lines()[i];
        let line_base = transform(
            f.scale * scale,
            base.M31 + f.scale * lx,
            base.M32 + f.scale * center,
        );
        p.matrix(line_base);
        let extra = if m.shell.prefs.show_lyrics {
            m.media
                .translations
                .get(i)
                .filter(|s| !s.is_empty())
                .or_else(|| m.media.romanizations.get(i).filter(|s| !s.is_empty()))
        } else {
            None
        };
        let inset = if m.media.secondary.get(i) == Some(&true) {
            41.
        } else {
            0.
        };
        let text = rect(
            inset,
            if extra.is_some() { -33. } else { -31. },
            (end_x - lx) / 1.14 - inset,
            if extra.is_some() { 46. } else { 62. },
        );
        if let Some(line) = extra {
            p.text(
                line,
                rect(inset, 11., text.right - inset, 21.),
                14.,
                Text,
                ink,
                0.74 * alpha * fade,
            )?;
        }
        if active {
            let end = m
                .media
                .lyric_end
                .get(i)
                .map(|t| *t as f32)
                .unwrap_or_else(|| m.lines().get(i + 1).map_or(m.duration(), |s| s.0 as f32));
            let cursor = m
                .media
                .word_progress(i, clock as f64)
                .map(|v| v * line.graphemes(true).count() as f32)
                .unwrap_or_else(|| {
                    motion::sung_cursor(
                        line.graphemes(true).count(),
                        clock - *start as f32,
                        end - *start as f32,
                    )
                });
            // 正式版起句时游标仍为零的前 200 毫秒保持实心，防止一帧跳到最暗一阶。
            let intro = cursor <= 0.005 && clock - *start as f32 <= 0.2;
            p.lyrics(
                line,
                text,
                if intro {
                    line.graphemes(true).count() as f32
                } else {
                    cursor
                },
            )?;
        } else {
            let opacity = if d.abs() < 0.48 {
                if light {
                    220. / 255.
                } else {
                    1.
                }
            } else if light {
                180. / 255.
            } else {
                232. / 255.
            };
            p.faded(line, text, opacity * alpha * fade, blur)?;
        }
        p.matrix(base);
    }
    p.unclip();
    if m.lyrics.manual && line_count > 0 {
        let focus = (m.lyrics.offset / ROW).round() as usize;
        if let Some((t, _)) = m.lines().get(focus) {
            p.text(
                &time(*t as f32),
                rect(lx - 57., origin - 14., 51., 28.),
                12.,
                Text,
                ink,
                0.70,
            )?;
        }
    }
    if layered {
        p.pop();
    }
    p.matrix(transform(1., 0., 0.));
    Ok(())
}

// 保留切歌打断时的混合权重，从上一帧而非上一首原图开始新过渡。
fn history(p: &Paint, m: &Model, r: Rect, radius: f32, background: bool) -> Result<()> {
    if m.shell.micro.blend.is_empty() {
        return p.image(m.previous, r, radius, background, 1.);
    }
    let mut total = 0.;
    for &(i, w) in &m.shell.micro.blend {
        total += w;
        p.image(i, r, radius, background, w / total.max(0.001))?;
    }
    Ok(())
}
