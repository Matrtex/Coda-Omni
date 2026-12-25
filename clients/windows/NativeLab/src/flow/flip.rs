// 翻转后曲目卡的缩放、裁剪、逐屏绘制、悬停微动效和本地或插件歌曲操作。
use crate::{
    glass::{self, Variant},
    glyphs::draw_wave_indicator,
    interactions::Kind,
    model::{Action, Model},
    paint::{inside, rect, rgba, Font::*, Rect},
    shell::Cmd,
    view::{time, Scene},
};
use windows::core::Result;

impl Scene {
    pub fn flip(&mut self, m: &mut Model) -> Result<()> {
        let active = m.shell.flow.active;
        let Some(card) = m.shell.flow.items.get(active) else {
            return Ok(());
        };
        let alpha = m.shell.fade.v;
        let slide = m.shell.slide.v;
        let kx = if m.shell.leaving {
            0.76 + 0.24 * slide
        } else {
            0.72 + 0.28 * slide
        };
        let ky = if m.shell.leaving {
            1.
        } else {
            0.92 + 0.08 * slide
        };
        let cx = (self.w + 240.) * 0.5;
        let cy = ((self.h - 200.) * 0.5 + 6.).max(192.);
        let scale = |x: f32, y: f32, w: f32, h: f32| {
            rect(cx + (x - 180.) * kx, cy + (y - 180.) * ky, w * kx, h * ky)
        };
        let bounds = scale(0., 0., 360., 360.);
        // 与正式端 FlipCardGlass 一致，使用面板级液态磨砂玻璃面层。
        self.gpu
            .surface(bounds, 22. * ky, m.light, alpha, Variant::Panel, 0.)?;
        let (c, a) = glass::ink(m.light, false);
        let (secondary, b) = glass::ink(m.light, true);
        let title = card.title.clone();
        let card_key = card.key.clone();
        let card_tracks = card.tracks.clone();
        let card_recommend = card.recommend.clone();
        let has_shelf = card.shelf.is_some();

        self.p.text(
            &title,
            scale(16., 14., 232., 22.),
            14.5 * ky,
            Bold,
            c,
            a * alpha,
        )?;
        let back = scale(257., 12., 90., 28.);
        let (back_face, back_hover, back_press) =
            m.effect(Kind::Button, Action::Do(Cmd::Dismiss), back);
        if back_hover > 0.001 || back_press > 0.001 {
            self.p.fill(
                back_face,
                14. * ky,
                c,
                alpha * (0.06 * back_hover + 0.05 * back_press),
            );
        }
        self.p.text(
            "返回封面",
            back_face,
            11.5 * ky * (1. + 0.025 * back_hover - 0.05 * back_press),
            Center,
            if back_hover > 0.4 { c } else { secondary },
            alpha * (0.80 + 0.20 * back_hover),
        )?;
        self.p.fill(scale(16., 46., 328., 0.7), 0., c, 0.12 * alpha);
        let clip = scale(16., 55., 328., 291.);
        let local = !card_tracks.is_empty();
        let rec = !card_recommend.is_empty();
        let shelf = has_shelf && m.shell.flow.loaded.as_ref() == Some(&card_key);
        let count = if local {
            if m.shell.flow.bound != Some(active) {
                m.shell.selection.clone_from(&card_tracks);
                m.shell.flow.bound = Some(active);
            }
            card_tracks.len()
        } else if rec {
            card_recommend.len()
        } else if shelf {
            m.online.songs.len()
        } else {
            0
        };
        m.shell.panel_limit = (count as f32 * 42. - 291.).max(0.);
        m.shell.scroll_to = m.shell.scroll_to.min(m.shell.panel_limit);
        let offset = m.shell.offset.min(m.shell.panel_limit);
        m.hotspots.push((bounds, Action::Do(Cmd::Block)));
        m.hotspots.push((back, Action::Do(Cmd::Dismiss)));
        if count == 0 {
            if has_shelf && (!shelf || m.online.loading_content()) {
                return self
                    .p
                    .loading_compact(m, clip, "正在加载曲目列表…", true, alpha);
            }
            return self.p.text(
                "该唱片暂无可展示曲目",
                clip,
                12.5,
                Center,
                secondary,
                b * alpha,
            );
        }
        self.p.clip(clip);
        let start = (offset / 42.).floor() as usize;
        let end = (((offset + 291.) / 42.).ceil() as usize).min(count);
        for index in start..end {
            let top = 55. + index as f32 * 42. - offset;
            let row = scale(16., top, 328., 42.);
            let hit = Rect {
                top: row.top.max(clip.top),
                bottom: row.bottom.min(clip.bottom),
                ..row
            };
            let (track_title, artist, duration, current, action) = if local {
                let i = card_tracks[index];
                let (t, a) = m.info(i);
                let duration = m.media.tracks.get(i).map_or(0., |t| t.duration as f32);
                (
                    t.to_string(),
                    a.to_string(),
                    duration,
                    i == m.index(),
                    Cmd::Play(i),
                )
            } else {
                let i = if rec { card_recommend[index] } else { index };
                let songs = if rec {
                    &m.online.recommend
                } else {
                    &m.online.songs
                };
                let Some(song) = songs.get(i) else {
                    continue;
                };
                let current = m.shell.current.as_ref().is_some_and(|(id, s)| {
                    *id == m.index() && s.source == song.source && s.id == song.id
                });
                (
                    song.title.clone(),
                    song.artist.clone(),
                    song.duration as f32,
                    current,
                    Cmd::Remote(i, rec),
                )
            };
            let act = Action::Do(action);
            let (_, row_hover, row_press) = m.effect(Kind::Row, act, hit);
            let hovered = row_hover > 0.001 || inside(hit, m.cursor.0, m.cursor.1);
            if current || hovered || row_press > 0.001 {
                let bg_alpha = if current {
                    0.06 + 0.04 * row_hover + 0.04 * row_press
                } else {
                    0.09 * row_hover.max(if inside(hit, m.cursor.0, m.cursor.1) {
                        0.5
                    } else {
                        0.
                    }) + 0.05 * row_press
                };
                self.p.fill(
                    scale(16., top + 2., 328., 38.),
                    8. * ky,
                    c,
                    alpha * bg_alpha,
                );
            }
            let shift_x = 1.6 * row_hover * (1. - row_press);
            self.p.text(
                &track_title,
                scale(20. + shift_x, top + 3., 245., 18.),
                12.5 * ky,
                Bold,
                if current { 0xfa2d48 } else { c },
                a * alpha,
            )?;
            self.p.text(
                &artist,
                scale(20. + shift_x, top + 21., 245., 17.),
                10.5 * ky,
                Text,
                secondary,
                b * alpha,
            )?;
            if current {
                draw_wave_indicator(
                    &self.p.dc,
                    scale(268., top + 12., 16., 18.),
                    m.playing(),
                    m.time(),
                    rgba(0xfa2d48, alpha),
                )?;
            }
            self.p.text(
                &time(duration),
                scale(289., top, 50., 42.),
                11. * ky,
                Center,
                secondary,
                b * alpha,
            )?;
            m.hotspots.push((hit, act));
        }
        if shelf && m.online.loading_content() && count > 0 {
            let footer_top = 55. + count as f32 * 42. - offset;
            if footer_top < 346. {
                self.p.loading_compact(
                    m,
                    scale(16., footer_top, 328., 32.),
                    "正在加载更多曲目…",
                    true,
                    alpha,
                )?;
            }
        }
        self.p.unclip();
        if count > 7 {
            let h = (291. * 291. / (42. * count as f32)).max(26.);
            self.p.fill(
                scale(345., 55. + (291. - h) * offset / m.shell.panel_limit, 3., h),
                1.5,
                secondary,
                alpha * 0.26,
            );
        }
        Ok(())
    }
}
