// 搜索与新发现共享的歌手肖像行、专辑与歌单卡片墙、空态及远程详情加载页脚。
use super::{
    badges::{resolve_badge, responsive_columns, should_show_badge, SourceBadge},
    search::{SECTION_ALBUMS, SECTION_ARTISTS, SECTION_PLAYLISTS},
    X,
};
use crate::{
    glass::Variant,
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{inside, rect, Font::*},
    shell::Cmd,
    view::{ink, Scene},
};
use windows::core::Result;

#[derive(Clone, Debug)]
pub(in crate::pages) struct ArtistCard {
    pub(in crate::pages) name: String,
    pub(in crate::pages) cover: String,
    pub(in crate::pages) source: String,
    pub(in crate::pages) action: Action,
}

#[derive(Clone, Debug)]
pub(in crate::pages) struct AlbumCard {
    pub(in crate::pages) name: String,
    pub(in crate::pages) subtitle: String,
    pub(in crate::pages) cover: String,
    pub(in crate::pages) source: String,
    pub(in crate::pages) action: Action,
    pub(in crate::pages) artist_action: Option<Action>,
}

/// 歌手默认展示单行精选，点击区块标题或「全部」展开完整网格。
pub(in crate::pages) fn visible_artist_count(total: usize, cols: usize, expanded: bool) -> usize {
    if expanded {
        total
    } else {
        total.min(cols)
    }
}

/// 专辑与歌单默认展示两行唱片墙，点击区块标题或「全部」展开完整网格。
pub(in crate::pages) fn visible_album_count(total: usize, cols: usize, expanded: bool) -> usize {
    if expanded {
        total
    } else {
        total.min(cols.saturating_mul(2))
    }
}

impl Scene {
    pub(super) fn remote_detail(&mut self, m: &mut Model, mut t: f32) -> Result<f32> {
        let w = self.w - X - 36.;
        let c = ink(m);
        t = self.detail_header(m, t)?;
        if m.shell.busy && m.online.songs.is_empty() && m.online.results.is_empty() {
            self.p.loading_full(
                m,
                rect(X, t + 16., w, 130.),
                "正在加载曲目列表…",
                "严格从当前来源平台读取",
            )?;
            return Ok(t + 160.);
        }
        if !m.shell.busy && m.online.songs.is_empty() && m.online.results.is_empty() {
            self.p.fill(
                rect(X, t, w, 72.),
                16.,
                if m.light { 0xf2f3f6 } else { 0x16161a },
                1.,
            );
            self.p.text(
                "暂时未能加载到曲目",
                rect(X, t, w - 128., 72.),
                13.,
                Center,
                c,
                0.62,
            )?;
            crate::widgets::label(
                &self.p,
                m,
                rect(X + w - 106., t + 20., 88., 32.),
                "重试",
                Cmd::ReloadDetail,
            )?;
            return Ok(t + 92.);
        }
        if !m.online.results.is_empty() {
            t = self.carousel(m, t, super::carousel::Row::Detail)?;
        }
        if !m.online.songs.is_empty() {
            t = self.remote_rows(m, t, false)?;
        }
        if m.online.can_prefetch() && t - self.h < 360. {
            m.online.more();
        }
        if m.shell.busy && !m.online.songs.is_empty() {
            self.p
                .loading_compact(m, rect(X, t, w, 34.), "正在加载更多曲目…", true, 1.)?;
            t += 46.;
        } else if m.online.has_more {
            self.material_button(
                m,
                rect(X + (w - 120.) * 0.5, t, 120., 34.),
                "加载更多",
                Cmd::More,
                Variant::Standalone,
            )?;
            t += 46.;
        }
        Ok(t)
    }

    /// 通用歌手圆形肖像行/网格：支持 LiquidAlbumCard 悬停微弹上浮与按压回缩。
    pub(in crate::pages) fn artist_grid_section(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        items: &[ArtistCard],
        expanded: bool,
    ) -> Result<f32> {
        let cols = responsive_columns(w + 14., 148., 5, 10);
        let shown = visible_artist_count(items.len(), cols, expanded);
        let (trailing, trailing_cmd) = if !expanded && items.len() > shown {
            (
                Some(format!("全部 {} 位", items.len())),
                Some(Cmd::SearchSection(SECTION_ARTISTS)),
            )
        } else if expanded {
            (Some(format!("共 {} 位", items.len())), None)
        } else {
            (None, None)
        };
        self.section_title_action(
            m,
            t,
            "歌手",
            SECTION_ARTISTS,
            trailing.as_deref(),
            trailing_cmd,
        )?;

        let step = (w + 14.) / cols as f32;
        let show_badge = should_show_badge(&m.online.selected);
        let c = ink(m);
        let start = t + 42.;
        let row_h = if show_badge { 154. } else { 138. };

        for (r, line) in items[..shown].chunks(cols).enumerate() {
            let row_y = start + r as f32 * row_h;
            if row_y + row_h <= 0. || row_y >= self.h {
                continue;
            }
            for (slot, item) in line.iter().enumerate() {
                let badge: Option<SourceBadge> =
                    show_badge.then(|| resolve_badge(&item.source, &m.online.plugins));
                let cx = X + slot as f32 * step + (step - 14.) * 0.5;
                let portrait = rect(cx - 52., row_y, 104., 104.);
                let hit = rect(cx - 56., row_y, 112., row_h);
                let (face, hover, press) = m.effect(Kind::Album, item.action, portrait);
                let visual = scaled(face, 1. - 0.03 * press, 1.0 * press);
                let dy = (visual.top - portrait.top) * 0.6;
                self.artist_portrait(m, visual, &item.name, &item.cover, badge.as_ref())?;
                if hover > 0.01 {
                    self.p.edge(
                        visual,
                        (visual.right - visual.left) * 0.5,
                        c,
                        if m.light { 0.10 } else { 0.18 } * hover,
                    );
                }
                self.p.text(
                    &item.name,
                    rect(cx - 56., row_y + 112. + dy, 112., 19.),
                    12.5,
                    Center,
                    c,
                    0.94 + 0.06 * hover,
                )?;
                if let Some(ref b) = badge {
                    self.p.text(
                        &b.label,
                        rect(cx - 56., row_y + 132. + dy, 112., 16.),
                        10.8,
                        Center,
                        c,
                        0.48 + 0.14 * hover,
                    )?;
                }
                m.register(hit, item.action);
            }
        }
        Ok(start + row_h * shown.div_ceil(cols) as f32 + 24.)
    }

    pub(super) fn search_artist_row(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        indices: &[usize],
        expanded: bool,
    ) -> Result<f32> {
        let items: Vec<ArtistCard> = indices
            .iter()
            .filter_map(|&orig_idx| {
                let item = m.online.results.get(orig_idx)?;
                Some(ArtistCard {
                    name: item.name.clone(),
                    cover: item.cover.clone(),
                    source: item.source.clone(),
                    action: Action::Do(Cmd::Shelf(orig_idx, true)),
                })
            })
            .collect();
        self.artist_grid_section(m, t, w, &items, expanded)
    }

    /// 通用专辑与歌单卡片墙：支持 LiquidAlbumCard 悬停微弹上浮、按压回缩与歌手副标题直达。
    #[allow(clippy::too_many_arguments)]
    pub(in crate::pages) fn album_grid_section(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        heading: &str,
        section_id: u8,
        items: &[AlbumCard],
        expanded: bool,
    ) -> Result<f32> {
        let cols = responsive_columns(w + 18., 202., 4, 8);
        let shown = visible_album_count(items.len(), cols, expanded);
        let unit = if section_id == SECTION_PLAYLISTS {
            "个"
        } else {
            "张"
        };
        let (trailing, trailing_cmd) = if !expanded && items.len() > shown {
            (
                Some(format!("全部 {} {unit}", items.len())),
                Some(Cmd::SearchSection(section_id)),
            )
        } else if expanded {
            (Some(format!("共 {} {unit}", items.len())), None)
        } else {
            (None, None)
        };
        self.section_title_action(m, t, heading, section_id, trailing.as_deref(), trailing_cmd)?;

        let gap = 18.;
        let side = (w - gap * (cols - 1) as f32) / cols as f32;
        let show_badge = should_show_badge(&m.online.selected);
        let c = ink(m);
        let start = t + 42.;
        let cell_h = side + 62.;
        let rows = shown.div_ceil(cols);

        for (slot, item) in items[..shown].iter().enumerate() {
            let r_idx = slot / cols;
            let c_idx = slot % cols;
            let y = start + r_idx as f32 * cell_h;
            if y + cell_h < 0. || y > self.h {
                continue;
            }
            let x = X + c_idx as f32 * (side + gap);
            let cover = rect(x, y, side, side);
            let (face, hover, press) = m.effect(Kind::Album, item.action, cover);
            let visual = scaled(face, 1. - 0.028 * press, 1.2 * press);
            let dy = (visual.top - cover.top) * 0.5;
            self.remote_image(m, &item.cover, visual, 14.)?;
            if hover > 0.01 {
                self.p.edge(
                    visual,
                    14.,
                    0xffffff,
                    if m.light { 0.24 } else { 0.16 } * hover,
                );
            }
            if show_badge {
                let badge = resolve_badge(&item.source, &m.online.plugins);
                self.album_overlay_badge(m, visual, &badge)?;
            }
            let card_r = rect(x, y, side, side + 48.);
            m.register(card_r, item.action);
            let card_hovered = inside(card_r, m.cursor.0, m.cursor.1);
            let (sc, sa) = crate::view::sub_ink(m);
            self.hover_marquee(
                m,
                0x5341_0001 ^ (slot as u64) ^ ((section_id as u64) << 16),
                card_hovered,
                &item.name,
                rect(x, y + side + 8. + dy, side, 20.),
                14.,
                Semi,
                c,
                1.,
            )?;
            let sub_r = rect(x, y + side + 29. + dy, side, 18.);
            let sub_hot = item.artist_action.is_some() && inside(sub_r, m.cursor.0, m.cursor.1);
            self.p.text(
                &item.subtitle,
                sub_r,
                12.,
                Text,
                if sub_hot { c } else { sc },
                if sub_hot { 1. } else { sa },
            )?;
            if let Some(artist_act) = item.artist_action {
                m.register(sub_r, artist_act);
            }
        }
        Ok(start + rows as f32 * cell_h + 14.)
    }

    pub(super) fn search_album_grid(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        heading: &str,
        indices: &[usize],
        expanded: bool,
    ) -> Result<f32> {
        let section_id = if heading == "专辑" {
            SECTION_ALBUMS
        } else {
            SECTION_PLAYLISTS
        };
        let items: Vec<AlbumCard> = indices
            .iter()
            .filter_map(|&orig_idx| {
                let item = m.online.results.get(orig_idx)?;
                let subtitle = if item.artist.is_empty() {
                    resolve_badge(&item.source, &m.online.plugins).label
                } else {
                    item.artist.clone()
                };
                let artist_action = item
                    .artist_shelf()
                    .map(|_| Action::Do(Cmd::ShelfArtist(orig_idx, true)));
                Some(AlbumCard {
                    name: item.name.clone(),
                    subtitle,
                    cover: item.cover.clone(),
                    source: item.source.clone(),
                    action: Action::Do(Cmd::Shelf(orig_idx, true)),
                    artist_action,
                })
            })
            .collect();
        self.album_grid_section(m, t, w, heading, section_id, &items, expanded)
    }

    pub(super) fn search_cloud_library_playlists(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        indices: &[usize],
        expanded: bool,
    ) -> Result<f32> {
        let items: Vec<AlbumCard> = indices
            .iter()
            .filter_map(|&orig_idx| {
                let item = m.online.shelves.get(orig_idx)?;
                let subtitle = if let Some(n) = item.track_count.filter(|&n| n > 0) {
                    format!("{} · {n} 首", resolve_badge(&item.source, &m.online.plugins).label)
                } else {
                    resolve_badge(&item.source, &m.online.plugins).label
                };
                Some(AlbumCard {
                    name: item.name.clone(),
                    subtitle,
                    cover: item.cover.clone(),
                    source: item.source.clone(),
                    action: Action::Do(Cmd::Shelf(orig_idx, false)),
                    artist_action: None,
                })
            })
            .collect();
        self.album_grid_section(m, t, w, "云端歌单", SECTION_PLAYLISTS, &items, expanded)
    }

    pub(super) fn search_local_playlists(
        &self,
        m: &mut Model,
        t: f32,
        w: f32,
        indices: &[usize],
        expanded: bool,
    ) -> Result<f32> {
        let cols = responsive_columns(w + 16., 196., 3, 6);
        let shown = visible_album_count(indices.len(), cols, expanded);
        let (trailing, trailing_cmd) = if !expanded && indices.len() > shown {
            (
                Some(format!("全部 {} 个", indices.len())),
                Some(Cmd::SearchSection(SECTION_PLAYLISTS)),
            )
        } else if expanded {
            (Some(format!("共 {} 个", indices.len())), None)
        } else {
            (None, None)
        };
        self.section_title_action(
            m,
            t,
            "我的歌单",
            SECTION_PLAYLISTS,
            trailing.as_deref(),
            trailing_cmd,
        )?;
        let gap = 16.;
        let side = (w - gap * (cols - 1) as f32) / cols as f32;
        let c = ink(m);
        let start = t + 42.;
        let cell_h = side + 60.;
        let rows = shown.div_ceil(cols);

        for (slot, &pl_idx) in indices[..shown].iter().enumerate() {
            let r_idx = slot / cols;
            let c_idx = slot % cols;
            let y = start + r_idx as f32 * cell_h;
            if y + cell_h < 0. || y > self.h {
                continue;
            }
            let x = X + c_idx as f32 * (side + gap);
            let pl = &m.media.playlists[pl_idx];
            let name = pl.name.clone();
            let track_count = pl.tracks.len();
            let first_track = pl.tracks.first().copied();
            let cover = rect(x, y, side, side);
            let action = Action::Do(Cmd::Go(Page::Playlist(pl_idx)));
            let (face, hover, press) = m.effect(Kind::Album, action, cover);
            let visual = scaled(face, 1. - 0.028 * press, 1.2 * press);
            let dy = (visual.top - cover.top) * 0.5;
            if let Some(id) = first_track {
                self.p.queue_cover(m, id);
                self.p.image(id, visual, 14., false, 1.)?;
            } else {
                self.p
                    .fill(visual, 14., if m.light { 0xededf1 } else { 0x1b1c22 }, 1.);
                self.p.text("\u{e8d6}", visual, 34., Icon, c, 0.45)?;
            }
            if hover > 0.01 {
                self.p.edge(
                    visual,
                    14.,
                    0xffffff,
                    if m.light { 0.24 } else { 0.16 } * hover,
                );
            }
            let card_r = rect(x, y, side, side + 48.);
            let card_hovered = inside(card_r, m.cursor.0, m.cursor.1);
            self.hover_marquee(
                m,
                0x5350_0002 ^ (slot as u64),
                card_hovered,
                &name,
                rect(x, y + side + 8. + dy, side, 20.),
                13.,
                Bold,
                c,
                0.94 + 0.06 * hover,
            )?;
            self.p.text(
                &format!("本地歌单 · {track_count} 首"),
                rect(x, y + side + 29. + dy, side, 18.),
                11.5,
                Text,
                c,
                0.60,
            )?;
            m.register(card_r, action);
        }
        Ok(start + rows as f32 * cell_h + 14.)
    }

    pub(super) fn search_empty_state(&mut self, m: &mut Model, t: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        let cx = X + w * 0.5;
        self.p.text(
            "未找到匹配内容",
            rect(X, t + 56., w, 28.),
            18.,
            Center,
            c,
            0.94,
        )?;
        self.p.text(
            "可尝试更换关键词，或切换右上角「全部声源 / 你的资料库」继续检索",
            rect(X, t + 90., w, 22.),
            12.5,
            Center,
            c,
            0.54,
        )?;
        self.material_button(
            m,
            rect(cx - 56., t + 126., 112., 34.),
            "返回专辑墙",
            Cmd::Go(Page::Wall),
            Variant::Standalone,
        )?;
        Ok(t + 190.)
    }
}

/// 严格按非空关键词过滤本地、红心收藏与最近播放曲目，空查询不倾倒全量曲库。
pub(crate) fn matching_library_tracks(m: &Model, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() || (!m.mosaic.library_only && !m.online.selected.is_empty()) {
        return Vec::new();
    }
    let mut allowed: std::collections::HashSet<usize> = m.media.favorites.iter().copied().collect();
    if m.mosaic.library_only {
        allowed.extend(m.media.history.iter().copied());
        for pl in &m.media.playlists {
            allowed.extend(pl.tracks.iter().copied());
        }
    }
    let mut seen = std::collections::HashSet::with_capacity(allowed.len() + 16);
    let mut matched = Vec::new();
    for id in m
        .media
        .favorites
        .iter()
        .copied()
        .chain(m.media.history.iter().copied())
        .chain(0..m.media.tracks.len())
    {
        if !seen.insert(id) {
            continue;
        }
        let Some(t) = m.media.tracks.get(id) else {
            continue;
        };
        if t.path.as_os_str().is_empty()
            && !(m.mosaic.library_only
                && allowed.contains(&id)
                && m.shell.streams.contains_key(&id))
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

/// 按非空关键词匹配已登录云端账户歌单（仅在「你的资料库」检索中合并呈现）。
pub(crate) fn matching_cloud_library_playlists(m: &Model, query: &str) -> Vec<usize> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    m.online
        .shelves
        .iter()
        .enumerate()
        .filter(|(_, s)| {
            s.account
                && s.kind == "playlist"
                && (s.name.to_lowercase().contains(&q) || s.artist.to_lowercase().contains(&q))
        })
        .map(|(i, _)| i)
        .collect()
}
