// 双栏播放舞台的切歌混合、控制区、歌词景深和手势命中。
use crate::{
    model::{Action, Model, ROW},
    motion,
    paint::{Font::*, *},
    view::{button, progress, time, transport, Scene},
};
use unicode_segmentation::UnicodeSegmentation;
use windows::core::Result;

const WHITE: u32 = 0xffffff;

pub fn render(scene: &Scene, m: &mut Model) -> Result<()> {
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
    if m.crossfade < 1. {
        p.image(m.previous, area, 0., true, 1.)?;
    }
    p.image(m.index(), area, 0., true, m.crossfade)?;
    let handle = rect(w * 0.5 - 70., 0., 140., 43.);
    m.register(handle, Action::Grab);
    let span = if inside(handle, m.cursor.0, m.cursor.1) {
        52.
    } else {
        44.
    };
    p.fill(rect((w - span) / 2., 16., span, 4.5), 2.25, WHITE, 0.43);
    button(
        p,
        m,
        Action::Stage,
        rect(17., 10., 42., 40.),
        "\u{e70d}",
        WHITE,
        15.,
    )?;
    let cx = w * 0.239;
    let side = (w * 0.274).min(h * 0.435);
    let y = h * 0.121;
    let cover = rect(cx - side * 0.5, y, side, side);
    let x = cover.left + 15.;
    let right = cover.right - 15.;
    for i in 1..=10 {
        let d = i as f32;
        p.fill(
            rect(
                cover.left - d,
                cover.top - d + 10.,
                side + 2. * d,
                side + 2. * d,
            ),
            17. + d,
            0,
            0.025,
        );
    }
    if m.crossfade < 1. {
        p.image(m.previous, cover, 16., false, 1.)?;
    }
    p.image(m.index(), cover, 16., false, m.crossfade)?;
    m.register(cover, Action::Toggle);
    let top = cover.bottom + 21.;
    let (title, artist) = m.info(m.index());
    p.text(title, rect(x, top, right - x, 31.), 21., Bold, WHITE, 1.)?;
    p.text(
        artist,
        rect(x, top + 31., right - x, 21.),
        14.,
        Text,
        WHITE,
        0.75,
    )?;
    progress(p, m, x, top + 72., right - x, WHITE, 4.);
    p.text(
        &time(m.time()),
        rect(x, top + 86., 80., 22.),
        12.,
        Text,
        WHITE,
        0.66,
    )?;
    p.text(
        &time(m.duration()),
        rect(right - 45., top + 86., 60., 22.),
        12.,
        Text,
        WHITE,
        0.66,
    )?;
    p.fill(rect(cx - 49., top + 86., 98., 22.), 11., WHITE, 0.12);
    p.text(
        if m.demo() {
            "静默预览"
        } else {
            "本地播放"
        },
        rect(cx - 27., top + 86., 82., 22.),
        13.,
        Bold,
        WHITE,
        0.9,
    )?;
    transport(p, m, cx, top + 150., 76., WHITE, 22.)?;
    let level = m.media.volume();
    let vol = rect(x + 26., top + 192., right - x - 52., 22.);
    let width = vol.right - vol.left;
    m.register(vol, Action::Volume);
    p.text(
        "\u{e992}",
        rect(x, vol.top, 18., 22.),
        12.,
        Icon,
        WHITE,
        0.58,
    )?;
    p.text(
        "\u{e995}",
        rect(right - 18., vol.top, 18., 22.),
        12.,
        Icon,
        WHITE,
        0.58,
    )?;
    p.fill(rect(vol.left, vol.top + 9., width, 4.), 2., WHITE, 0.22);
    p.fill(
        rect(vol.left, vol.top + 9., width * level, 4.),
        2.,
        WHITE,
        0.86,
    );
    p.fill(
        rect(vol.left + width * level - 5., vol.top + 6., 10., 10.),
        5.,
        WHITE,
        1.,
    );
    let hint = if m.demo() {
        "拖入本地文件即可播放"
    } else {
        &m.media.status
    };
    p.text(
        hint,
        rect(x, h - 58., right - x, 32.),
        13.,
        Text,
        WHITE,
        0.58,
    )?;
    let lx = w * 0.49;
    let origin = h * 0.097 + (h * 0.77) * 0.38;
    let viewport = rect(lx - 18., h * 0.09, w - lx - 30., h * 0.79);
    p.clip(viewport);
    if m.lines().is_empty() {
        p.text(
            "暂无同步歌词",
            rect(lx, origin - 34., w - lx - 48., 68.),
            26.,
            Bold,
            WHITE,
            0.65,
        )?;
    }
    let current = m.active();
    let lo = ((m.lyrics.offset - origin) / ROW).floor().max(0.) as usize;
    let last = ((m.lyrics.offset + h - origin) / ROW).ceil() as usize;
    for i in lo..last.min(m.lines().len()) {
        let d = i as f32 - m.lyrics.offset / ROW;
        let center = origin + d * ROW;
        if center < viewport.top - 26. || center > viewport.bottom + 26. {
            continue;
        }
        let active = i == current
            && !m.lyrics.manual
            && m.time() >= m.lines()[i].0 as f32
            && m.media
                .lyric_end
                .get(i)
                .is_none_or(|end| m.time() < *end as f32);
        let (scale, alpha, blur) = m.lyrics.focus(d, active);
        let edge = (center - viewport.top).min(viewport.bottom - center);
        let fade = ((edge - 12.) / 42.).clamp(0., 1.);
        if fade <= 0. {
            continue;
        }
        let r = rect(lx, center - ROW * 0.5, w - lx - 48., ROW);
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
        let text = rect(0., -31., (w - lx - 46.) / 1.14, 62.);
        if active {
            let end = m
                .media
                .lyric_end
                .get(i)
                .map(|t| *t as f32)
                .unwrap_or_else(|| m.lines().get(i + 1).map_or(m.duration(), |s| s.0 as f32));
            let cursor = motion::sung_cursor(
                line.graphemes(true).count(),
                m.time() - *start as f32,
                end - *start as f32,
            );
            p.lyrics(line, text, cursor)?;
        } else {
            p.faded(line, text, alpha * fade, blur)?;
        }
        p.matrix(base);
    }
    p.unclip();
    if m.lyrics.manual && !m.lines().is_empty() {
        let focus = (m.lyrics.offset / ROW).round() as usize;
        if let Some((t, _)) = m.lines().get(focus) {
            p.text(
                &time(*t as f32),
                rect(lx - 57., origin - 14., 51., 28.),
                12.,
                Text,
                WHITE,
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
