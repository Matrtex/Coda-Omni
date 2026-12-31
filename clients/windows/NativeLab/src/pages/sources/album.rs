// 在线专辑详情页：严格对齐 WPF AlbumDetailPageView 的返回钮、176px 高清封面、可点击歌手、操作按钮与编号曲目列表。
use super::{
    super::{
        badges::{estimate_text_width, tight_text_rect},
        X,
    },
    shared::{
        album_meta_line, find_album_artist_song_index, is_current_remote, platform_label,
        wrapped_text_height, Palette,
    },
};
use crate::{
    glass::Variant,
    interactions::Kind,
    model::{Action, Model},
    paint::{inside, rect, rgba, Font::*},
    shell::Cmd,
    view::{time, Scene},
};
use windows::core::Result;

const COVER_SIZE: f32 = 176.;
const ROW_H: f32 = 51.;

impl Scene {
    pub(super) fn album_detail(&mut self, m: &mut Model, y: f32) -> Result<f32> {
        let Some(item) = m.shell.detail.clone() else {
            return Ok(y);
        };
        let w = (self.w - X - 36.).max(320.);
        let pal = Palette::of(m.light);
        let mut t = y;

        // 1. 左上角 34×34 液态玻璃返回圆钮（Margin="0,0,0,18"）。
        self.back_pill_button(m, rect(X, t, 34., 34.))?;
        t += 52.;

        // 2. 专辑主视觉头图（176px 方形 G² 圆角封面 + 垂直居中的元信息与操作按钮）。
        let cover_url = if item.cover.is_empty() {
            m.online
                .songs
                .first()
                .map(|s| s.cover.as_str())
                .unwrap_or("")
                .to_owned()
        } else {
            item.cover.clone()
        };
        let cover_r = rect(X, t, COVER_SIZE, COVER_SIZE);
        if cover_r.bottom > 0. && cover_r.top < self.h {
            self.cover_shadow(cover_r, 18., 26., 8., 0.24);
            self.draw_cover_or_placeholder_full(m, &cover_url, cover_r, 18.)?;
        }

        let info_x = X + COVER_SIZE + 28.;
        let info_w = (w - COVER_SIZE - 28.).max(180.);
        let album_title = if item.name.trim().is_empty() {
            "专辑"
        } else {
            item.name.trim()
        };
        let artist_name = if !item.artist.trim().is_empty() {
            item.artist.trim().to_owned()
        } else {
            m.online
                .songs
                .first()
                .map(|s| s.artist.trim().to_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "歌手".to_owned())
        };
        let platform = platform_label(m, &item.source);
        let total = m
            .online
            .page_total
            .or_else(|| item.track_count.and_then(|n| usize::try_from(n).ok()));
        let meta_line = album_meta_line(total, m.online.songs.len(), &platform);
        let desc = item.bio.trim();
        let desc_h = if desc.is_empty() {
            0.
        } else {
            wrapped_text_height(desc, info_w, 12.5, 19., 2).min(38.)
        };

        let stack_h =
            38. + 5. + 26. + 5. + 18. + if desc_h > 0. { 8. + desc_h } else { 0. } + 18. + 36.;
        let mut iy = t + ((COVER_SIZE - stack_h) * 0.5).max(0.);

        // 专辑标题（30px Bold）。
        self.p.text(
            album_title,
            rect(info_x, iy, info_w, 38.),
            30.,
            Bold,
            pal.primary,
            pal.primary_a,
        )?;
        iy += 43.;

        // 可点击歌手入口（TextLinkButtonStyle + 右箭头，优先跳转曲目中的精确歌手标识）。
        let artist_song_idx = find_album_artist_song_index(&m.online.songs, &artist_name);
        let artist_text_w = estimate_text_width(&artist_name, 15.5).min((info_w - 28.).max(40.));
        let link_r = rect(info_x - 4., iy, (artist_text_w + 26.).min(info_w + 4.), 26.);
        let link_hover = self.text_link_hit(
            m,
            link_r,
            artist_song_idx.map(|i| Cmd::SongDetail(i, false, true)),
            m.light,
        );
        self.p.text(
            &artist_name,
            rect(info_x, iy, artist_text_w + 4., 26.),
            15.5,
            Bold,
            if link_hover > 0. {
                pal.primary
            } else {
                pal.secondary
            },
            if link_hover > 0. {
                pal.primary_a
            } else {
                pal.secondary_a
            },
        )?;
        self.p.text(
            "\u{e76c}",
            rect(info_x + artist_text_w + 6., iy + 1., 12., 24.),
            10.,
            Icon,
            pal.tertiary,
            pal.tertiary_a,
        )?;
        iy += 31.;

        // 发行/曲目数/来源元信息行。
        self.p.text(
            &meta_line,
            rect(info_x, iy, info_w, 18.),
            12.,
            Text,
            pal.tertiary,
            pal.tertiary_a,
        )?;
        iy += 18.;

        // 专辑简介（最多 2 行，与 WPF MaxHeight="38" 一致）。
        if desc_h > 0. {
            iy += 8.;
            self.p.wrapped(
                desc,
                rect(info_x, iy, info_w, desc_h),
                12.5,
                pal.secondary,
                pal.secondary_a,
            )?;
            iy += desc_h;
        }

        // 操作按钮行：播放全部（PrimaryPill）+ 随机播放（GlassPill）。
        iy += 18.;
        let play_r = rect(info_x, iy, 126., 36.);
        self.primary_play_pill(m, play_r, "播放全部", Cmd::DetailPlay(false))?;
        let shuffle_r = rect(info_x + 136., iy, 96., 36.);
        if shuffle_r.bottom > 0. && shuffle_r.top < self.h {
            self.material_button(
                m,
                shuffle_r,
                "随机播放",
                Cmd::DetailPlay(true),
                Variant::Standalone,
            )?;
        }

        let hero_bottom = (t + COVER_SIZE).max(iy + 36.);
        t = hero_bottom + 28.;

        // 3. 首屏加载态与空态重试卡片。
        if m.shell.busy && m.online.songs.is_empty() {
            let card = rect(X, t, w, 136.);
            self.detail_status_card(m.light, card)?;
            self.p.loading_full(
                m,
                card,
                "正在加载专辑完整曲目列表…",
                "严格从当前来源平台读取",
            )?;
            return Ok(t + 156.);
        }
        if !m.shell.busy && m.online.songs.is_empty() {
            let card = rect(X, t, w, 114.);
            self.detail_status_card(m.light, card)?;
            self.p.text(
                "暂时未能加载到该专辑曲目，请返回重试",
                rect(X + 20., t + 20., w - 40., 24.),
                13.,
                Center,
                pal.secondary,
                pal.secondary_a,
            )?;
            let retry_r = rect(X + (w - 88.) * 0.5, t + 60., 88., 32.);
            if retry_r.bottom > 0. && retry_r.top < self.h {
                self.material_button(m, retry_r, "重试", Cmd::ReloadDetail, Variant::Standalone)?;
            }
            return Ok(t + 134.);
        }

        // 4. 编号曲目列表（专辑曲目）。
        self.p.text(
            "专辑曲目",
            rect(X, t, 180., 26.),
            18.,
            Bold,
            pal.primary,
            pal.primary_a,
        )?;
        if let Some((done, all)) = m.online.page_progress() {
            if done < all {
                let hint = format!("已加载 {done} / {all} 首");
                let hw = estimate_text_width(&hint, 12.) + 10.;
                self.p.text(
                    &hint,
                    rect(X + w - hw, t + 2., hw, 24.),
                    12.,
                    Text,
                    pal.tertiary,
                    pal.tertiary_a,
                )?;
            }
        }
        t += 36.;

        t = self.album_track_rows(m, t, w, pal)?;
        t = self.detail_pagination_footer(m, t, w)?;
        Ok(t + 16.)
    }

    fn album_track_rows(&self, m: &mut Model, start: f32, w: f32, pal: Palette) -> Result<f32> {
        let count = m.online.songs.len();
        let first = ((-start / ROW_H).floor().max(0.) as usize).min(count);
        let end = (((self.h - start) / ROW_H).ceil().max(0.) as usize).min(count);

        for i in first..end {
            let song = m.online.songs[i].clone();
            let row_y = start + i as f32 * ROW_H;
            let row_r = rect(X, row_y, w, 50.);
            let action = Action::Do(Cmd::Remote(i, false));
            let current = is_current_remote(m, &song.source, &song.id);
            let (face, hover, _) = m.effect(Kind::Row, action, row_r);
            let y = row_y - 1.2 * hover;
            let fill_a = (pal.hover_a * hover).max(if current { pal.hover_a * 0.72 } else { 0. });
            if fill_a > 0.001 {
                self.p.fill(face, 10., pal.hover, fill_a);
            }
            // 先注册整行播放/右键区域，再注册行内喜欢与歌手子热点，确保子控件优先命中。
            m.register(row_r, action);

            // Col 0: 38px 编号或当前播放音浪。
            let num_r = rect(X + 10., y, 32., 50.);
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
                    12.5,
                    Text,
                    pal.tertiary,
                    pal.tertiary_a,
                )?;
            }

            // 右侧列从右向左排布：58px 时长 <- 平台徽标 <- 28px 快捷红心。
            let mut right = X + w - 10.;
            let dur_w = 50.;
            self.p.text(
                &time(song.duration as f32),
                rect(right - dur_w, y, dur_w, 50.),
                12.,
                Center,
                pal.tertiary,
                pal.tertiary_a,
            )?;
            right -= dur_w + 8.;

            let tag = platform_label(m, &song.source);
            let tag_w = (estimate_text_width(&tag, 10.) + 14.).clamp(30., 84.);
            let badge_r = rect(right - tag_w, y + 16., tag_w, 18.);
            self.p.fill(badge_r, 5., pal.badge, pal.badge_a);
            self.p
                .text(&tag, badge_r, 10., Center, pal.secondary, pal.secondary_a)?;
            right -= tag_w + 10.;

            let heart_r = rect(right - 28., y + 11., 28., 28.);
            self.remote_heart(m, i, false, heart_r)?;
            right -= 34.;

            // Col 1: 歌曲名与歌手名（歌手支持精确点击跳转）。
            let text_x = X + 48.;
            let text_w = (right - text_x).max(60.);
            self.p.text(
                &song.title,
                rect(text_x, y + 7., text_w, 19.),
                13.5,
                Bold,
                pal.primary,
                pal.primary_a,
            )?;
            let artist_col = rect(text_x, y + 27., text_w, 17.);
            let artist_hit = song
                .artist_shelf()
                .and_then(|_| tight_text_rect(&self.p, &song.artist, artist_col, 11.5, Text));
            let artist_hovered =
                artist_hit.is_some_and(|hit| inside(hit, m.cursor.0, m.cursor.1));
            self.p.text(
                &song.artist,
                artist_col,
                11.5,
                Text,
                if artist_hovered {
                    pal.primary
                } else {
                    pal.secondary
                },
                if artist_hovered {
                    pal.primary_a
                } else {
                    pal.secondary_a
                },
            )?;
            if let Some(hit) = artist_hit {
                m.register(hit, Action::Do(Cmd::SongDetail(i, false, true)));
            }

            // 行底部分隔线（与 WPF Grid.Column="1" Grid.ColumnSpan="3" 对齐）。
            self.p.fill(
                rect(text_x, row_y + 49.4, (w - 58.).max(1.), 0.6),
                0.,
                pal.divider,
                pal.divider_a,
            );
        }
        Ok(start + ROW_H * count as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::super::detail_hero::is_immersive_detail_page;
    use super::{COVER_SIZE, ROW_H};
    use crate::{
        model::{Model, Page},
        online::Shelf,
    };

    #[test]
    fn album_and_playlist_pages_use_classic_horizontal_header_not_immersive_hero() {
        assert_eq!(COVER_SIZE, 176.);
        assert_eq!(ROW_H, 51.);

        let mut m = Model::new();
        m.page = Page::Album(0);
        assert!(!is_immersive_detail_page(&m));
        m.page = Page::Playlist(0);
        assert!(!is_immersive_detail_page(&m));
        m.page = Page::Artist(0);
        assert!(is_immersive_detail_page(&m));

        for (kind, ranking, expected) in [
            ("album", false, false),
            ("playlist", false, false),
            ("liked", false, false),
            ("artist", false, true),
            ("artist", true, false),
        ] {
            m.page = Page::Remote;
            m.shell.ranking = ranking;
            let mut shelf = Shelf::default();
            shelf.kind = kind.into();
            m.shell.detail = Some(shelf);
            assert_eq!(
                is_immersive_detail_page(&m),
                expected,
                "kind={kind}, ranking={ranking}"
            );
        }
    }
}
