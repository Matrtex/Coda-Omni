// 在线专辑详情页：封面主色融底、常规标题、歌手链接与自动反色曲目列表。
use super::{
    super::{
        badges::{estimate_text_width, tight_text_rect},
        X,
    },
    detail_hero::{DetailCoverSource, PosterHeroSpec},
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
    poster::DetailEntityKind,
    shell::Cmd,
    view::{time, Scene},
};
use windows::core::Result;

const ROW_H: f32 = 51.;

impl Scene {
    pub(super) fn album_detail(&mut self, m: &mut Model, y: f32) -> Result<f32> {
        let Some(item) = m.shell.detail.clone() else {
            return Ok(y);
        };
        let w = (self.w - X - 36.).max(320.);

        // 1. 封面拉取、主色情绪分析与全工作区无缝融底画布。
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
        let cover_key = if cover_url.is_empty() {
            None
        } else {
            Some(self.p.queue_remote(&mut m.online, &cover_url))
        };
        let grid = cover_key.and_then(|k| self.p.albums.cover_grid(k).cloned());

        let album_title = if item.name.trim().is_empty() {
            "专辑"
        } else {
            item.name.trim()
        };
        let entity_key = format!("{}:{}", item.source, item.id);
        let tone = self.p.poster.resolve_palette(
            grid.as_ref(),
            &entity_key,
            album_title,
            DetailEntityKind::Album,
            m.light,
            None,
        );
        let pal = Palette::from_detail_tone(&tone);
        self.paint_detail_backdrop(&tone)?;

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
        let artist_song_idx = find_album_artist_song_index(&m.online.songs, &artist_name);
        let desc = item.bio.trim();

        // 2. 专辑封面、常规标题与播放操作。
        let mut t = self.cinematic_card_hero(
            m,
            y,
            &tone,
            PosterHeroSpec {
                title: album_title,
                subtitle: &artist_name,
                subtitle_cmd: artist_song_idx.map(|i| Cmd::SongDetail(i, false, true)),
                meta_line: &meta_line,
                placeholder_glyph: "\u{e93c}",
                play_cmd: Cmd::DetailPlay(false),
                shuffle_cmd: Some(Cmd::DetailPlay(true)),
                show_info_orb: !desc.is_empty(),
                info_active: m.shell.show_bio,
                cover: cover_key.map_or(DetailCoverSource::None, DetailCoverSource::AlbumKey),
            },
            true,
        )? + 14.;

        // 2B. 点击「i」圆钮展开的专辑简介玻璃卡。
        if m.shell.show_bio && !desc.is_empty() {
            let body_h = wrapped_text_height(desc, w - 36., 12.5, 20., 12).max(20.);
            let card_h = 14. + 22. + 6. + body_h + 14.;
            let card = rect(X, t, w, card_h);
            self.detail_status_card(tone.is_bright_backdrop, card)?;
            self.p.text(
                "专辑简介",
                rect(X + 18., t + 14., 120., 22.),
                13.5,
                Bold,
                pal.primary,
                pal.primary_a,
            )?;
            self.p.wrapped(
                desc,
                rect(X + 18., t + 42., w - 36., body_h),
                12.5,
                pal.secondary,
                pal.secondary_a,
            )?;
            t += card_h + 20.;
        }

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
            self.detail_status_card(tone.is_bright_backdrop, card)?;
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
