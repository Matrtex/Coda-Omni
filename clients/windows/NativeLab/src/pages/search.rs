// 搜索工作区结果视图：液态玻璃平台筛选胶囊、流式补全提示、单曲展开与三段式结果。
mod matrix;
#[cfg(test)]
mod tests;
use super::{
    badges::{estimate_text_width, resolve_badge},
    X,
};
use crate::{
    glass::Variant,
    interactions::Kind,
    model::{Action, Model, Page},
    paint::{rect, Font::*},
    shell::Cmd,
    view::{ink, Scene},
};
#[cfg(test)]
pub(super) use matrix::visible_song_count;
pub(in crate::pages) use matrix::SongRowItem;
use std::collections::HashSet;
use windows::core::Result;

pub(in crate::pages) const SECTION_ALL: u8 = 0;
pub(in crate::pages) const SECTION_SONGS: u8 = 1;
pub(in crate::pages) const SECTION_ARTISTS: u8 = 2;
pub(in crate::pages) const SECTION_ALBUMS: u8 = 3;
pub(in crate::pages) const SECTION_PLAYLISTS: u8 = 4;
pub(in crate::pages) const SECTION_EXPAND_SONGS: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchBanner {
    FullLoading,
    StreamingAppend,
    EmptyResults,
    None,
}

pub(crate) fn is_empty_search_query(query: &str) -> bool {
    query.trim().is_empty()
}

pub(crate) fn search_banner_state(
    busy: bool,
    library_only: bool,
    has_any_result: bool,
) -> SearchBanner {
    if library_only {
        return if has_any_result {
            SearchBanner::None
        } else {
            SearchBanner::EmptyResults
        };
    }
    match (busy, has_any_result) {
        (true, false) => SearchBanner::FullLoading,
        (true, true) => SearchBanner::StreamingAppend,
        (false, false) => SearchBanner::EmptyResults,
        (false, true) => SearchBanner::None,
    }
}

/// 严格按非空关键词过滤本地与红心曲目，空查询不倾倒全量曲库。
pub(crate) fn matching_library_tracks(m: &Model, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() || (!m.mosaic.library_only && !m.online.selected.is_empty()) {
        return Vec::new();
    }
    let mut seen = HashSet::with_capacity(m.media.favorites.len());
    let mut matched = Vec::new();
    seen.extend(m.media.favorites.iter().copied());
    for id in m
        .media
        .favorites
        .iter()
        .copied()
        .chain((0..m.media.tracks.len()).filter(|id| !seen.contains(id)))
    {
        let Some(t) = m.media.tracks.get(id) else {
            continue;
        };
        // 聚合页只追加本地音频。资料库可再命中已收藏的在线歌曲，不展示播放缓存。
        if t.path.as_os_str().is_empty()
            && !(m.mosaic.library_only && seen.contains(&id) && m.shell.streams.contains_key(&id))
        {
            continue;
        }
        if [&t.title, &t.artist, &t.album]
            .iter()
            .any(|field| field.to_lowercase().contains(&q))
        {
            matched.push(id);
        }
    }
    matched
}

/// 按非空关键词匹配本地自建歌单。
pub(crate) fn matching_library_playlists(m: &Model, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    m.media
        .playlists
        .iter()
        .enumerate()
        .filter(|(_, pl)| pl.name.to_lowercase().contains(&q))
        .map(|(i, _)| i)
        .collect()
}

/// 构造搜索结果摘要行文案，与正式端 SearchHubStatusSummary 对齐。
pub(crate) fn search_status_summary(
    m: &Model,
    query: &str,
    song_count: usize,
    artist_count: usize,
    album_count: usize,
    lib_tracks: usize,
    lib_playlists: usize,
) -> String {
    if m.mosaic.library_only {
        return format!("你的资料库 · {lib_tracks} 首曲目 · {lib_playlists} 个歌单");
    }
    let scope = if m.online.selected.is_empty() {
        "跨平台聚合".to_owned()
    } else {
        m.online
            .plugins
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(&m.online.selected))
            .map(|p| p.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| m.online.selected.clone())
    };
    if m.shell.busy {
        if song_count > 0 {
            format!("{scope} · 已加载 {song_count} 首单曲，持续补全中…")
        } else {
            format!("正在检索「{query}」({scope})…")
        }
    } else {
        format!("{scope} · {song_count} 首单曲 · {artist_count} 位歌手 · {album_count} 张专辑")
    }
}

#[derive(PartialEq)]
pub(crate) struct HitRevision {
    tracks: u64,
    rows: usize,
    favorites: usize,
    streams: usize,
    library: bool,
    aggregate: bool,
}

impl Model {
    // 只有关键词、资料库或声源范围变化时才重建命中列表。动画与滚动沿用上次结果。
    pub(super) fn update_search_hits(&mut self, query: &str) -> bool {
        let media = &self.media;
        let revision = HitRevision {
            tracks: media.revision,
            rows: media.tracks.len(),
            favorites: media.favorites.len(),
            streams: self.shell.streams.len(),
            library: self.mosaic.library_only,
            aggregate: self.online.selected.is_empty(),
        };
        if self
            .shell
            .local_search
            .as_ref()
            .is_some_and(|(q, saved)| q == query && *saved == revision)
        {
            return false;
        }
        self.shell.selection = matching_library_tracks(self, query);
        self.shell.local_search = Some((query.to_owned(), revision));
        true
    }
}

impl Scene {
    /// 统一渲染搜索工作区：空查询呈现专辑墙浏览态，非空查询呈现结果态并固定顶栏。
    pub(super) fn search_hub(&mut self, m: &mut Model) -> Result<()> {
        if is_empty_search_query(&m.shell.query) {
            m.shell.selection.clear();
            m.shell.content_h = self.h;
            return self.wall(m);
        }

        let query = m.shell.query.trim().to_owned();
        m.online.ensure_query(&query, m.mosaic.library_only);
        m.update_search_hits(&query);
        let local_count = m.shell.selection.len();
        let local_playlists = if m.mosaic.library_only {
            matching_library_playlists(m, &query)
        } else {
            Vec::new()
        };

        let mut artists = Vec::new();
        let mut albums = Vec::new();
        let mut playlists = Vec::new();
        for (i, item) in m.online.results.iter().enumerate() {
            match item.kind.as_str() {
                "artist" => artists.push(i),
                "album" => albums.push(i),
                "playlist" => playlists.push(i),
                _ => {}
            }
        }

        let w = (self.w - X - 36.).max(280.);
        let c = ink(m);
        let mut t = 104. - m.scroll;

        let total_online_songs = local_count + m.online.songs.len();
        let heading = format!("「{query}」");
        let heading_w = (estimate_text_width(&heading, 18.) + 8.).min((w - 140.).max(80.));
        self.p
            .text(&heading, rect(X, t, heading_w, 30.), 18., Bold, c, 0.95)?;
        let summary = search_status_summary(
            m,
            &query,
            total_online_songs,
            artists.len(),
            albums.len(),
            local_count,
            local_playlists.len(),
        );
        self.p.text(
            &summary,
            rect(
                X + heading_w + 8.,
                t + 2.,
                (w - heading_w - 118.).max(40.),
                28.,
            ),
            12.,
            Text,
            c,
            0.54,
        )?;
        self.material_button(
            m,
            rect(X + w - 96., t, 96., 30.),
            "返回专辑墙",
            Cmd::Go(Page::Wall),
            Variant::Standalone,
        )?;
        t += 44.;

        let section = if m.mosaic.library_only
            && matches!(m.shell.search_section, SECTION_ARTISTS | SECTION_ALBUMS)
        {
            SECTION_ALL
        } else {
            m.shell.search_section
        };
        let single_section = matches!(section, SECTION_SONGS..=SECTION_PLAYLISTS);
        let songs_expanded = matches!(section, SECTION_SONGS | SECTION_EXPAND_SONGS);
        let show = |id| section == SECTION_ALL || section == SECTION_EXPAND_SONGS || section == id;
        if single_section {
            crate::widgets::label(
                &self.p,
                m,
                rect(X, t, 106., 28.),
                "全部结果",
                Cmd::SearchSection(SECTION_ALL),
            )?;
            t += 38.;
        }
        if !m.mosaic.library_only {
            t = self.platform_filter_chips(m, t, w)?;
            let has_any = total_online_songs > 0
                || !artists.is_empty()
                || !albums.is_empty()
                || !playlists.is_empty();
            match search_banner_state(m.shell.busy, false, has_any) {
                SearchBanner::StreamingAppend => {
                    self.p.loading_compact(
                        m,
                        rect(X + 2., t, w, 24.),
                        "正在继续加载其他平台结果…",
                        false,
                        1.,
                    )?;
                    t += 34.;
                }
                SearchBanner::FullLoading => {
                    self.p.loading_full(
                        m,
                        rect(X, t + 28., w, 120.),
                        &format!("正在搜索「{query}」…"),
                        "各平台结果将按速度陆续呈现",
                    )?;
                    t += 180.;
                }
                SearchBanner::EmptyResults => {
                    t = self.search_empty_state(m, t, w)?;
                }
                SearchBanner::None => {}
            }

            if show(SECTION_SONGS) && total_online_songs > 0 {
                t = self.search_song_matrix(
                    m,
                    t,
                    w,
                    "单曲",
                    total_online_songs,
                    true,
                    songs_expanded,
                    section == SECTION_SONGS,
                )?;
            }
            if show(SECTION_ARTISTS) && !artists.is_empty() {
                t = self.search_artist_row(m, t, w, &artists, section == SECTION_ARTISTS)?;
            }
            if show(SECTION_ALBUMS) && !albums.is_empty() {
                t = self.search_album_grid(m, t, w, "专辑", &albums, section == SECTION_ALBUMS)?;
            }
            if show(SECTION_PLAYLISTS) && !playlists.is_empty() {
                t = self.search_album_grid(
                    m,
                    t,
                    w,
                    "歌单",
                    &playlists,
                    section == SECTION_PLAYLISTS,
                )?;
            }
        } else {
            let has_any = local_count > 0 || !local_playlists.is_empty();
            if !has_any {
                t = self.search_empty_state(m, t, w)?;
            } else {
                if show(SECTION_SONGS) && local_count > 0 {
                    t = self.search_song_matrix(
                        m,
                        t,
                        w,
                        "资料库单曲",
                        local_count,
                        false,
                        songs_expanded,
                        section == SECTION_SONGS,
                    )?;
                }
                if show(SECTION_PLAYLISTS) && !local_playlists.is_empty() {
                    t = self.search_local_playlists(
                        m,
                        t,
                        w,
                        &local_playlists,
                        section == SECTION_PLAYLISTS,
                    )?;
                }
            }
        }

        m.shell.content_h = (t + m.scroll + 32.).max(self.h);
        self.search_controls(m, true)
    }

    /// 跨搜索结果与新发现页共用的液态玻璃平台筛选胶囊行，支持流体微弹与按压发光。
    pub(in crate::pages) fn platform_filter_chips(
        &mut self,
        m: &mut Model,
        mut t: f32,
        w: f32,
    ) -> Result<f32> {
        let enabled: Vec<(usize, String, String, String)> = m
            .online
            .plugins
            .iter()
            .enumerate()
            .filter(|(_, p)| p.enabled && !p.lx)
            .map(|(i, p)| {
                let label = if p.name.trim().is_empty() {
                    p.id.clone()
                } else {
                    p.name.trim().to_owned()
                };
                (i, p.id.clone(), label, p.icon.clone())
            })
            .collect();
        if enabled.is_empty() {
            return Ok(t);
        }
        let mut x = X + 2.;
        let max_x = X + w - 2.;
        let row_h = 30.;
        self.draw_platform_chip(
            m,
            &mut x,
            &mut t,
            max_x,
            row_h,
            "综合",
            None,
            m.online.selected.is_empty(),
            Cmd::Choose(None),
        )?;
        for (idx, id, label, icon_url) in enabled {
            let active = m.online.selected.eq_ignore_ascii_case(&id);
            self.draw_platform_chip(
                m,
                &mut x,
                &mut t,
                max_x,
                row_h,
                &label,
                Some((&id, &icon_url)),
                active,
                Cmd::Choose(Some(idx)),
            )?;
        }
        Ok(t + row_h + 18.)
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_platform_chip(
        &mut self,
        m: &mut Model,
        x: &mut f32,
        t: &mut f32,
        max_x: f32,
        row_h: f32,
        label: &str,
        icon_url: Option<(&str, &str)>,
        active: bool,
        cmd: Cmd,
    ) -> Result<()> {
        let icon_w = if icon_url.is_some() { 21. } else { 0. };
        let pad_x = if icon_url.is_some() { 24. } else { 30. };
        let chip_w = (estimate_text_width(label, 12.) + pad_x + icon_w).clamp(54., 184.);
        if *x + chip_w > max_x && *x > X + 2. {
            *x = X + 2.;
            *t += row_h + 8.;
        }
        let r = rect(*x, *t, chip_w, row_h);
        *x += chip_w + 8.;
        if r.bottom <= 0. || r.top >= self.h {
            return Ok(());
        }
        let act = Action::Do(cmd);
        let (face, hover, press) = m.effect(Kind::Glass, act, r);
        let glow = 0.72 * hover * (1. - press) + 0.95 * press;
        if active {
            let (bg_col, bg_a, edge_col, edge_a, fg_col) = if m.light {
                (0x161820, 0.95 - 0.05 * press, 0x000000, 0.14, 0xffffff)
            } else {
                (0xf4f6fa, 0.95 - 0.05 * press, 0xffffff, 0.16, 0x0e0f12)
            };
            self.p.fill(face, 15., bg_col, bg_a);
            self.p.edge(face, 15., edge_col, edge_a);
            self.draw_chip_content(m, face, label, icon_url, fg_col, 1., true)?;
        } else {
            self.gpu
                .surface(face, 15., m.light, 1., Variant::Standalone, glow)?;
            self.draw_chip_content(m, face, label, icon_url, ink(m), 0.86 + 0.12 * hover, false)?;
        }
        m.register(r, act);
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_chip_content(
        &self,
        m: &mut Model,
        face: crate::paint::Rect,
        label: &str,
        icon_url: Option<(&str, &str)>,
        fg_col: u32,
        fg_a: f32,
        active: bool,
    ) -> Result<()> {
        let h = face.bottom - face.top;
        if let Some((src_id, url)) = icon_url {
            let badge = resolve_badge(src_id, &m.online.plugins);
            self.source_mark(
                m,
                rect(face.left + 11., face.top + (h - 15.) * 0.5, 15., 15.),
                4.,
                url,
                badge.dot_color,
                7.,
            )?;
            self.p.text(
                label,
                rect(
                    face.left + 31.,
                    face.top,
                    (face.right - face.left - 41.).max(1.),
                    h,
                ),
                12.,
                if active { Bold } else { Text },
                fg_col,
                fg_a,
            )
        } else {
            self.p.text(
                label,
                face,
                12.,
                if active { CenterBold } else { Center },
                fg_col,
                fg_a,
            )
        }
    }

    /// 渲染带悬停箭头滑移的区块标题及右侧可选折叠/展开操作链接。
    pub(in crate::pages) fn section_title_action(
        &self,
        m: &mut Model,
        t: f32,
        title: &str,
        section: u8,
        trailing: Option<&str>,
        trailing_cmd: Option<Cmd>,
    ) -> Result<()> {
        let c = ink(m);
        let title_w = estimate_text_width(title, 19.) + 6.;
        let header = rect(X, t, title_w + 26., 28.);
        let header_act = Action::Do(Cmd::SearchSection(section));
        let (_, hover, press) = m.effect(Kind::Button, header_act, header);
        self.p.text(
            title,
            rect(X, t, title_w, 28.),
            19.,
            Bold,
            c,
            0.95 - 0.08 * press,
        )?;
        self.p.text(
            "\u{e76c}",
            rect(X + title_w + 2. + 3. * hover, t + 2., 14., 26.),
            11.5,
            Icon,
            c,
            0.44 + 0.34 * hover,
        )?;
        m.register(header, header_act);

        if let Some(right_text) = trailing {
            let w = (self.w - X - 36.).max(280.);
            let btn_w = (estimate_text_width(right_text, 12.) + 20.).clamp(52., 136.);
            let btn_r = rect(X + w - btn_w, t + 2., btn_w, 24.);
            if let Some(cmd) = trailing_cmd {
                let act = Action::Do(cmd);
                let (face, h, p) = m.effect(Kind::Button, act, btn_r);
                if h > 0.001 || p > 0.001 {
                    self.p.fill(
                        face,
                        12.,
                        c,
                        (if m.light { 0.055 } else { 0.085 }) * h + 0.05 * p,
                    );
                }
                self.p
                    .text(right_text, face, 12., Center, c, 0.64 + 0.30 * h)?;
                m.register(btn_r, act);
            } else {
                self.p.text(right_text, btn_r, 12., Center, c, 0.56)?;
            }
        }
        Ok(())
    }
}
