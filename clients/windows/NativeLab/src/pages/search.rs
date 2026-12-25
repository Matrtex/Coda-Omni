// 搜索工作区结果视图：平台筛选胶囊、流式追加提示、方案 A 单曲矩阵与资料库检索。
use super::{
    badges::{estimate_text_width, resolve_badge, responsive_columns, should_show_badge},
    X,
};
use crate::{
    glass::Variant,
    model::{Action, Model, Page},
    paint::{inside, rect, Font::*},
    shell::Cmd,
    view::{ink, time, Scene},
    widgets::response,
};
use std::collections::HashSet;
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SearchBanner {
    FullLoading,
    StreamingAppend,
    EmptyResults,
    None,
}

#[derive(Clone, Copy)]
enum SongEntry {
    Local(usize),
    Online(usize),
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
    if q.is_empty() {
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
        if t.path.as_os_str().is_empty() && !m.shell.streams.contains_key(&id) {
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

impl Model {
    // 只有关键词、资料库或声源记录变化时才重建命中列表。动画与滚动沿用上次结果。
    pub(super) fn update_search_hits(&mut self, query: &str) -> bool {
        let media = &self.media;
        let revision = (
            media.revision,
            media.tracks.len(),
            media.favorites.len(),
            self.shell.streams.len(),
        );
        if self
            .shell
            .local_search
            .as_ref()
            .is_some_and(|(q, a, b, c, d)| q == query && (*a, *b, *c, *d) == revision)
        {
            return false;
        }
        self.shell.selection = matching_library_tracks(self, query);
        self.shell.local_search = Some((
            query.to_owned(),
            revision.0,
            revision.1,
            revision.2,
            revision.3,
        ));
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
        if !m.mosaic.library_only
            && m.mosaic.last_online_query != query
            && m.online.songs.is_empty()
            && m.online.results.is_empty()
            && !m.shell.busy
        {
            m.mosaic.last_online_query.clone_from(&query);
            m.online.search(&query);
        } else if !m.mosaic.library_only {
            m.mosaic.last_online_query.clone_from(&query);
        }

        m.update_search_hits(&query);
        let local_count = m.shell.selection.len();
        let local_playlists = matching_library_playlists(m, &query);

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

            if total_online_songs > 0 {
                t = self.search_song_matrix(m, t, w, "单曲", total_online_songs, true)?;
            }
            if !artists.is_empty() {
                t = self.search_artist_row(m, t, w, &artists)?;
            }
            if !albums.is_empty() {
                t = self.search_album_grid(m, t, w, "专辑", &albums)?;
            }
            if !playlists.is_empty() {
                t = self.search_album_grid(m, t, w, "歌单", &playlists)?;
            }
        } else {
            let has_any = local_count > 0 || !local_playlists.is_empty();
            if !has_any {
                t = self.search_empty_state(m, t, w)?;
            } else {
                if local_count > 0 {
                    t = self.search_song_matrix(m, t, w, "资料库单曲", local_count, false)?;
                }
                if !local_playlists.is_empty() {
                    t = self.search_local_playlists(m, t, w, &local_playlists)?;
                }
            }
        }

        m.shell.content_h = (t + m.scroll + 32.).max(self.h);
        self.search_controls(m, true)
    }

    fn platform_filter_chips(&self, m: &mut Model, mut t: f32, w: f32) -> Result<f32> {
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
        let mut x = X;
        let max_x = X + w;
        let row_h = 30.;
        let draw_chip = |this: &Self,
                         m: &mut Model,
                         x: &mut f32,
                         t: &mut f32,
                         label: &str,
                         icon_url: Option<(&str, &str)>,
                         active: bool,
                         cmd: Cmd|
         -> Result<()> {
            let icon_w = if icon_url.is_some() { 21. } else { 0. };
            let chip_w = (estimate_text_width(label, 12.) + 26. + icon_w).clamp(52., 180.);
            if *x + chip_w > max_x && *x > X {
                *x = X;
                *t += row_h + 8.;
            }
            let r = rect(*x, *t, chip_w, row_h);
            let act = Action::Do(cmd);
            let hover = response(m, r, act);
            let (bg_col, bg_a, fg_col, fg_a) = if active {
                if m.light {
                    (0x161820, 0.96, 0xffffff, 1.)
                } else {
                    (0xf4f6fa, 0.96, 0x0e0f12, 1.)
                }
            } else if m.light {
                (0xffffff, 0.88 + 0.12 * hover, 0x141518, 0.82)
            } else {
                (0xffffff, 0.08 + 0.07 * hover, 0xffffff, 0.86)
            };
            this.p.fill(r, 15., bg_col, bg_a);
            this.p.edge(
                r,
                15.,
                if m.light { 0x000000 } else { 0xffffff },
                if active { 0.14 } else { 0.09 },
            );
            let text_x = if let Some((src_id, url)) = icon_url {
                let badge = resolve_badge(src_id, &m.online.plugins);
                this.source_mark(
                    m,
                    rect(r.left + 10., r.top + 7.5, 15., 15.),
                    4.,
                    url,
                    badge.dot_color,
                    7.,
                )?;
                r.left + 30.
            } else {
                r.left + 10.
            };
            this.p.text(
                label,
                rect(text_x, r.top, (r.right - text_x - 10.).max(1.), row_h),
                12.,
                if icon_url.is_some() { Text } else { Center },
                fg_col,
                fg_a,
            )?;
            m.register(r, act);
            *x += chip_w + 8.;
            Ok(())
        };

        draw_chip(
            self,
            m,
            &mut x,
            &mut t,
            "综合",
            None,
            m.online.selected.is_empty(),
            Cmd::Choose(None),
        )?;
        for (idx, id, label, icon_url) in enabled {
            let active = m.online.selected.eq_ignore_ascii_case(&id);
            draw_chip(
                self,
                m,
                &mut x,
                &mut t,
                &label,
                Some((&id, &icon_url)),
                active,
                Cmd::Choose(Some(idx)),
            )?;
        }
        Ok(t + row_h + 16.)
    }

    pub(super) fn section_title(
        &self,
        m: &Model,
        t: f32,
        title: &str,
        trailing: Option<&str>,
    ) -> Result<()> {
        let c = ink(m);
        let title_w = estimate_text_width(title, 19.) + 6.;
        self.p
            .text(title, rect(X, t, title_w, 28.), 19., Bold, c, 0.95)?;
        self.p.text(
            "\u{e76c}",
            rect(X + title_w + 2., t + 2., 14., 26.),
            11.5,
            Icon,
            c,
            0.44,
        )?;
        if let Some(right_text) = trailing {
            let w = self.w - X - 36.;
            self.p.text(
                right_text,
                rect(X + w - 104., t + 2., 104., 24.),
                12.,
                Center,
                c,
                0.56,
            )?;
        }
        Ok(())
    }

    fn search_song_matrix(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        heading: &str,
        count: usize,
        allow_badge: bool,
    ) -> Result<f32> {
        let cols = responsive_columns(w + 18., 340., 2, 4);
        let gap = 16.;
        let col_w = (w - gap * (cols - 1) as f32) / cols as f32;
        let count_hint = (count > cols * 4).then(|| format!("共 {} 首", count));
        self.section_title(m, t, heading, count_hint.as_deref())?;

        let start = t + 38.;
        let row_h = 56.;
        let rows = count.div_ceil(cols);
        let show_badge = allow_badge && should_show_badge(&m.online.selected);
        let c = ink(m);

        let first = ((-start / row_h).floor().max(0.) as usize).min(rows);
        let end = (((self.h - start) / row_h).ceil().max(0.) as usize).min(rows);
        for r_idx in first..end {
            let y = start + r_idx as f32 * row_h;
            if y + row_h < 0. || y > self.h {
                continue;
            }
            for c_idx in 0..cols {
                let pos = r_idx * cols + c_idx;
                if pos >= count {
                    break;
                }
                let entry = if let Some(&local) = m.shell.selection.get(pos) {
                    SongEntry::Local(local)
                } else {
                    SongEntry::Online(pos - m.shell.selection.len())
                };
                let x = X + c_idx as f32 * (col_w + gap);
                let cell = rect(x, y, col_w, 54.);
                let (title, subtitle, duration, badge, action, cover) = match entry {
                    SongEntry::Local(id) => {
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
                    SongEntry::Online(idx) => {
                        let song = &m.online.songs[idx];
                        let sub = if song.album.is_empty() {
                            song.artist.clone()
                        } else {
                            format!("{} · {}", song.artist, song.album)
                        };
                        let badge =
                            show_badge.then(|| resolve_badge(&song.source, &m.online.plugins));
                        (
                            song.title.clone(),
                            sub,
                            song.duration as f32,
                            badge,
                            Action::Do(Cmd::Remote(idx, false)),
                            Err(song.cover.clone()),
                        )
                    }
                };
                if inside(cell, m.cursor.0, m.cursor.1) {
                    self.p.fill(cell, 10., c, if m.light { 0.04 } else { 0.07 });
                }
                let art_r = rect(x + 2., y + 6., 42., 42.);
                match cover {
                    Ok(local_id) => {
                        self.p.queue_cover(m, local_id);
                        self.p.image(local_id, art_r, 8., false, 1.)?;
                    }
                    Err(url) => self.remote_image(m, &url, art_r, 8.)?,
                }
                let mut right = x + col_w - 4.;
                let dur_w = 38.;
                self.p.text(
                    &time(duration),
                    rect(right - dur_w, y, dur_w, 54.),
                    11.,
                    Center,
                    c,
                    0.46,
                )?;
                right -= dur_w + 4.;
                if let Some(ref b) = badge {
                    let bw = self.song_badge(m, right, y + 27., b)?;
                    right -= bw + 6.;
                }
                let text_x = x + 52.;
                let text_w = (right - text_x).max(32.);
                self.p.text(
                    &title,
                    rect(text_x, y + 8., text_w, 19.),
                    13.,
                    Bold,
                    c,
                    0.94,
                )?;
                self.p.text(
                    &subtitle,
                    rect(text_x, y + 28., text_w, 17.),
                    11.,
                    Text,
                    c,
                    0.60,
                )?;
                self.p.fill(
                    rect(text_x, y + 53.3, (col_w - 52.).max(1.), 0.65),
                    0.,
                    c,
                    if m.light { 0.05 } else { 0.08 },
                );
                m.register(cell, action);
            }
        }
        Ok(start + rows as f32 * row_h + 20.)
    }
}
