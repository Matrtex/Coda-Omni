// 按平台数据区分个人歌单、推荐歌单、精选歌曲、热门唱片与详情条目。
use super::*;
use crate::interactions::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::pages) enum Item {
    LocalList(usize),
    Shelf(usize, bool),
    Local(usize),
    Remote(usize),
    Discovery(usize),
}

impl Row {
    pub(crate) fn title(self, m: &Model) -> &'static str {
        match self {
            Self::Mine => "我的歌单",
            Self::Recommended
                if m.online
                    .shelves
                    .iter()
                    .any(|s| s.kind == "playlist" && !s.account && s.personalized) =>
            {
                "为你专属推荐歌单"
            }
            Self::Recommended => "推荐歌单",
            Self::Featured => "为你精选",
            Self::Albums => "热门唱片与发现",
            Self::Detail => "歌手与专辑",
        }
    }
    pub(in crate::pages) fn items(self, m: &Model) -> Vec<Item> {
        let mut out = Vec::new();
        let source = &m.online.selected;
        let visible = |s: &str| source.is_empty() || s == source;
        let records = |kind: &'static str, account: bool| {
            m.online
                .shelves
                .iter()
                .enumerate()
                .filter(move |(_, s)| s.account == account && s.kind == kind && visible(&s.source))
                .map(|(i, _)| Item::Shelf(i, false))
        };
        match self {
            Self::Mine => {
                out.extend((0..m.media.playlists.len()).map(Item::LocalList));
                out.extend(records("playlist", true));
            }
            Self::Recommended => out.extend(records("playlist", false)),
            Self::Featured => {
                if m.online.recommend.is_empty() {
                    out.extend(m.shell.selection.iter().take(12).copied().map(Item::Local));
                } else {
                    out.extend((0..m.online.recommend.len().min(12)).map(Item::Remote));
                }
            }
            Self::Albums => {
                if m.page == Page::Discover
                    || (m.page == Page::Browse(Self::Albums) && m.shell.opened_from_discovery())
                {
                    out.extend((0..m.online.discovery.len()).map(Item::Discovery));
                }
                out.extend(records("album", false));
                if out.is_empty() {
                    if m.online.recommend.len() > 14 {
                        out.extend((14..m.online.recommend.len().min(30)).map(Item::Remote));
                    } else {
                        if m.shell.selection.len() < 5 {
                            out.extend((0..m.online.recommend.len()).map(Item::Remote));
                        }
                        out.extend(m.shell.selection.iter().copied().map(Item::Local));
                        out.truncate(16);
                    }
                }
            }
            Self::Detail => out.extend((0..m.online.results.len()).map(|i| Item::Shelf(i, true))),
        }
        out
    }
    fn metrics(self) -> (f32, f32, f32) {
        match self {
            Self::Mine => (214., 68., 24.),
            Self::Featured => (226., 266., 16.),
            _ => (168., 232., 16.),
        }
    }
}

/// 哈希当前可见横排卡片的实体身份与详情上下文，确保等长整批替换不会命中旧图或旧操作。
pub(super) fn hash_visible_items(
    m: &Model,
    items: &[Item],
    first: usize,
    end: usize,
    h: &mut impl std::hash::Hasher,
) {
    use std::hash::Hash;
    std::mem::discriminant(&m.page).hash(h);
    if let Some(d) = &m.shell.detail {
        (&d.source, &d.id, &d.kind, &d.name).hash(h);
    }
    m.shell.opened_from_discovery().hash(h);
    (first, end, items.len()).hash(h);
    for &it in items.iter().take(end).skip(first) {
        match it {
            Item::LocalList(i) => {
                (0u8, i).hash(h);
                if let Some(pl) = m.media.playlists.get(i) {
                    (&pl.name, pl.tracks.len(), pl.tracks.first()).hash(h);
                }
            }
            Item::Local(i) => {
                (1u8, i).hash(h);
                if let Some(t) = m.media.tracks.get(i) {
                    (&t.title, &t.artist, &t.album).hash(h);
                }
            }
            Item::Remote(i) => {
                (2u8, i).hash(h);
                if let Some(s) = m.online.recommend.get(i) {
                    (&s.source, &s.id, &s.title, &s.artist, &s.album, &s.cover).hash(h);
                }
            }
            Item::Shelf(i, result) => {
                (3u8, result, i).hash(h);
                let list = if result {
                    &m.online.results
                } else {
                    &m.online.shelves
                };
                if let Some(s) = list.get(i) {
                    (
                        &s.source,
                        &s.id,
                        &s.kind,
                        &s.name,
                        &s.artist,
                        &s.cover,
                        &s.group,
                        s.track_count,
                        s.play_count,
                        s.personalized,
                    )
                        .hash(h);
                }
            }
            Item::Discovery(i) => {
                (4u8, i).hash(h);
                if let Some(s) = m.online.discovery.get(i) {
                    (&s.source, &s.id, &s.name, &s.artist, &s.cover).hash(h);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn strip_cache_key(
    m: &Model,
    row: Row,
    bounds: Rect,
    edges: (bool, bool),
    offset: f32,
    items: &[Item],
    first: usize,
    end: usize,
    dpi: u32,
    albums_revision: u64,
) -> Option<u64> {
    if !edges.1 {
        return None;
    }
    use std::hash::{DefaultHasher, Hash, Hasher};
    let (w, _, gap) = row.metrics();
    let step = w + gap;
    let right_zone = rect(
        bounds.right - 120.,
        bounds.top - 16.,
        136.,
        bounds.bottom - bounds.top + 32.,
    );
    let right_edge_active = inside(right_zone, m.cursor.0, m.cursor.1);
    // 指针位于右缘 120 DIP 或右缘卡片正在微动效/播放波纹中时跳过条带缓存，避免卡片热点尚未注册导致命中旧条带。
    let strip_dynamic = right_edge_active
        || m.shell.micro.moving_in(right_zone)
        || (m.playing()
            && items.iter().enumerate().take(end).skip(first).any(|(n, &it)| {
                let inset = if row == Row::Mine { 10. } else { 4. };
                let x = X + inset + n as f32 * step - offset;
                x + w > bounds.right - 96. && super::play_button::is_item_playing(m, it)
            }));
    if strip_dynamic {
        return None;
    }
    let mut hasher = DefaultHasher::new();
    (row as u8).hash(&mut hasher);
    (bounds.right - bounds.left).to_bits().hash(&mut hasher);
    (bounds.bottom - bounds.top).to_bits().hash(&mut hasher);
    dpi.hash(&mut hasher);
    m.light.hash(&mut hasher);
    edges.0.hash(&mut hasher);
    offset.to_bits().hash(&mut hasher);
    albums_revision.hash(&mut hasher);
    m.media.revision.hash(&mut hasher);
    m.media.list_revision.hash(&mut hasher);
    m.online.hash_ui(&mut hasher);
    hash_visible_items(m, items, first, end, &mut hasher);
    m.playing().hash(&mut hasher);
    m.display_index().hash(&mut hasher);
    // 宽卡左半在右缘区外稳态悬停时，其右半可能伸入模糊条带，纳入交叠微动效状态防止回落旧条带。
    m.shell
        .micro
        .hash_hover_overlapping([Some(right_zone), None], 0.0, m.cursor.0, m.cursor.1, &mut hasher);
    Some(hasher.finish())
}

impl Scene {
    pub(in crate::pages) fn carousel(&self, m: &mut Model, mut t: f32, row: Row) -> Result<f32> {
        let items = row.items(m);
        if items.is_empty() {
            return Ok(t);
        }
        let (w, h, gap) = row.metrics();
        let step = w + gap;
        if matches!(row, Row::Featured | Row::Albums) {
            self.p.fill(
                rect(X, t, self.w - X - 36., 0.8),
                0.,
                ink(m),
                if m.light { 0.04 } else { 0.08 },
            );
            t += 20.;
        }
        let bounds = rect(X - 4., t + 36., self.w - X, h + 30.);
        // 小歌单行的按钮内边距与推荐封面的文字区高度不同，按各自的内容底线留白。
        let next = bounds.bottom
            + match row {
                Row::Mine => 23.,
                Row::Recommended => 20.,
                _ => 16.,
            };
        if next <= 0. || t >= self.h {
            return Ok(next);
        }
        let title = row.title(m);
        let width = title.chars().count() as f32 * 22.;
        let header = rect(X, t, width + 54., 28.);
        let page = if row == Row::Mine {
            Page::Collection
        } else {
            Page::Browse(row)
        };
        let action = Action::Do(Cmd::Go(page));
        let (_, hover, _) = m.effect(Kind::Button, action, header);
        let c = ink(m);
        let (sc, sa) = crate::view::sub_ink(m);
        self.p
            .text(title, rect(X, t, width + 4., 28.), 22., Bold, c, 1.)?;
        self.p.text(
            "\u{e76c}",
            rect(X + width + 4. + 3. * hover, t + 1., 12., 28.),
            12.5,
            Icon,
            sc,
            (sa * 0.80 + hover * 0.20).min(1.),
        )?;
        if row != Row::Featured {
            self.p.text(
                &items.len().to_string(),
                rect(X + width + 22., t + 1., 55., 28.),
                12.5,
                Text,
                sc,
                sa,
            )?;
        }
        m.register(header, action);
        m.register(bounds, Action::Do(Cmd::Block));
        let motion = &mut m.shell.carousels.rows[row as usize];
        let offset = motion.arrange(bounds, 8. + items.len() as f32 * step + 96.);
        let edges = optics::edges(offset, motion.max);
        let first = ((offset - 16.) / step).floor().max(0.) as usize;
        let end = items
            .len()
            .min(((bounds.right - bounds.left + offset) / step).ceil() as usize + 1);
        if hstrip_cache::try_draw_hscroll(
            self, m, row, bounds, edges, offset, &items, first, end, w, h, step,
        )? {
            return Ok(next);
        }
        let strip_key = strip_cache_key(
            m,
            row,
            bounds,
            edges,
            offset,
            &items,
            first,
            end,
            self.gpu.dpi(),
            self.p.albums.loaded_revision(),
        );
        let row_key = row_cache::row_cache_key(
            m,
            row,
            bounds,
            edges,
            offset,
            &items,
            first,
            end,
            self.gpu.dpi(),
            self.p.albums.loaded_revision(),
        );
        let strip_hit = strip_key.is_some_and(|k| self.p.carousel_optics.has_strip(k));
        let defer_blur = edges.1 && self.p.albums.should_defer_carousel_blur(strip_hit);
        let fast_motion =
            defer_blur || m.shell.carousels.row_moving(row) || m.scroll != m.target;
        row_cache::draw_row(
            &self.p,
            &self.gpu,
            m,
            bounds,
            edges,
            row_key,
            strip_key,
            fast_motion,
            |m| {
            for (n, &item) in items.iter().enumerate().take(end).skip(first) {
                let inset = if row == Row::Mine { 10. } else { 4. };
                let x = X + inset + n as f32 * step - offset;
                let start = m.hotspots.len();
                self.shelf_card(m, row, item, rect(x, bounds.top + 8., w, h))?;
                for (r, _) in &mut m.hotspots[start..] {
                    r.left = r.left.max(bounds.left);
                    r.right = r.right.min(bounds.right);
                }
            }
            Ok(())
        })?;
        Ok(next)
    }

    pub(in crate::pages) fn browse(&mut self, m: &mut Model, t: f32, row: Row) -> Result<f32> {
        if row == Row::Mine {
            return self.collection_playlists(m, t);
        }
        let w_area = (self.w - X - 36.).max(220.);
        let items = row.items(m);
        if items.is_empty() {
            return self.collection_empty_card(m, t, w_area);
        }
        let (w, h, gap, row_gap) = match row {
            Row::Featured => (226., 266., 16., 20.),
            _ => (172., 236., 18., 22.),
        };
        let cols = ((w_area + gap) / (w + gap)).floor().max(1.) as usize;
        let step = h + row_gap;
        let start = ((-t / step).floor().max(0.) as usize) * cols;
        let end = (((self.h - t) / step).ceil().max(0.) as usize) * cols;
        for (n, &item) in items.iter().enumerate().take(end).skip(start) {
            let x = X + (n % cols) as f32 * (w + gap);
            self.browse_card(m, row, item, rect(x, t + (n / cols) as f32 * step, w, h))?;
        }
        let bottom = t + items.len().div_ceil(cols) as f32 * step;
        if row == Row::Detail && m.online.has_album_cursor() {
            return self.detail_pagination_footer(m, bottom, w_area);
        }
        let summary = format!("已展示全部 {} 项", items.len());
        self.collection_footer(m, bottom, w_area, &summary)
    }
}
