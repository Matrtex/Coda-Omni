// 搜索与新发现共享的单曲矩阵视图：按可视行虚拟化绘制，支持展开收起与流体悬停按压。
use super::{
    super::{
        badges::{resolve_badge, responsive_columns, should_show_badge, subtitle_link_rects},
        X,
    },
    SECTION_EXPAND_SONGS, SECTION_SONGS,
};
use crate::{
    interactions::{scaled, Kind},
    model::{Action, Model},
    paint::{inside, rect, Font::*},
    shell::Cmd,
    view::{ink, time, Scene},
};
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pages) enum SongRowItem {
    Local(usize),
    Online { index: usize, recommend: bool },
}

/// 默认展示 4×列数 首单曲，保证单曲、歌手、专辑同屏呈现；展开或进入单曲页时显示全部。
pub(in crate::pages) fn visible_song_count(total: usize, cols: usize, expanded: bool) -> usize {
    if expanded {
        total
    } else {
        total.min(cols.saturating_mul(4))
    }
}

impl Scene {
    /// 搜索页单曲矩阵：直接按可视索引访问本地与在线曲库，万级曲库下零中间拷贝。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn search_song_matrix(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        heading: &str,
        total: usize,
        allow_badge: bool,
        expanded: bool,
        single_section: bool,
    ) -> Result<f32> {
        let local_len = m.shell.selection.len();
        self.render_song_matrix(
            m,
            t,
            w,
            heading,
            total,
            allow_badge,
            expanded,
            single_section,
            |m, pos| {
                if let Some(&local) = m.shell.selection.get(pos) {
                    Some(SongRowItem::Local(local))
                } else {
                    let idx = pos.checked_sub(local_len)?;
                    (idx < m.online.songs.len()).then_some(SongRowItem::Online {
                        index: idx,
                        recommend: false,
                    })
                }
            },
        )
    }

    /// 新发现页单曲矩阵：复用同一套响应式网格、折叠展开与单曲行流体交互。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::pages) fn song_matrix_section(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        heading: &str,
        items: &[SongRowItem],
        allow_badge: bool,
        expanded: bool,
        single_section: bool,
    ) -> Result<f32> {
        self.render_song_matrix(
            m,
            t,
            w,
            heading,
            items.len(),
            allow_badge,
            expanded,
            single_section,
            |_, pos| items.get(pos).copied(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_song_matrix(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        heading: &str,
        total: usize,
        allow_badge: bool,
        expanded: bool,
        single_section: bool,
        entry_at: impl Fn(&Model, usize) -> Option<SongRowItem>,
    ) -> Result<f32> {
        let cols = responsive_columns(w + 18., 340., 2, 4);
        let gap = 16.;
        let col_w = (w - gap * (cols - 1) as f32) / cols as f32;
        let collapsed_cap = cols * 4;
        let shown = visible_song_count(total, cols, expanded);
        let (trailing, trailing_cmd) = if single_section {
            (Some(format!("共 {total} 首")), None)
        } else if total > collapsed_cap {
            let label = if expanded {
                "收起".to_owned()
            } else {
                format!("全部 {total} 首")
            };
            (Some(label), Some(Cmd::SearchSection(SECTION_EXPAND_SONGS)))
        } else {
            (None, None)
        };
        self.section_title_action(
            m,
            t,
            heading,
            SECTION_SONGS,
            trailing.as_deref(),
            trailing_cmd,
        )?;

        let start = t + 38.;
        let row_h = 56.;
        let rows = shown.div_ceil(cols);
        let show_badge = allow_badge && should_show_badge(&m.online.selected);

        let first = ((-start / row_h).floor().max(0.) as usize).min(rows);
        let end = (((self.h - start) / row_h).ceil().max(0.) as usize).min(rows);
        for r_idx in first..end {
            let y = start + r_idx as f32 * row_h;
            if y + row_h < 0. || y > self.h {
                continue;
            }
            for c_idx in 0..cols {
                let pos = r_idx * cols + c_idx;
                if pos >= shown {
                    break;
                }
                let Some(entry) = entry_at(m, pos) else {
                    break;
                };
                let x = X + c_idx as f32 * (col_w + gap);
                self.draw_song_row(m, x, y, col_w, entry, show_badge)?;
            }
        }
        Ok(start + rows as f32 * row_h + 22.)
    }

    fn draw_song_row(
        &self,
        m: &mut Model,
        x: f32,
        y: f32,
        col_w: f32,
        entry: SongRowItem,
        show_badge: bool,
    ) -> Result<()> {
        let c = ink(m);
        let cell = rect(x, y, col_w, 54.);
        let (title, subtitle, duration, badge, action, cover) = match entry {
            SongRowItem::Local(id) => {
                let (title, artist) = m.info(id);
                let album = m.media.tracks.get(id).map_or("", |t| t.album.as_str());
                let dur = m.media.tracks.get(id).map_or(0., |t| t.duration as f32);
                let sub = if album.is_empty() {
                    artist.to_owned()
                } else {
                    format!("{artist} · {album}")
                };
                let badge = show_badge.then(|| resolve_badge("local", &m.online.plugins));
                (
                    title.to_owned(),
                    sub,
                    dur,
                    badge,
                    Action::Do(Cmd::Play(id)),
                    Ok(id),
                )
            }
            SongRowItem::Online { index, recommend } => {
                let song = if recommend {
                    &m.online.recommend[index]
                } else {
                    &m.online.songs[index]
                };
                let sub = if song.album.is_empty() {
                    song.artist.clone()
                } else {
                    format!("{} · {}", song.artist, song.album)
                };
                let badge = show_badge.then(|| resolve_badge(&song.source, &m.online.plugins));
                (
                    song.title.clone(),
                    sub,
                    song.duration as f32,
                    badge,
                    Action::Do(Cmd::Remote(index, recommend)),
                    Err(song.cover.clone()),
                )
            }
        };

        let (face, hover, press) = m.effect(Kind::Row, action, cell);
        let visual = scaled(face, 1. - 0.016 * press, 0.8 * press);
        let dy = visual.top - cell.top;
        if hover > 0.001 || press > 0.001 {
            let base = if m.light { 0.045 } else { 0.075 };
            self.p.fill(visual, 10., c, base * hover + 0.038 * press);
        }

        // 先注册整行热点，再叠放红心与歌手/专辑子链接，避免误触播放。
        m.register(cell, action);

        let art_x = visual.left + 6.;
        let art_r = rect(art_x, y + 6. + dy, 42., 42.);
        match cover {
            Ok(local_id) => {
                self.p.queue_cover(m, local_id);
                self.p.image(local_id, art_r, 8., false, 1.)?;
            }
            Err(url) => self.remote_image(m, &url, art_r, 8.)?,
        }

        let mut right = visual.right - 6.;
        let dur_w = 38.;
        self.p.text(
            &time(duration),
            rect(right - dur_w, y + dy, dur_w, 54.),
            11.,
            Center,
            c,
            0.46 + 0.14 * hover,
        )?;
        right -= dur_w + 4.;
        if let Some(ref b) = badge {
            let bw = self.song_badge(m, right, y + 27. + dy, b)?;
            right -= bw + 6.;
        }
        if matches!(entry, SongRowItem::Online { .. }) {
            right -= 27.;
        }

        let (sc, sa) = crate::view::sub_ink(m);
        let text_x = art_x + 50.;
        let text_w = (right - text_x).max(32.);
        self.p.text(
            &title,
            rect(text_x, y + 8. + dy, text_w, 19.),
            13.8,
            Semi,
            c,
            1.,
        )?;

        let sub_r = rect(text_x, y + 28. + dy, text_w, 17.);
        if let SongRowItem::Online { index, recommend } = entry {
            self.remote_heart(m, index, recommend, rect(right, y + 14. + dy, 26., 26.))?;
            let song = if recommend {
                &m.online.recommend[index]
            } else {
                &m.online.songs[index]
            };
            let artist = song.artist.trim().to_owned();
            let album = song.album.trim().to_owned();
            let link_artist = song.artist_shelf().is_some();
            let link_album = song.album_shelf().is_some();
            let seg = subtitle_link_rects(&self.p, sub_r, 11.8, &artist, &album, Some(0.56));
            if let (Some(hit), Some(draw)) = (seg.artist, seg.artist_draw) {
                let artist_hot = link_artist && inside(hit, m.cursor.0, m.cursor.1);
                self.p.text(
                    &artist,
                    draw,
                    11.8,
                    Text,
                    if artist_hot { c } else { sc },
                    if artist_hot { 1. } else { sa },
                )?;
                if link_artist {
                    m.register(hit, Action::Do(Cmd::SongDetail(index, recommend, true)));
                }
            }
            if let Some(sep_r) = seg.sep {
                self.p.text(" · ", sep_r, 11.8, Text, sc, sa)?;
            }
            if let (Some(hit), Some(draw)) = (seg.album, seg.album_draw) {
                let album_hot = link_album && inside(hit, m.cursor.0, m.cursor.1);
                self.p.text(
                    &album,
                    draw,
                    11.8,
                    Text,
                    if album_hot { c } else { sc },
                    if album_hot { 1. } else { sa },
                )?;
                if link_album {
                    m.register(hit, Action::Do(Cmd::SongDetail(index, recommend, false)));
                }
            }
        } else {
            self.p.text(&subtitle, sub_r, 11.8, Text, sc, sa)?;
        }

        let divider_a = (if m.light { 0.05 } else { 0.08 }) * (1. - 0.65 * hover);
        if divider_a > 0.005 {
            self.p.fill(
                rect(text_x, y + 53.35, (col_w - 58.).max(1.), 0.65),
                0.,
                c,
                divider_a,
            );
        }
        Ok(())
    }
}
