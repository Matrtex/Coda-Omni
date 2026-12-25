// 共用玻璃按钮、悬浮播放条和歌曲操作，统一按下反馈与前景对比度。
use crate::{
    glass::{self, Variant},
    model::{Action, Model},
    paint::{Font::*, *},
    shell::{Cmd, Panel},
    slider::{self, Style},
    view::{button, ink, time, transport, Scene},
};
use windows::core::Result;
pub fn response(m: &Model, r: Rect, a: Action) -> f32 {
    if m.pressed(a) {
        1.
    } else if inside(r, m.cursor.0, m.cursor.1) {
        0.45
    } else {
        0.
    }
}
pub fn label(p: &Paint, m: &mut Model, r: Rect, s: &str, c: Cmd) -> Result<()> {
    let a = Action::Do(c);
    let col = ink(m);
    let (face, k, pressed) = m.effect(crate::interactions::Kind::Button, a, r);
    p.fill(
        face,
        (face.bottom - face.top) * 0.5,
        col,
        0.055 + k * 0.06 + pressed * 0.08,
    );
    p.text(s, r, 12.5, Center, col, 0.91)?;
    m.register(r, a);
    Ok(())
}
pub fn icon(p: &Paint, m: &mut Model, r: Rect, glyph: &str, c: Cmd) -> Result<()> {
    button(p, m, Action::Do(c), r, glyph, ink(m), 14.)
}
impl Scene {
    pub fn material_button(
        &mut self,
        m: &mut Model,
        r: Rect,
        s: &str,
        c: Cmd,
        variant: Variant,
    ) -> Result<()> {
        let a = Action::Do(c);
        let (face, hover, press) = m.effect(crate::interactions::Kind::Glass, a, r);
        self.gpu.surface(
            face,
            (face.bottom - face.top) * 0.5,
            m.light,
            1.,
            variant,
            (0.45 * hover + 0.55 * press).min(1.),
        )?;
        let (col, alpha) = glass::ink(m.light, false);
        self.p.text(
            s,
            face,
            13. * (1. + 0.032 * hover - 0.067 * press),
            Center,
            col,
            alpha,
        )?;
        m.register(r, a);
        Ok(())
    }
    pub fn bar(&mut self, m: &mut Model) -> Result<()> {
        let f = m.stage.frame;
        let k = m.shell.lift.v;
        let workspace = self.w - 240.;
        let width = (workspace * 0.618)
            .round()
            .clamp(540., 720.)
            .min((workspace - 48.).max(420.))
            * (1. + 0.006 * k);
        let x = 240. + (self.w - 240. - width) * 0.5;
        let y = self.h - 68. + f.bar_y - 1.2 * k;
        let r = rect(x, y, width, 52. * (1. + 0.006 * k));
        m.shell.bar = Some(r);
        m.register(r, Action::Stage);
        self.gpu.surface(
            r,
            26.,
            m.light,
            f.bar_opacity,
            Variant::Pill,
            0.45 * m.shell.glow.v,
        )?;
        let p = &self.p;
        let (col, a) = glass::ink(m.light, false);
        let (sub, b) = glass::ink(m.light, true);
        if f.bar_opacity < 1. {
            p.layer(r, 0., f.bar_opacity)?;
        }
        let cy = y + 26.;
        transport(p, m, x + 84., cy, 31., col, 16.)?;
        let shuffle = matches!(m.media.mode, crate::media::PlayMode::Shuffle);
        let repeat = matches!(
            m.media.mode,
            crate::media::PlayMode::RepeatAll | crate::media::PlayMode::RepeatOne
        );
        button(
            p,
            m,
            Action::Do(Cmd::Shuffle),
            rect(x + 12., cy - 13., 26., 26.),
            "\u{e8b1}",
            if shuffle { 0xfa2d48 } else { sub },
            13.,
        )?;
        button(
            p,
            m,
            Action::Do(Cmd::Mode),
            rect(x + 129., cy - 13., 26., 26.),
            if matches!(m.media.mode, crate::media::PlayMode::RepeatOne) {
                "\u{e8ed}"
            } else {
                "\u{e8ee}"
            },
            if repeat { col } else { sub },
            13.5,
        )?;
        let mid = x + 169.;
        let end = r.right - 110.;
        let selected = m.display_index();
        let frost = if f.bar_opacity >= 1. {
            m.shell.scrub.v
        } else {
            0.
        };
        let area = rect(mid, y + 3., end - mid, 35.);
        p.frost_info(area, m.light, frost, || {
            let cover = rect(mid, y + 5., 32., 32.);
            p.image(selected, cover, 7.5, false, 1.)?;
            let (symbol, hover, _) =
                m.effect(crate::interactions::Kind::Cover, Action::Stage, cover);
            if hover > 0. {
                p.fill(cover, 7.5, 0, 0.35 * hover);
                p.text(
                    "\u{e740}",
                    symbol,
                    14. * (0.76 + 0.24 * hover),
                    Icon,
                    0xffffff,
                    hover,
                )?;
            }
            let (title, artist) = m.info(selected);
            p.text(
                title,
                rect(mid + 40., y + 4., end - mid - 70., 17.),
                12.2,
                Bold,
                col,
                a,
            )?;
            p.text(
                artist,
                rect(mid + 40., y + 21., end - mid - 70., 15.),
                10.5,
                Text,
                sub,
                b,
            )?;
            if selected != usize::MAX {
                let liked = m.media.favorites.contains(&selected);
                button(
                    p,
                    m,
                    Action::Do(Cmd::Favorite(selected)),
                    rect(end - 24., y + 9., 22., 22.),
                    if liked { "\u{eb52}" } else { "\u{eb51}" },
                    if liked { 0xfa2d48 } else { sub },
                    13.,
                )?;
            }
            Ok(())
        })?;
        let zone = rect(mid, y + 36., end - mid, 14.);
        // 整个交互带保持可命中；拖动开始后沿用按下时的轨道范围。
        m.register(zone, Action::Seek);
        let inset = 37. * frost;
        if frost > 0. {
            p.text(
                &time(m.time()),
                rect(mid, y + 36., 32., 14.),
                10.,
                Center,
                col,
                frost * a,
            )?;
            p.text(
                &time(m.duration()),
                rect(end - 32., y + 36., 32., 14.),
                10.,
                Center,
                col,
                frost * a,
            )?;
        }
        slider::draw(
            p,
            m,
            rect(mid + inset, y + 36., end - mid - 2. * inset, 14.),
            Style::Slim,
            m.light,
        )?;
        for (i, (glyph, action)) in [
            ("\u{e8fd}", Action::Do(Cmd::Pop(Panel::Queue))),
            ("\u{e8f0}", Action::Stage),
            (
                if m.media.volume() == 0. {
                    "\u{e74f}"
                } else if m.media.volume() < 0.5 {
                    "\u{e992}"
                } else {
                    "\u{e995}"
                },
                Action::Do(Cmd::Pop(Panel::Volume)),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            button(
                p,
                m,
                action,
                rect(end + 6. + i as f32 * 30., cy - 14., 28., 28.),
                glyph,
                col,
                if i == 2 { 15.5 } else { 14.5 },
            )?;
        }
        if f.bar_opacity < 1. {
            p.pop();
        }
        Ok(())
    }
}
