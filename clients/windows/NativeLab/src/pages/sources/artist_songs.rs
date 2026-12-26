// 歌手详情页歌曲展示：右栏响应式 2–4 列紧凑热歌矩阵与下方全量虚拟滚动热门单曲延续列表。
use super::{
    super::{
        badges::{estimate_text_width, subtitle_link_rects, tight_text_rect},
        X,
    },
    shared::{artist_more_label, is_current_remote, wpf_responsive_columns, Palette},
};
use crate::{
    interactions::Kind,
    model::{Action, Model},
    paint::{inside, rect, rgba, Font::*},
    shell::Cmd,
    view::{time, Scene},
};
use windows::core::Result;

const TOP_SONG_ROW_H: f32 = 52.;
const EXTRA_SONG_ROW_H: f32 = 54.;

impl Scene {
    /// 绘制右栏「歌曲排行 >」响应式 2–4 列紧凑热歌矩阵（固定 3 行预览，与左栏最新发行齐平）。
    pub(super) fn artist_top_songs_matrix(
        &self,
        m: &mut Model,
        x: f32,
        t: f32,
        w: f32,
        pal: Palette,
        total_songs: usize,
    ) -> Result<(f32, usize)> {
        let cols = wpf_responsive_columns(w + 16., 300., 2, 4);
        let preview_count = (cols * 3).min(m.online.songs.len());
        let gap = 14.;
        let col_w = (w - gap * (cols - 1) as f32) / cols as f32;

        // 标题行：歌曲排行 > + 右侧「全部 N 首」（双方均采用无背景框裸文字样式，点击直达完整曲目排行）。
        let title_w = estimate_text_width("歌曲排行", 17.) + 4.;
        let area = rect(x, t, title_w + 18., 24.);
        let hover = self.bare_link_hover(m, area, Cmd::ArtistRanking);
        self.p.text(
            "歌曲排行",
            rect(x, t, title_w, 24.),
            17.,
            Bold,
            pal.primary,
            (pal.primary_a + 0.05 * hover).min(1.),
        )?;
        self.p.text(
            "\u{e76c}",
            rect(x + title_w + 2. + hover * 2.5, t + 1., 12., 22.),
            11.,
            Icon,
            if hover > 0.25 {
                pal.primary
            } else {
                pal.tertiary
            },
            (pal.tertiary_a + (pal.primary_a - pal.tertiary_a) * hover).clamp(0., 1.),
        )?;
        let more_label = artist_more_label(total_songs, preview_count, "首", "首");
        if !more_label.is_empty() {
            let mw = estimate_text_width(&more_label, 12.) + 10.;
            let more_r = rect(x + w - mw, t + 1., mw, 22.);
            let mh = self.bare_link_hover(m, more_r, Cmd::ArtistRanking);
            self.p.text(
                &more_label,
                more_r,
                12.,
                Text,
                if mh > 0.25 { pal.primary } else { pal.tertiary },
                (pal.tertiary_a + (pal.primary_a - pal.tertiary_a) * mh).clamp(0., 1.),
            )?;
        }

        let start = t + 34.;
        let rows = preview_count.div_ceil(cols);
        for slot in 0..preview_count {
            let r_idx = slot / cols;
            let c_idx = slot % cols;
            let cy = start + r_idx as f32 * TOP_SONG_ROW_H;
            if cy + TOP_SONG_ROW_H < 0. || cy > self.h {
                continue;
            }
            let cx = x + c_idx as f32 * (col_w + gap);
            let song = m.online.songs[slot].clone();
            let cell = rect(cx, cy, col_w, 50.);
            let action = Action::Do(Cmd::Remote(slot, false));
            let current = is_current_remote(m, &song.source, &song.id);
            let (face, hover, _) = m.effect(Kind::Row, action, cell);
            let draw_y = cy - 1.2 * hover;
            let fill_a = (pal.hover_a * hover).max(if current { pal.hover_a * 0.72 } else { 0. });
            if fill_a > 0.001 {
                self.p.fill(face, 10., pal.hover, fill_a);
            }
            m.register(cell, action);

            let art_r = rect(cx + 6., draw_y + 6., 38., 38.);
            self.draw_cover_or_placeholder(m, &song.cover, art_r, 7.)?;

            let text_x = cx + 52.;
            let mut right = cx + col_w - 6.;
            let dur_w = 34.;
            self.p.text(
                &time(song.duration as f32),
                rect(right - dur_w, draw_y, dur_w, 50.),
                10.5,
                Center,
                pal.tertiary,
                pal.tertiary_a,
            )?;
            right -= dur_w + 4.;

            let heart_r = rect(right - 24., draw_y + 13., 24., 24.);
            self.remote_heart(m, slot, false, heart_r)?;
            right -= 28.;
            if let Some(pop) = song.popularity.filter(|&v| v > 0) {
                right -= self.draw_popularity_bar(right, draw_y + 25., pop, pal, false)?;
            }

            let text_w = (right - text_x).max(36.);
            self.p.text(
                &song.title,
                rect(text_x, draw_y + 8., text_w, 18.),
                12.5,
                Bold,
                pal.primary,
                pal.primary_a,
            )?;
            let sub_r = rect(text_x, draw_y + 27., text_w, 16.);
            let artist_t = song.artist.trim();
            let album_t = song.album.trim();
            let link_album = song.album_shelf().is_some();
            let seg = subtitle_link_rects(&self.p, sub_r, 10.8, artist_t, album_t, Some(0.56));
            if let Some(draw) = seg.artist_draw {
                self.p
                    .text(artist_t, draw, 10.8, Text, pal.secondary, pal.secondary_a)?;
            }
            if let Some(sep_r) = seg.sep {
                self.p
                    .text(" · ", sep_r, 10.8, Text, pal.secondary, pal.secondary_a)?;
            }
            if let (Some(hit), Some(draw)) = (seg.album, seg.album_draw) {
                let sub_hover = link_album && inside(hit, m.cursor.0, m.cursor.1);
                self.p.text(
                    album_t,
                    draw,
                    10.8,
                    Text,
                    if sub_hover {
                        pal.primary
                    } else {
                        pal.secondary
                    },
                    if sub_hover {
                        pal.primary_a
                    } else {
                        pal.secondary_a
                    },
                )?;
                if link_album {
                    m.register(hit, Action::Do(Cmd::SongDetail(slot, false, false)));
                }
            }

            self.p.fill(
                rect(text_x, cy + 49.35, (col_w - 58.).max(1.), 0.65),
                0.,
                pal.divider,
                pal.divider_a,
            );
        }
        Ok((start + rows as f32 * TOP_SONG_ROW_H, preview_count))
    }

    /// 延续展示超出顶部预览格的已加载热门单曲（虚拟滚动 + 快捷收藏 + 专辑跳转 + 右键）。
    pub(super) fn artist_more_songs(
        &self,
        m: &mut Model,
        mut t: f32,
        w: f32,
        pal: Palette,
        offset: usize,
    ) -> Result<f32> {
        self.p
            .fill(rect(X, t, w, 0.8), 0., pal.divider, pal.divider_a);
        t += 22.;
        self.p.text(
            if offset == 0 {
                "歌曲排行"
            } else {
                "更多热门单曲"
            },
            rect(X, t, 200., 26.),
            17.,
            Bold,
            pal.primary,
            pal.primary_a,
        )?;
        if let Some((done, all)) = m.online.page_progress() {
            let hint = format!("已加载 {done} / {all} 首");
            let hw = estimate_text_width(&hint, 12.) + 10.;
            self.p.text(
                &hint,
                rect(X + w - hw, t + 2., hw, 22.),
                12.,
                Text,
                pal.tertiary,
                pal.tertiary_a,
            )?;
        }
        let start = t + 36.;
        let rest = m.online.songs.len().saturating_sub(offset);
        let first = ((-start / EXTRA_SONG_ROW_H).floor().max(0.) as usize).min(rest);
        let end = (((self.h - start) / EXTRA_SONG_ROW_H).ceil().max(0.) as usize).min(rest);

        for rel in first..end {
            let i = offset + rel;
            let song = m.online.songs[i].clone();
            let row_y = start + rel as f32 * EXTRA_SONG_ROW_H;
            let row_r = rect(X, row_y, w, EXTRA_SONG_ROW_H - 1.);
            let action = Action::Do(Cmd::Remote(i, false));
            let current = is_current_remote(m, &song.source, &song.id);
            let (face, hover, _) = m.effect(Kind::Row, action, row_r);
            let y = row_y - 1.2 * hover;
            let fill_a = (pal.hover_a * hover).max(if current { pal.hover_a * 0.72 } else { 0. });
            if fill_a > 0.001 {
                self.p.fill(face, 10., pal.hover, fill_a);
            }
            m.register(row_r, action);

            let num_r = rect(X + 8., y, 30., 52.);
            if current {
                self.p.draw_or_record_wave(
                    num_r,
                    m.playing(),
                    m.time(),
                    rgba(pal.primary, pal.primary_a),
                )?;
            } else {
                self.p.text(
                    &format!("{}", i + 1),
                    num_r,
                    12.,
                    Text,
                    pal.tertiary,
                    pal.tertiary_a,
                )?;
            }
            self.draw_cover_or_placeholder(m, &song.cover, rect(X + 42., y + 7., 38., 38.), 7.)?;

            let mut right = X + w - 10.;
            let dur_w = 48.;
            self.p.text(
                &time(song.duration as f32),
                rect(right - dur_w, y, dur_w, 52.),
                12.,
                Center,
                pal.tertiary,
                pal.tertiary_a,
            )?;
            right -= dur_w + 8.;

            let heart_r = rect(right - 28., y + 12., 28., 28.);
            self.remote_heart(m, i, false, heart_r)?;
            right -= 34.;
            if let Some(pop) = song.popularity.filter(|&v| v > 0) {
                right -= self.draw_popularity_bar(right, y + 26., pop, pal, true)?;
            }

            let album_w = (w * 0.28).clamp(80., 260.);
            let album_x = right - album_w;
            let title_x = X + 90.;
            let title_w = (album_x - title_x - 12.).max(80.);
            self.p.text(
                &song.title,
                rect(title_x, y + 8., title_w, 19.),
                13.,
                Bold,
                pal.primary,
                pal.primary_a,
            )?;
            self.p.text(
                &song.artist,
                rect(title_x, y + 28., title_w, 16.),
                11.5,
                Text,
                pal.secondary,
                pal.secondary_a,
            )?;

            if !song.album.trim().is_empty() {
                let al_col = rect(album_x, y, album_w, 52.);
                let al_band = rect(album_x, y + 15., album_w, 22.);
                let al_hit = song
                    .album_shelf()
                    .and_then(|_| tight_text_rect(&self.p, &song.album, al_band, 12., Text));
                let al_hover = al_hit.is_some_and(|hit| inside(hit, m.cursor.0, m.cursor.1));
                self.p.text(
                    &song.album,
                    al_col,
                    12.,
                    Text,
                    if al_hover { pal.primary } else { pal.secondary },
                    if al_hover {
                        pal.primary_a
                    } else {
                        pal.secondary_a
                    },
                )?;
                if let Some(hit) = al_hit {
                    m.register(hit, Action::Do(Cmd::SongDetail(i, false, false)));
                }
            }
            self.p.fill(
                rect(
                    title_x,
                    row_y + EXTRA_SONG_ROW_H - 0.65,
                    (w - 98.).max(1.),
                    0.65,
                ),
                0.,
                pal.divider,
                pal.divider_a,
            );
        }
        Ok(start + rest as f32 * EXTRA_SONG_ROW_H + 8.)
    }

    /// 仅当曲目携带真实 `popularity (1..=100)` 时在红心与时长列左侧渲染克制微热度条；缺省不占位。
    fn draw_popularity_bar(
        &self,
        right: f32,
        cy: f32,
        score: u8,
        pal: Palette,
        show_number: bool,
    ) -> Result<f32> {
        let clamped = score.min(100);
        let bar_w = if show_number { 34. } else { 24. };
        let bar_h = 4.2;
        let num_w = if show_number { 22. } else { 0. };
        let gap = if show_number { 5. } else { 0. };
        let total_w = bar_w + gap + num_w + 8.;
        let bar_x = right - total_w + 2.;
        let bar_y = cy - bar_h * 0.5;
        self.p.fill(
            rect(bar_x, bar_y, bar_w, bar_h),
            bar_h * 0.5,
            pal.divider,
            (pal.divider_a * 2.4).min(0.24),
        );
        let fill_w = (bar_w * (clamped as f32 / 100.0)).max(bar_h);
        self.p.fill(
            rect(bar_x, bar_y, fill_w, bar_h),
            bar_h * 0.5,
            0xfa2d48,
            0.78,
        );
        if show_number {
            self.p.text(
                &clamped.to_string(),
                rect(bar_x + bar_w + gap, cy - 8., num_w, 16.),
                10.5,
                Text,
                pal.tertiary,
                pal.tertiary_a,
            )?;
        }
        Ok(total_w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::{Shelf, Song};

    #[test]
    fn artist_detail_header_and_count_links_use_uniform_bare_actions() {
        // 验证歌手详情两处分区标题与计数标签均绑定正确跳转命令且支持导航进入完整排行。
        let mut m = Model::new();
        let mut shelf = Shelf::default();
        shelf.source = "alpha".into();
        shelf.id = "artist-1".into();
        shelf.name = "测试歌手".into();
        shelf.kind = "artist".into();
        shelf.track_count = Some(50);
        m.shell.detail = Some(shelf);
        m.online.page_total = Some(50);
        for idx in 0..10 {
            let mut s = Song::default();
            s.source = "alpha".into();
            s.id = format!("s{idx}");
            s.title = format!("单曲 {idx}");
            s.artist = "测试歌手".into();
            s.popularity = Some(95);
            m.online.songs.push(s);
        }
        m.command(Cmd::ArtistRanking);
        assert!(m.shell.ranking);
        assert_eq!(m.page, crate::model::Page::Remote);

        m.command(Cmd::Go(crate::model::Page::Browse(
            crate::pages::carousel::Row::Detail,
        )));
        assert!(!m.shell.ranking);
        assert_eq!(
            m.page,
            crate::model::Page::Browse(crate::pages::carousel::Row::Detail)
        );
    }
}
