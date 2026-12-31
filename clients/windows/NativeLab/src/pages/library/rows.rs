// 资料库曲目按行排布。布局和命中使用固定槽位，动效只变换内容；支持详情页自动反色色板。
use super::{super::sources::shared::Palette, *};
use windows_numerics::Matrix3x2;
#[derive(Clone, Copy, PartialEq)]
pub(in crate::pages) enum Group {
    Selection,
    Remote,
    Recommended,
}
struct Grid {
    cols: usize,
    stride: f32,
    row: f32,
    top: f32,
}
impl Grid {
    fn new(width: f32, top: f32, compact: bool) -> Self {
        let width = width + 28.;
        let cols = (((width + 14.) / 440.).floor() as usize).clamp(2, 10);
        Self {
            cols,
            stride: width / cols as f32,
            row: if compact { 48. } else { 60. },
            top,
        }
    }
    fn slot(&self, i: usize) -> Rect {
        rect(
            X + (i % self.cols) as f32 * self.stride,
            self.top + (i / self.cols) as f32 * self.row,
            self.stride - 22.,
            self.row - 2.,
        )
    }
}
impl Scene {
    pub(super) fn track_grid(&self, m: &mut Model, start: f32, group: Group) -> Result<f32> {
        self.track_grid_themed(m, start, group, None)
    }

    pub(in crate::pages) fn track_grid_themed(
        &self,
        m: &mut Model,
        start: f32,
        group: Group,
        pal: Option<Palette>,
    ) -> Result<f32> {
        let n = match group {
            Group::Remote => m.online.songs.len(),
            Group::Recommended => m.online.recommend.len(),
            Group::Selection => m.shell.selection.len(),
        };
        let grid = Grid::new(self.w - X - 36., start, m.shell.prefs.compact);
        let first = ((-start - 4.) / grid.row).floor().max(0.) as usize * grid.cols;
        let last = ((self.h - start + 4.) / grid.row).ceil().max(0.) as usize * grid.cols;
        for i in first..n.min(last) {
            let r = grid.slot(i);
            let cmd = match group {
                Group::Selection => Cmd::Play(m.shell.selection[i]),
                _ => Cmd::Remote(i, group == Group::Recommended),
            };
            let action = Action::Do(cmd);
            let (face, h, _) = m.effect(Kind::Row, action, r);
            m.register(r, action);
            if h > 0.001 || (face.left - r.left).abs() > 0.01 || (face.top - r.top).abs() > 0.01 {
                let k = (face.right - face.left) / (r.right - r.left).max(1.);
                let mut old = Matrix3x2::default();
                unsafe {
                    self.p.dc.GetTransform(&mut old);
                }
                self.p
                    .matrix(transform(k, face.left - r.left * k, face.top - r.top * k) * old);
                let row = self.library_row(m, r, cmd, h, pal);
                self.p.matrix(old);
                row?;
            } else {
                self.library_row(m, r, cmd, h, pal)?;
            }
        }
        Ok(start + n.div_ceil(grid.cols) as f32 * grid.row)
    }
    fn library_row(&self, m: &mut Model, r: Rect, cmd: Cmd, h: f32, pal: Option<Palette>) -> Result<()> {
        let p = &self.p;
        let c = pal.map_or_else(|| ink(m), |v| v.primary);
        let (default_sc, default_sa) = crate::view::sub_ink(m);
        let sub_col = pal.map_or(default_sc, |v| v.primary);
        let sub_a = pal.map_or(default_sa, |v| v.secondary_a);
        let dur_col = pal.map_or(default_sc, |v| v.primary);
        let dur_a = pal.map_or(default_sa, |v| v.tertiary_a);
        let badge_col = pal.map_or(c, |v| v.badge);
        let badge_a = pal.map_or(if m.light { 0.055 } else { 0.08 }, |v| v.badge_a);
        let div_col = pal.map_or(c, |v| v.divider);
        let div_a = pal.map_or(if m.light { 0.06 } else { 0.075 }, |v| v.divider_a);
        let hover_col = pal.map_or(c, |v| v.hover);
        let hover_a = pal.map_or(if m.light { 0.04 } else { 0.07 }, |v| v.hover_a);
        let height = r.bottom - r.top;
        let size = height - 12.;
        let art = rect(r.left + 6., r.top + 6., size, size);
        let x = art.right + 10.;
        let mid = (r.top + r.bottom) * 0.5;
        if h > 0.001 {
            p.fill(r, 11., hover_col, hover_a * h);
        }
        let (title, artist, album, platform, duration, current) = match cmd {
            Cmd::Play(id) => {
                let (title, artist) = m.info(id);
                let track = m.media.tracks.get(id);
                let name = m
                    .shell
                    .streams
                    .get(&id)
                    .map_or("本地", |s| source(m, &s.source));
                p.image(id, art, 8., false, 1.)?;
                (
                    title.to_owned(),
                    artist.to_owned(),
                    track.map_or_else(String::new, |t| t.album.clone()),
                    name.to_owned(),
                    track.map_or(0., |t| t.duration as f32),
                    m.display_index() == id,
                )
            }
            Cmd::Remote(i, rec) => {
                let song = if rec {
                    &m.online.recommend[i]
                } else {
                    &m.online.songs[i]
                };
                let current = m
                    .shell
                    .streams
                    .get(&m.display_index())
                    .is_some_and(|s| s.id == song.id && s.source == song.source);
                let cover = song.cover.clone();
                let parts = (
                    song.title.clone(),
                    song.artist.clone(),
                    song.album.clone(),
                    source(m, &song.source).to_owned(),
                    song.duration as f32,
                    current,
                );
                self.remote_image(m, &cover, art, 8.)?;
                parts
            }
            _ => unreachable!(),
        };
        if h > 0.001 {
            p.fill(art, 8., 0, 0.33 * h);
            p.text("\u{e768}", art, 18., Icon, 0xffffff, h.min(1.))?;
        }
        let available = r.right - x;
        let dx = if duration >= 3600. { 56. } else { 39. };
        let badge_width = (badges::estimate_text_width(&platform, 10.) + 12.).min(90.);
        let mut edge = r.right - dx;
        p.text(
            &time(duration),
            rect(edge + 4., r.top, dx - 4., height),
            12.,
            Center,
            dur_col,
            dur_a,
        )?;
        if available > dx + badge_width + 114. && !platform.is_empty() {
            edge -= badge_width;
            let badge = rect(edge, mid - 8.5, badge_width, 17.);
            p.fill(badge, 5., badge_col, badge_a);
            p.text(&platform, badge, 10., Center, c, 0.8)?;
        }
        let over = inside(r, m.cursor.0, m.cursor.1);
        let heart = rect(edge - 32., mid - 15., 30., 30.);
        if h > 0.001 && heart.left > x + 75. && m.shell.panel.is_none() {
            let before = m.hotspots.len();
            let alpha = h.min(1.);
            let target = match cmd {
                Cmd::Remote(i, rec) => Some((
                    Action::Do(Cmd::RemoteFavorite(i, rec)),
                    m.remote_liked(i, rec),
                )),
                Cmd::Play(id) => Some((
                    Action::Do(Cmd::Favorite(id)),
                    m.favorite_checked(id),
                )),
                _ => None,
            };
            if let Some((action, liked)) = target {
                m.register(heart, action);
                let (face, hover, _) = m.effect(Kind::Circle, action, heart);
                let color = if liked { 0xfa2d48 } else { c };
                if hover > 0. {
                    p.fill(face, (face.bottom - face.top) * 0.5, color, hover * 0.11 * alpha);
                }
                p.text(
                    if liked { "\u{eb52}" } else { "\u{eb51}" },
                    face,
                    14. * (face.right - face.left) / (heart.right - heart.left).max(1.),
                    Icon,
                    color,
                    (0.92 + 0.08 * hover) * alpha,
                )?;
            }
            if !over {
                m.hotspots.truncate(before);
            }
            edge -= 32. * alpha;
        }
        let width = (edge - x - 9.).max(12.);
        p.text(
            &title,
            rect(x, mid - 19., width, 21.),
            14.,
            Semi,
            if current { 0xfa2d48 } else { c },
            1.,
        )?;
        let sub_r = rect(x, mid + 1., width, 18.);
        if let Cmd::Remote(i, rec) = cmd {
            let s = if rec {
                &m.online.recommend[i]
            } else {
                &m.online.songs[i]
            };
            let link_artist = s.artist_shelf().is_some();
            let link_album = s.album_shelf().is_some();
            let artist_t = artist.trim();
            let album_t = album.trim();
            let seg = badges::subtitle_link_rects(p, sub_r, 12., artist_t, album_t, None);
            if let (Some(hit), Some(draw)) = (seg.artist, seg.artist_draw) {
                let hot = link_artist && inside(hit, m.cursor.0, m.cursor.1);
                p.text(artist_t, draw, 12., Text, if hot { c } else { sub_col }, if hot { 1. } else { sub_a })?;
                if link_artist {
                    m.register(hit, Action::Do(Cmd::SongDetail(i, rec, true)));
                }
            }
            if let Some(sep_r) = seg.sep {
                p.text(" · ", sep_r, 12., Text, sub_col, sub_a)?;
            }
            if let (Some(hit), Some(draw)) = (seg.album, seg.album_draw) {
                let hot = link_album && inside(hit, m.cursor.0, m.cursor.1);
                p.text(album_t, draw, 12., Text, if hot { c } else { sub_col }, if hot { 1. } else { sub_a })?;
                if link_album {
                    m.register(hit, Action::Do(Cmd::SongDetail(i, rec, false)));
                }
            }
        } else {
            let sub = if artist.is_empty() {
                album.clone()
            } else if album.is_empty() {
                artist.clone()
            } else {
                format!("{artist} · {album}")
            };
            p.text(&sub, sub_r, 12., Text, sub_col, sub_a)?;
        }
        p.fill(
            rect(x, r.bottom - 0.7, r.right - x, 0.7),
            0.,
            div_col,
            div_a,
        );
        Ok(())
    }
}
#[test]
fn playlist_grid_matches_reference_at_normal_and_wide_widths() {
    let g = Grid::new(968., 270., false);
    assert_eq!((g.cols, g.stride, g.row), (2, 498., 60.));
    assert_eq!(
        (g.slot(0).left, g.slot(1).left, g.slot(2).top),
        (276., 774., 330.)
    );
    assert_eq!(g.slot(0).bottom - g.slot(0).top, 58.);
    let wide = Grid::new(1500., 220., false);
    assert_eq!(wide.cols, 3);
    assert_eq!(wide.slot(3).top, 280.);
}

#[test]
fn track_slots_use_extra_columns_without_overflow_on_4k() {
    for (width, cols) in [(920., 2), (1280., 2), (1920., 3), (2560., 5), (3840., 8), (5120., 10)] {
        let grid = Grid::new(width - X - 36., 120., false);
        assert_eq!(grid.cols, cols);
        assert!(grid.slot(cols - 1).right < width);
        assert!(grid.slot(0).right < grid.slot(1).left);
    }
}
