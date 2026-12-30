// 新发现页：对照 WPF SearchPageView 实现极简页头、热搜带、平台筛选与三段式推荐。
mod feed;
use self::feed::{collect_discover_data, discover_subtitle, ensure_discover_feed};
use super::{
    badges::estimate_text_width,
    search::{
        SongRowItem, SECTION_ALBUMS, SECTION_ALL, SECTION_ARTISTS, SECTION_EXPAND_SONGS,
        SECTION_SONGS,
    },
    X,
};
use crate::wall::hub::{hot_edge_fade, push_horizontal_fade};
use crate::{
    glass::{self, Variant},
    interactions::Kind,
    model::{Action, Model, Page},
    paint::{rect, Font::*, Rect},
    shell::Cmd,
    view::{ink, Scene},
    widgets::{label, primary, water_card},
};
use windows::core::Result;

impl Scene {
    /// 渲染独立「新发现」页：极简页头、热搜胶囊带、平台筛选胶囊与三段式内容墙。
    pub(super) fn discover_page(&mut self, m: &mut Model, y: f32) -> Result<f32> {
        ensure_discover_feed(m);
        let data = collect_discover_data(m);
        let w = (self.w - X - 36.).max(280.);
        let c = ink(m);
        let section = match m.shell.search_section {
            SECTION_SONGS | SECTION_ARTISTS | SECTION_ALBUMS | SECTION_EXPAND_SONGS => {
                m.shell.search_section
            }
            _ => SECTION_ALL,
        };
        let single_section = matches!(section, SECTION_SONGS..=SECTION_ALBUMS);
        let songs_expanded = matches!(section, SECTION_SONGS | SECTION_EXPAND_SONGS);
        let show = |id| section == SECTION_ALL || section == SECTION_EXPAND_SONGS || section == id;

        // 1. Apple Music 风格极简页头（34px 纯黑粗体大标题 + 中性灰副标题 + 右侧换一批液态玻璃胶囊）
        let header_text_w = (w - if single_section { 206. } else { 106. }).max(120.);
        let (sc, sa) = crate::view::sub_ink(m);
        self.p
            .text("新发现", rect(X, y, header_text_w, 46.), 34., Bold, c, 1.)?;
        let subtitle = discover_subtitle(m, &data);
        self.p.text(
            &subtitle,
            rect(X + 1., y + 46., header_text_w, 22.),
            12.5,
            Text,
            sc,
            sa,
        )?;
        if y + 66. > 0. && y < self.h {
            if single_section {
                self.material_button(
                    m,
                    rect(X + w - 196., y + 19., 98., 30.),
                    "返回新发现",
                    Cmd::SearchSection(SECTION_ALL),
                    Variant::Standalone,
                )?;
            }
            self.discover_refresh_pill(m, rect(X + w - 88., y + 19., 88., 30.))?;
        }
        self.p.fill(
            rect(X, y + 80., w, 0.8),
            0.,
            c,
            if m.light { 0.04 } else { 0.08 },
        );

        let mut t = y + 98.;

        // 2. 按平台实时热搜词单行水平胶囊带（右侧柔和羽化渐隐，点击唤起搜索）
        if !single_section && !m.online.hot_words.is_empty() {
            t = self.discover_hot_strip(m, t, w)?;
        }

        // 3. 平台筛选液态玻璃胶囊行（复用搜索页同一套胶囊与流体动效）
        t = self.platform_filter_chips(m, t, w)?;

        // 4. 首屏加载态、流式补全提示与真实空态
        if m.shell.busy && data.is_empty() {
            let box_r = rect(X, t, w, 132.);
            water_card(&self.p, m, box_r, 16.)?;
            self.p.loading_full(
                m,
                box_r,
                "正在加载新发现内容…",
                "各平台结果将按速度陆续呈现",
            )?;
            return Ok(t + 152.);
        }
        if m.shell.busy && !data.is_empty() {
            self.p.loading_compact(
                m,
                rect(X + 2., t, w, 24.),
                "正在持续补全其他平台结果…",
                false,
                1.,
            )?;
            t += 36.;
        }
        if data.is_empty() {
            return self.discover_empty_state(m, t, w);
        }

        // 5. 「单曲 >」3 列高密度紧凑曲目矩阵（默认 4×列数 首，支持一键展开/收起）
        if show(SECTION_SONGS) && !data.songs.is_empty() {
            let allow_badge = !matches!(data.songs.first(), Some(SongRowItem::Local(_)));
            t = self.song_matrix_section(
                m,
                t,
                w,
                "单曲",
                &data.songs,
                allow_badge,
                songs_expanded,
                section == SECTION_SONGS,
            )?;
        }

        // 6. 「歌手 >」圆形肖像精选行（点击直达精确歌手详情页）
        if show(SECTION_ARTISTS) && !data.artists.is_empty() {
            t = self.artist_grid_section(m, t, w, &data.artists, section == SECTION_ARTISTS)?;
        }

        // 7. 「专辑 >」5 列方形圆角唱片墙（点击直达专辑详情页）
        if show(SECTION_ALBUMS) && !data.albums.is_empty() {
            t = self.album_grid_section(
                m,
                t,
                w,
                "专辑",
                SECTION_ALBUMS,
                &data.albums,
                section == SECTION_ALBUMS,
            )?;
        }

        Ok(t + 18.)
    }

    fn discover_refresh_pill(&mut self, m: &mut Model, r: Rect) -> Result<()> {
        let act = Action::Do(Cmd::Refresh);
        let (face, hover, press) = m.effect(Kind::Glass, act, r);
        self.gpu.surface(
            face,
            15.,
            m.light,
            1.,
            Variant::Standalone,
            0.68 * hover * (1. - press) + 0.95 * press,
        )?;
        let (fg, fa) = glass::ink(m.light, false);
        let scale = 1. + 0.032 * hover - 0.067 * press;
        self.p.text(
            "\u{e72c}",
            rect(face.left + 11., face.top, 14., face.bottom - face.top),
            11.5 * scale,
            Icon,
            fg,
            fa,
        )?;
        self.p.text(
            "换一批",
            rect(
                face.left + 25.,
                face.top,
                (face.right - face.left - 31.).max(1.),
                face.bottom - face.top,
            ),
            12. * scale,
            Center,
            fg,
            fa,
        )?;
        m.register(r, act);
        Ok(())
    }

    fn discover_hot_strip(&self, m: &mut Model, t: f32, w: f32) -> Result<f32> {
        let strip = rect(X, t, w, 30.);
        if strip.bottom <= 0. || strip.top >= self.h {
            return Ok(t + 42.);
        }
        let words = m.online.hot_words.clone();
        let widths: Vec<f32> = words
            .iter()
            .map(|word| (estimate_text_width(word, 12.) + 26.).clamp(50., 210.))
            .collect();
        let total_w: f32 = widths.iter().map(|cw| cw + 8.).sum();
        let full = (total_w - 8.).max(0.);
        let offset = m.shell.carousels.keyword_strip(strip, full);
        m.register(strip, Action::Do(Cmd::Block));
        let c = ink(m);

        self.p.clip(strip);
        let layered =
            push_horizontal_fade(&self.p, strip, hot_edge_fade(offset, (full - w).max(0.)))?;
        let mut x = X - offset;
        for (idx, (word, cw)) in words.iter().zip(widths.iter().copied()).enumerate() {
            let act = Action::Do(Cmd::HotWord(idx));
            if x >= strip.right {
                break;
            }
            if x + cw <= X {
                x += cw + 8.;
                continue;
            }
            let r = rect(x, t + 1., cw, 28.);
            let (face, hover, press) = m.effect(Kind::Button, act, r);
            let bg_col = if m.light { 0xffffff } else { 0x1c1e24 };
            let bg_a = if m.light {
                0.86 + 0.14 * hover - 0.08 * press
            } else {
                0.76 + 0.16 * hover - 0.08 * press
            };
            self.p.fill(face, 14., bg_col, bg_a);
            self.p.edge(
                face,
                14.,
                if m.light { 0x000000 } else { 0xffffff },
                if m.light {
                    0.07 + 0.06 * hover
                } else {
                    0.12 + 0.08 * hover
                },
            );
            self.p
                .text(word, face, 12., Center, c, 0.88 + 0.10 * hover)?;
            m.register(
                Rect {
                    left: r.left.max(strip.left),
                    right: r.right.min(strip.right),
                    ..r
                },
                act,
            );
            x += cw + 8.;
        }
        if layered {
            self.p.pop();
        }
        self.p.unclip();
        Ok(t + 42.)
    }

    fn discover_empty_state(&mut self, m: &mut Model, t: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        let cx = X + w * 0.5;
        let has_plugins = !m.online.plugins.is_empty();
        let h = if has_plugins { 126. } else { 156. };
        let card = rect(X, t, w, h);
        water_card(&self.p, m, card, 16.)?;
        self.p.edge(
            card,
            16.,
            if m.light { 0x000000 } else { 0xffffff },
            if m.light { 0.06 } else { 0.09 },
        );
        if has_plugins {
            self.p.text(
                "暂未找到匹配的单曲、歌手或专辑，可尝试点击「换一批」或切换平台",
                rect(X + 20., t + 26., w - 40., 24.),
                13.,
                Center,
                c,
                0.66,
            )?;
            if t + 102. > 0. && t + 66. < self.h {
                self.material_button(
                    m,
                    rect(cx - 50., t + 68., 100., 32.),
                    "重新拉取",
                    Cmd::Refresh,
                    Variant::Standalone,
                )?;
            }
        } else {
            self.p.text(
                "尚未安装音乐平台插件",
                rect(X + 20., t + 24., w - 40., 26.),
                16.,
                CenterBold,
                c,
                0.92,
            )?;
            self.p.text(
                "前往「音乐平台」按需安装社区插件以探索全平台新发现，或直接导入本地无损音频",
                rect(X + 20., t + 56., w - 40., 24.),
                12.5,
                Center,
                c,
                0.60,
            )?;
            primary(
                &self.p,
                m,
                rect(cx - 122., t + 96., 116., 34.),
                "前往音乐平台",
                Cmd::Go(Page::Sources),
            )?;
            label(
                &self.p,
                m,
                rect(cx + 6., t + 96., 116., 34.),
                "导入本地音乐",
                Cmd::Files,
            )?;
        }
        Ok(t + h + 24.)
    }
}
