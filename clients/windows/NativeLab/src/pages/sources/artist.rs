// 在线歌手详情主体编排：简介玻璃卡、空态加载、左「最新发行」卡片、响应专辑墙与按需分页。
use super::{
    super::{badges::estimate_text_width, carousel::Row, X},
    shared::{
        artist_more_label, artist_stats_line, platform_label, wpf_responsive_columns,
        wrapped_text_height, Palette,
    },
};
use crate::{
    glass::Variant,
    interactions::Kind,
    model::{Action, Model, Page},
    paint::{rect, Font::*},
    shell::Cmd,
    view::Scene,
};
use windows::core::Result;

impl Scene {
    pub(super) fn artist_detail(&mut self, m: &mut Model, y: f32) -> Result<f32> {
        let Some(item) = m.shell.detail.clone() else {
            return Ok(y);
        };
        let w = (self.w - X - 36.).max(320.);

        if m.shell.ranking {
            let (_, tone) = self.resolve_artist_tone(m, &item);
            let pal = Palette::from_detail_tone(&tone);
            self.paint_detail_backdrop(&tone)?;
            self.back_pill_button(m, rect(X, y, 34., 34.))?;
            self.primary_play_pill_themed(
                m,
                rect(X + w - 120., y, 120., 37.),
                "播放全部",
                Cmd::DetailPlay(false),
                tone.primary_button_bg,
                tone.primary_button_fg,
                !tone.is_bright_backdrop,
            )?;
            let bottom = self.artist_more_songs(m, y + 54., w, pal, 0)?;
            return self.detail_pagination_footer(m, bottom, w);
        }

        // 1. 全幅通顶通边电影级歌手肖像 Hero + 封面主色无缝融底 + 缓存艺术字大标题。
        let (hero_bottom, tone) = self.artist_hero_banner(m, &item, y)?;
        let pal = Palette::from_detail_tone(&tone);
        let mut t = hero_bottom + 10.;

        let album_indices: Vec<usize> = m
            .online
            .results
            .iter()
            .enumerate()
            .filter(|(_, s)| s.kind == "album" || s.kind.is_empty())
            .map(|(i, _)| i)
            .collect();
        let total_songs = m
            .online
            .page_total
            .unwrap_or(0)
            .max(
                item.track_count
                    .and_then(|n| usize::try_from(n).ok())
                    .unwrap_or(0),
            )
            .max(m.online.songs.len());
        let total_albums = album_indices.len();
        let platform = platform_label(m, &item.source);

        // 2. 点击「i」圆钮展开的歌手简介与曲库统计玻璃卡。
        if m.shell.show_bio {
            let stats = artist_stats_line(total_songs, total_albums, &platform);
            let bio_text = if item.bio.trim().is_empty() {
                format!("{} · {stats}", item.name)
            } else {
                item.bio.trim().to_owned()
            };
            let body_h = wrapped_text_height(&bio_text, w - 36., 12.5, 20., 16).max(20.);
            let card_h = 14. + 22. + 6. + body_h + 14.;
            let card = rect(X, t, w, card_h);
            self.detail_status_card(tone.is_bright_backdrop, card)?;
            self.p.text(
                "关于歌手",
                rect(X + 18., t + 14., 120., 22.),
                13.5,
                Bold,
                pal.primary,
                pal.primary_a,
            )?;
            let stats_w = estimate_text_width(&stats, 11.5) + 8.;
            self.p.text(
                &stats,
                rect(X + w - 18. - stats_w, t + 14., stats_w, 22.),
                11.5,
                Text,
                pal.tertiary,
                pal.tertiary_a,
            )?;
            self.p.wrapped(
                &bio_text,
                rect(X + 18., t + 42., w - 36., body_h),
                12.5,
                pal.secondary,
                pal.secondary_a,
            )?;
            t += card_h + 22.;
        }

        // 3. 首屏加载态与空态重试卡片。
        if m.shell.busy && m.online.songs.is_empty() && album_indices.is_empty() {
            let card = rect(X, t, w, 136.);
            self.detail_status_card(m.light, card)?;
            self.p.loading_full(
                m,
                card,
                "正在加载歌手详情与作品目录…",
                "严格从当前来源平台读取",
            )?;
            return Ok(t + 158.);
        }
        if !m.shell.busy && m.online.songs.is_empty() && album_indices.is_empty() {
            let card = rect(X, t, w, 146.);
            self.detail_status_card(tone.is_bright_backdrop, card)?;
            self.p.text(
                "暂时未能从对应平台加载该歌手详情",
                rect(X + 20., t + 26., w - 40., 24.),
                14.5,
                CenterBold,
                pal.primary,
                pal.primary_a,
            )?;
            self.p.text(
                "可点击重试重新请求当前平台，不会混入其他平台曲库",
                rect(X + 20., t + 56., w - 40., 20.),
                12.,
                Center,
                pal.secondary,
                pal.secondary_a,
            )?;
            let retry_r = rect(X + (w - 88.) * 0.5, t + 90., 88., 32.);
            if retry_r.bottom > 0. && retry_r.top < self.h {
                self.material_button(m, retry_r, "重试", Cmd::ReloadDetail, Variant::Standalone)?;
            }
            return Ok(t + 168.);
        }

        // 4. Apple Music 经典双栏上半幅：左「最新发行」+ 右「歌曲排行」紧凑热歌矩阵。
        let (upper_bottom, preview_count) =
            self.artist_upper_showcase(m, t + 2., w, pal, &album_indices, total_songs)?;
        t = upper_bottom + 30.;

        // 5. 「专辑 >」响应式两行精选专辑墙（点击标题或右上角计数直达完整专辑浏览页）。
        if !album_indices.is_empty() {
            t = self.artist_album_grid(m, t, w, pal, &album_indices)?;
        }

        // 6. 延续展示其余已加载热门单曲（支持虚拟滚动、快捷收藏、专辑跳转与右键菜单）。
        if m.online.songs.len() > preview_count {
            t = self.artist_more_songs(m, t, w, pal, preview_count)?;
        }

        // 7. 统一按需分页页脚（自动预取 + 紧凑加载 + 加载更多）。
        t = self.detail_pagination_footer(m, t, w)?;
        Ok(t + 16.)
    }

    fn artist_upper_showcase(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        pal: Palette,
        album_indices: &[usize],
        total_songs: usize,
    ) -> Result<(f32, usize)> {
        let has_latest = !album_indices.is_empty();
        let has_songs = !m.online.songs.is_empty();
        if !has_latest && !has_songs {
            return Ok((t, 0));
        }
        let side_by_side = has_latest && has_songs && w >= 600.;
        let mut left_bottom = t;
        let mut right_bottom = t;

        if has_latest {
            let latest_idx = album_indices[0];
            let card_w = if side_by_side { 288. } else { w.min(360.) };
            left_bottom = self.artist_latest_release(m, X, t, card_w, pal, latest_idx)?;
        }

        let mut preview_count = 0usize;
        if has_songs {
            let (songs_x, songs_y, songs_w) = if side_by_side {
                (X + 316., t, (w - 316.).max(260.))
            } else if has_latest {
                (X, left_bottom + 26., w)
            } else {
                (X, t, w)
            };
            let (end_y, shown) =
                self.artist_top_songs_matrix(m, songs_x, songs_y, songs_w, pal, total_songs)?;
            right_bottom = end_y;
            preview_count = shown;
        }
        Ok((left_bottom.max(right_bottom), preview_count))
    }

    fn artist_latest_release(
        &self,
        m: &mut Model,
        x: f32,
        t: f32,
        card_w: f32,
        pal: Palette,
        latest_idx: usize,
    ) -> Result<f32> {
        let latest = m.online.results[latest_idx].clone();
        self.p.text(
            "最新发行",
            rect(x, t, 140., 24.),
            17.,
            Bold,
            pal.primary,
            pal.primary_a,
        )?;
        let card_y = t + 36.;
        let card_r = rect(x, card_y, card_w, 136.);
        let action = Action::Do(Cmd::Shelf(latest_idx, true));
        if card_r.bottom > 0. && card_r.top < self.h {
            m.register(card_r, action);
            let (face, _, _) = m.effect(Kind::Album, action, card_r);
            let cover_r = rect(face.left, face.top, 136., 136.);
            self.cover_shadow(cover_r, 13., 18., 6., 0.24);
            self.draw_cover_or_placeholder(m, &latest.cover, cover_r, 13.)?;

            let tx = cover_r.right + 14.;
            let tw = (face.right - tx).max(40.);
            let eyebrow = if !latest.group.trim().is_empty() {
                latest.group.trim().to_owned()
            } else {
                platform_label(m, &latest.source)
            };
            let count_label = match latest.track_count {
                Some(n) if n > 0 => format!("{n} 首歌曲"),
                _ if !latest.artist.trim().is_empty() => latest.artist.trim().to_owned(),
                _ => platform_label(m, &latest.source),
            };
            let stack_y = face.top + (136. - 84.) * 0.5;
            self.p.text(
                &eyebrow,
                rect(tx, stack_y, tw, 17.),
                11.5,
                Text,
                pal.tertiary,
                pal.tertiary_a,
            )?;
            self.p.text(
                &latest.name,
                rect(tx, stack_y + 21., tw, 38.),
                14.5,
                CardTitle,
                pal.primary,
                pal.primary_a,
            )?;
            self.p.text(
                &count_label,
                rect(tx, stack_y + 64., tw, 18.),
                11.5,
                Text,
                pal.secondary,
                pal.secondary_a,
            )?;
        }
        Ok(card_y + 136.)
    }

    fn artist_album_grid(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        pal: Palette,
        album_indices: &[usize],
    ) -> Result<f32> {
        let cols = wpf_responsive_columns(w + 18., 202., 4, 8);
        let shown = (cols * 2).min(album_indices.len());
        let gap = 18.;
        let side = (w - gap * (cols - 1) as f32) / cols as f32;
        let cell_h = side + 60.;

        // 分区标题：「专辑 >」与右侧「全部 N 张专辑」，采用统一裸文字样式（无悬停底框），点击直达完整专辑浏览页。
        let browse_cmd = Cmd::Go(Page::Browse(Row::Detail));
        let title_w = estimate_text_width("专辑", 19.) + 4.;
        let header_r = rect(X, t, title_w + 18., 28.);
        let header_hover = self.bare_link_hover(m, header_r, browse_cmd);
        self.p.text(
            "专辑",
            rect(X, t, title_w, 28.),
            19.,
            Bold,
            pal.primary,
            (pal.primary_a + 0.05 * header_hover).min(1.),
        )?;
        self.p.text(
            "\u{e76c}",
            rect(X + title_w + 2. + 2.5 * header_hover, t + 1., 14., 26.),
            11.5,
            Icon,
            if header_hover > 0.25 {
                pal.primary
            } else {
                pal.tertiary
            },
            (pal.tertiary_a + (pal.primary_a - pal.tertiary_a) * header_hover).clamp(0., 1.),
        )?;

        let more_label = artist_more_label(album_indices.len(), shown, "张", "张专辑");
        if !more_label.is_empty() {
            let mw = estimate_text_width(&more_label, 12.) + 10.;
            let more_r = rect(X + w - mw, t + 2., mw, 24.);
            let mh = self.bare_link_hover(m, more_r, browse_cmd);
            self.p.text(
                &more_label,
                more_r,
                12.,
                Text,
                if mh > 0.25 { pal.primary } else { pal.tertiary },
                (pal.tertiary_a + (pal.primary_a - pal.tertiary_a) * mh).clamp(0., 1.),
            )?;
        }

        let start = t + 42.;
        let rows = shown.div_ceil(cols);
        for (slot, &orig_idx) in album_indices.iter().take(shown).enumerate() {
            let r_idx = slot / cols;
            let c_idx = slot % cols;
            let cy = start + r_idx as f32 * cell_h;
            if cy + cell_h < 0. || cy > self.h {
                continue;
            }
            let cx = X + c_idx as f32 * (side + gap);
            let album = m.online.results[orig_idx].clone();
            let card_r = rect(cx, cy, side, side + 48.);
            let action = Action::Do(Cmd::Shelf(orig_idx, true));
            let (face, _, _) = m.effect(Kind::Album, action, rect(cx, cy, side, side));
            m.register(card_r, action);

            let card_hovered = crate::paint::inside(card_r, m.cursor.0, m.cursor.1);
            self.draw_cover_or_placeholder(m, &album.cover, face, 14.)?;
            self.hover_marquee(
                m,
                0x4152_0001 ^ (slot as u64),
                card_hovered,
                &album.name,
                rect(cx, cy + side + 8., side, 20.),
                13.,
                Bold,
                pal.primary,
                pal.primary_a,
            )?;
            let sub = match album.track_count {
                Some(n) if n > 0 => format!("{n} 首歌曲"),
                _ if !album.artist.trim().is_empty() => album.artist.trim().to_owned(),
                _ => platform_label(m, &album.source),
            };
            self.p.text(
                &sub,
                rect(cx, cy + side + 29., side, 18.),
                11.5,
                Text,
                pal.secondary,
                pal.secondary_a,
            )?;
        }
        Ok(start + rows as f32 * cell_h + 12.)
    }
}
