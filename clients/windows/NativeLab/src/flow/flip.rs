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

pub(super) const ROW_PITCH: f32 = 46.;
const CARD_SIDE: f32 = 360.;
const LIST_TOP: f32 = 54.;
const LIST_HEIGHT: f32 = 292.;
const PILL_X: f32 = 12.;
const PILL_W: f32 = 336.;
const PILL_INSET_Y: f32 = 2.;
const PILL_H: f32 = 42.;
const CONTENT_PAD_X: f32 = 10.;
const TEXT_X: f32 = PILL_X + CONTENT_PAD_X;
const TEXT_W: f32 = 248.;
const WAVE_X: f32 = 278.;
const WAVE_W: f32 = 16.;
const WAVE_H: f32 = 18.;
const DUR_W: f32 = 40.;
const DUR_X: f32 = PILL_X + PILL_W - CONTENT_PAD_X - DUR_W;
const BACK_W: f32 = 66.;
const BACK_X: f32 = PILL_X + PILL_W - BACK_W;
const SCROLLBAR_X: f32 = 353.;
const SCROLLBAR_W: f32 = 3.;

#[derive(Clone, Copy, Debug)]
struct FlipRowGeometry {
    pill: Rect,
    title: Rect,
    artist: Rect,
    wave: Rect,
    duration: Rect,
}

fn flip_row_geometry(top: f32) -> FlipRowGeometry {
    FlipRowGeometry {
        pill: rect(PILL_X, top + PILL_INSET_Y, PILL_W, PILL_H),
        title: rect(TEXT_X, top + 6., TEXT_W, 17.),
        artist: rect(TEXT_X, top + 24., TEXT_W, 15.),
        wave: rect(WAVE_X, top + 14., WAVE_W, WAVE_H),
        duration: rect(DUR_X, top + PILL_INSET_Y, DUR_W, PILL_H),
    }
}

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
        let scale_rect = |r: Rect| scale(r.left, r.top, r.right - r.left, r.bottom - r.top);
        let bounds = scale(0., 0., CARD_SIDE, CARD_SIDE);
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
            scale(TEXT_X, 14., BACK_X - TEXT_X - 8., 22.),
            14.5 * ky,
            Bold,
            c,
            a * alpha,
        )?;
        let back = scale(BACK_X, 12., BACK_W, 28.);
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
        let back_size = 11.5 * ky * (1. + 0.025 * back_hover - 0.05 * back_press);
        let back_right = back_face.right - CONTENT_PAD_X * kx;
        let back_tw = self
            .p
            .measure_width("返回封面", back_size, Text)
            .min((back_right - back_face.left).max(1.));
        self.p.text(
            "返回封面",
            Rect {
                left: back_right - back_tw,
                right: back_right,
                ..back_face
            },
            back_size,
            Text,
            if back_hover > 0.4 { c } else { secondary },
            alpha * (0.80 + 0.20 * back_hover),
        )?;
        self.p.fill(scale(PILL_X, 46., PILL_W, 0.7), 0., c, 0.12 * alpha);
        let clip = scale(PILL_X, LIST_TOP, PILL_W, LIST_HEIGHT);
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
        m.shell.panel_limit = (count as f32 * ROW_PITCH - LIST_HEIGHT).max(0.);
        m.shell.scroll_to = m.shell.scroll_to.min(m.shell.panel_limit);
        let offset = m.shell.offset.min(m.shell.panel_limit);
        m.hotspots.push((bounds, Action::Do(Cmd::Block)));
        m.hotspots.push((back, Action::Do(Cmd::Dismiss)));
        if count == 0 {
            if has_shelf && (!shelf || m.online.loading_search()) {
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
        let start = (offset / ROW_PITCH).floor() as usize;
        let end = (((offset + LIST_HEIGHT) / ROW_PITCH).ceil() as usize).min(count);
        for index in start..end {
            let top = LIST_TOP + index as f32 * ROW_PITCH - offset;
            let geom = flip_row_geometry(top);
            let row = scale(PILL_X, top, PILL_W, ROW_PITCH);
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
                    0.07 + 0.04 * row_hover + 0.04 * row_press
                } else {
                    0.09 * row_hover.max(if inside(hit, m.cursor.0, m.cursor.1) {
                        0.5
                    } else {
                        0.
                    }) + 0.05 * row_press
                };
                self.p
                    .fill(scale_rect(geom.pill), 10. * ky, c, alpha * bg_alpha);
            }
            let shift_x = 1.6 * row_hover * (1. - row_press);
            let mut title_r = geom.title;
            title_r.left += shift_x;
            let mut artist_r = geom.artist;
            artist_r.left += shift_x;
            self.p.text(
                &track_title,
                scale_rect(title_r),
                12.5 * ky,
                Bold,
                if current { 0xfa2d48 } else { c },
                a * alpha,
            )?;
            self.p.text(
                &artist,
                scale_rect(artist_r),
                10.5 * ky,
                Text,
                secondary,
                b * alpha,
            )?;
            if current {
                draw_wave_indicator(
                    &self.p.dc,
                    scale_rect(geom.wave),
                    m.playing(),
                    m.time(),
                    rgba(0xfa2d48, alpha),
                )?;
            }
            let dur_str = time(duration);
            let dur_size = 11. * ky;
            let dur_box = scale_rect(geom.duration);
            let dur_tw = self
                .p
                .measure_width(&dur_str, dur_size, Text)
                .min((dur_box.right - dur_box.left).max(1.));
            self.p.text(
                &dur_str,
                Rect {
                    left: dur_box.right - dur_tw,
                    ..dur_box
                },
                dur_size,
                Text,
                secondary,
                b * alpha,
            )?;
            m.hotspots.push((hit, act));
        }
        if shelf && m.online.loading_search() && count > 0 {
            let footer_top = LIST_TOP + count as f32 * ROW_PITCH - offset;
            if footer_top < LIST_TOP + LIST_HEIGHT {
                self.p.loading_compact(
                    m,
                    scale(PILL_X, footer_top, PILL_W, 32.),
                    "正在加载更多曲目…",
                    true,
                    alpha,
                )?;
            }
        }
        self.p.unclip();
        if m.shell.panel_limit > 0.5 {
            let h = (LIST_HEIGHT * LIST_HEIGHT / (ROW_PITCH * count as f32)).max(26.);
            self.p.fill(
                scale(
                    SCROLLBAR_X,
                    LIST_TOP + (LIST_HEIGHT - h) * offset / m.shell.panel_limit,
                    SCROLLBAR_W,
                    h,
                ),
                1.5,
                secondary,
                alpha * 0.26,
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flipped_row_pill_insets_clear_edges_scrollbar_and_center_content() {
        let g = flip_row_geometry(LIST_TOP);
        // 高亮底板左右外边距严格视觉对称（均为 12 DIP），右侧滚动条紧贴卡右缘且不压入底板。
        let left_outer = g.pill.left;
        let right_outer = CARD_SIDE - g.pill.right;
        assert!((left_outer - 12.).abs() < 0.01);
        assert!((left_outer - right_outer).abs() < 0.01);
        assert!(SCROLLBAR_X - g.pill.right >= 4.5);
        const {
            assert!(CARD_SIDE - (SCROLLBAR_X + SCROLLBAR_W) >= 3.5);
        }
        // 高亮底板内左右留白严格对称（均为 10 DIP），歌名左缘对齐顶部标题、时长右缘对齐「返回封面」右缘。
        let left_inner = g.title.left - g.pill.left;
        let right_inner = g.pill.right - g.duration.right;
        assert!((left_inner - CONTENT_PAD_X).abs() < 0.01);
        assert!((left_inner - right_inner).abs() < 0.01);
        assert!((g.duration.right - (BACK_X + BACK_W - CONTENT_PAD_X)).abs() < 0.01);
        assert!(g.title.right < g.wave.left);
        assert!(g.wave.right < g.duration.left);
        // 上下内边距均衡，文字块、音浪图标与时长围绕胶囊垂中对齐。
        let pill_cy = (g.pill.top + g.pill.bottom) * 0.5;
        let wave_cy = (g.wave.top + g.wave.bottom) * 0.5;
        let dur_cy = (g.duration.top + g.duration.bottom) * 0.5;
        let text_cy = (g.title.top + g.artist.bottom) * 0.5;
        assert!(g.title.top - g.pill.top >= 3.5);
        assert!(g.pill.bottom - g.artist.bottom >= 4.5);
        assert!((wave_cy - pill_cy).abs() <= 0.5);
        assert!((dur_cy - pill_cy).abs() <= 0.5);
        assert!((text_cy - pill_cy).abs() <= 1.0);
    }
}
