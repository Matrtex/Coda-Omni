// 渲染个人歌单小卡、集合大卡、推荐封面和带渐变标题的精选卡，统一悬浮播控钮与回退封面。
use super::{
    play_button::{is_item_playing, play_action},
    shelves::Item,
    *,
};
use crate::{
    interactions::Kind,
    pages::badges::{estimate_text_width, resolve_badge, should_show_badge},
};

fn platform<'a>(m: &'a Model, id: &'a str) -> &'a str {
    m.online
        .plugins
        .iter()
        .find(|p| p.id == id)
        .map_or(id, |p| &p.name)
}

fn plays(v: u64) -> String {
    match v {
        100_000_000.. => format!("{:.1}亿", v as f64 / 1e8),
        10_000.. => format!("{:.1}万", v as f64 / 1e4),
        1_000.. => format!("{:.1}K", v as f64 / 1e3),
        _ => v.to_string(),
    }
}

fn song_subtitle(artist: &str, album: &str) -> String {
    let artist = artist.trim();
    let album = album.trim();
    if album.is_empty() || album == artist {
        artist.to_owned()
    } else if artist.is_empty() {
        album.to_owned()
    } else {
        format!("{artist} · {album}")
    }
}

fn shelf_badge_text(s: &crate::online::Shelf) -> Option<(String, bool)> {
    if s.personalized && s.id.to_ascii_lowercase().ends_with("-daily-recommend") {
        return Some(("每日专属".to_owned(), false));
    }
    s.play_count.filter(|&v| v > 0).map(|v| (plays(v), true))
}

/// 生成与滚动坐标解耦的稳定跑马灯目标标识，防止纵向/横向滚动重置计时。
fn item_marquee_seed(row: Row, item: Item, m: &Model) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (row as u8).hash(&mut h);
    match item {
        Item::LocalList(i) => (1u8, i).hash(&mut h),
        Item::Local(i) => (2u8, i).hash(&mut h),
        Item::Remote(i) => {
            if let Some(s) = m.online.recommend.get(i) {
                (3u8, &s.source, &s.id).hash(&mut h);
            } else {
                (3u8, i).hash(&mut h);
            }
        }
        Item::Shelf(i, result) => {
            let list = if result {
                &m.online.results
            } else {
                &m.online.shelves
            };
            if let Some(s) = list.get(i) {
                (4u8, result, &s.source, &s.id, &s.kind).hash(&mut h);
            } else {
                (4u8, result, i).hash(&mut h);
            }
        }
        Item::Discovery(i) => {
            if let Some(s) = m.online.discovery.get(i) {
                (5u8, &s.source, &s.id).hash(&mut h);
            } else {
                (5u8, i).hash(&mut h);
            }
        }
    }
    h.finish()
}

impl Scene {
    fn draw_cover(
        &self,
        m: &mut Model,
        path: Option<usize>,
        cover: &str,
        image: Rect,
        radius: f32,
        fallback_icon_size: f32,
    ) -> Result<()> {
        if let Some(id) = path {
            if image.top < self.h * 0.65 {
                self.p.queue_cover_priority(m, id);
            } else {
                self.p.queue_cover(m, id);
            }
            self.p.image(id, image, radius, false, 1.)
        } else if !cover.is_empty() {
            self.remote_image(m, cover, image, radius)
        } else {
            let plate = if m.light { 0x000000 } else { 0xffffff };
            let alpha = if m.light { 9. / 255. } else { 18. / 255. };
            self.p.fill(image, radius, plate, alpha);
            self.p.text(
                "\u{e8d6}",
                image,
                fallback_icon_size,
                Icon,
                ink(m),
                if m.light { 0.42 } else { 0.46 },
            )
        }
    }

    fn draw_play_count_badge(&self, image: Rect, label: &str, with_triangle: bool) -> Result<()> {
        let text_w = estimate_text_width(label, 10.);
        let width = if with_triangle {
            21. + text_w
        } else {
            14. + text_w
        };
        let pill = rect(image.right - 8. - width, image.top + 8., width, 18.);
        self.p.fill(pill, 9., 0x0b0d14, 110. / 255.);
        if with_triangle {
            self.p.text(
                "\u{e768}",
                rect(pill.left + 5.5, pill.top, 9., 18.),
                7.,
                Icon,
                0xffffff,
                0.94,
            )?;
            self.p.text(
                label,
                rect(pill.left + 15.5, pill.top, (width - 18.).max(1.), 18.),
                10.,
                Bold,
                0xffffff,
                0.96,
            )
        } else {
            self.p.text(label, pill, 10., CenterBold, 0xffffff, 0.96)
        }
    }

    /// 集合页「我的歌单」大屏 172×172 歌单卡片，带回退音符与悬浮/播放态液态玻璃播控钮。
    pub(super) fn large_playlist_card(&self, m: &mut Model, item: Item, r: Rect) -> Result<()> {
        let c = ink(m);
        let side = r.right - r.left;
        let mut path = None;
        let mut cover = String::new();
        let mut custom_cover = None;
        let mut badge = None;
        let (title, sub, action) = match item {
            Item::LocalList(i) => {
                let list = &m.media.playlists[i];
                custom_cover = list.cover_image.clone();
                path = list.tracks.first().copied();
                (
                    list.name.clone(),
                    format!("{} 首歌曲", list.tracks.len()),
                    Action::Do(Cmd::Go(Page::Playlist(i))),
                )
            }
            Item::Shelf(i, result) => {
                let s = if result {
                    &m.online.results[i]
                } else {
                    &m.online.shelves[i]
                };
                cover.clone_from(&s.cover);
                badge = shelf_badge_text(s);
                let sub = if let Some(n) = s.track_count.filter(|&v| v > 0) {
                    format!("{n} 首歌曲")
                } else if !s.artist.is_empty() {
                    s.artist.clone()
                } else {
                    platform(m, &s.source).to_owned()
                };
                (s.name.clone(), sub, Action::Do(Cmd::Shelf(i, result)))
            }
            _ => return self.shelf_card(m, Row::Recommended, item, r),
        };
        let face = rect(r.left, r.top, side, side);
        let (raised, hover, _) = m.effect(Kind::Album, action, face);
        m.register(r, action);
        if let Some(ref cov) = custom_cover {
            if !self.p.draw_cover_image(cov, raised, 14., 1.)? {
                self.draw_cover(m, path, &cover, raised, 14., 32.)?;
            }
        } else {
            self.draw_cover(m, path, &cover, raised, 14., 32.)?;
        }
        if let Some((text, with_triangle)) = badge {
            self.draw_play_count_badge(raised, &text, with_triangle)?;
        }
        let playing = is_item_playing(m, item);
        let play = play_action(m, item, action, playing);
        let btn_opacity = if playing || super::play_button::loading(m, play) {
            1.
        } else {
            hover
        };
        if btn_opacity > 0.01 {
            let btn = rect(raised.right - 43., raised.bottom - 43., 34., 34.);
            self.card_play_button(m, btn, play, btn_opacity, playing)?;
        }
        let title_hovered = inside(r, m.cursor.0, m.cursor.1);
        let marquee_seed = item_marquee_seed(Row::Recommended, item, m) ^ 0x4c50_0001;
        let (sc, sa) = crate::view::sub_ink(m);
        self.hover_marquee(
            m,
            marquee_seed,
            title_hovered,
            &title,
            rect(r.left + 1., face.bottom + 8., side - 2., 36.),
            14.,
            CardTitle,
            c,
            1.,
        )?;
        self.p.text(
            &sub,
            rect(r.left + 1., face.bottom + 45., side - 2., 18.),
            12.,
            Text,
            sc,
            sa,
        )?;
        Ok(())
    }

    /// 集合页「热门唱片与发现 / 推荐歌单 / 歌手与专辑」全量卡片，兼容歌手圆形肖像与聚合来源角标。
    pub(super) fn browse_card(&self, m: &mut Model, row: Row, item: Item, r: Rect) -> Result<()> {
        if row == Row::Recommended {
            return self.large_playlist_card(m, item, r);
        }
        if let Item::Shelf(i, result) = item {
            let s = if result {
                &m.online.results[i]
            } else {
                &m.online.shelves[i]
            };
            if s.kind == "artist" {
                let c = ink(m);
                let side = r.right - r.left;
                let portrait_size = 118_f32.min(side - 8.);
                let px = r.left + (side - portrait_size) * 0.5;
                let action = Action::Do(Cmd::Shelf(i, result));
                let name = s.name.clone();
                let cover = s.cover.clone();
                let source = s.source.clone();
                let show = should_show_badge(&m.online.selected);
                let badge = show.then(|| resolve_badge(&source, &m.online.plugins));
                let (raised, _, _) = m.effect(
                    Kind::Album,
                    action,
                    rect(px, r.top + 4., portrait_size, portrait_size),
                );
                m.register(r, action);
                self.artist_portrait(m, raised, &name, &cover, badge.as_ref())?;
                self.p.text(
                    &name,
                    rect(r.left + 4., r.top + portrait_size + 14., side - 8., 20.),
                    13.,
                    CenterBold,
                    c,
                    0.95,
                )?;
                let tag = badge
                    .as_ref()
                    .map_or_else(|| platform(m, &source).to_owned(), |b| b.label.clone());
                self.p.text(
                    &tag,
                    rect(r.left + 4., r.top + portrait_size + 35., side - 8., 17.),
                    11.,
                    Center,
                    c,
                    0.46,
                )?;
                return Ok(());
            }
        }
        self.render_card(m, row, item, r, true)
    }

    pub(super) fn shelf_card(&self, m: &mut Model, row: Row, item: Item, r: Rect) -> Result<()> {
        self.render_card(m, row, item, r, false)
    }

    fn render_card(
        &self,
        m: &mut Model,
        row: Row,
        item: Item,
        r: Rect,
        browse_mode: bool,
    ) -> Result<()> {
        let c = ink(m);
        let hero = row == Row::Featured;
        let mine = row == Row::Mine;
        let side = r.right - r.left;
        let mut artist = None;
        let mut badge = None;
        let mut path = None;
        let mut cover = String::new();
        let mut custom_cover = None;
        let mut source_id = String::new();
        let (title, sub, source, action) = match item {
            Item::LocalList(i) => {
                let list = &m.media.playlists[i];
                custom_cover = list.cover_image.clone();
                path = list.tracks.first().copied();
                (
                    list.name.clone(),
                    format!("本地歌单 · {} 首", list.tracks.len()),
                    String::new(),
                    Action::Do(Cmd::Go(Page::Playlist(i))),
                )
            }
            Item::Discovery(i) => {
                let s = &m.online.discovery[i];
                cover.clone_from(&s.cover);
                source_id.clone_from(&s.source);
                (
                    s.name.clone(),
                    s.artist.clone(),
                    platform(m, &s.source).to_owned(),
                    Action::Do(Cmd::DiscoveryAlbum(i)),
                )
            }
            Item::Shelf(i, result) => {
                let s = if result {
                    &m.online.results[i]
                } else {
                    &m.online.shelves[i]
                };
                cover.clone_from(&s.cover);
                source_id.clone_from(&s.source);
                let platform = platform(m, &s.source).to_owned();
                let subtitle = if mine {
                    let group = if s.group.trim().is_empty() {
                        "创建的歌单"
                    } else {
                        s.group.trim()
                    };
                    if let Some(n) = s.track_count.filter(|&v| v > 0) {
                        format!("{platform} · {group} · {n} 首")
                    } else {
                        format!("{platform} · {group}")
                    }
                } else if !s.artist.is_empty() {
                    s.artist.clone()
                } else if let Some(n) = s.track_count.filter(|&v| v > 0) {
                    format!("{n} 首歌曲")
                } else {
                    platform.clone()
                };
                badge = shelf_badge_text(s);
                if s.artist_shelf().is_some() {
                    artist = Some(Cmd::ShelfArtist(i, result));
                }
                (
                    s.name.clone(),
                    subtitle,
                    platform,
                    Action::Do(Cmd::Shelf(i, result)),
                )
            }
            Item::Local(i) => {
                path = Some(i);
                let (name, by) = m.info(i);
                let sub = if hero {
                    m.media
                        .tracks
                        .get(i)
                        .map_or_else(|| by.to_owned(), |t| song_subtitle(&t.artist, &t.album))
                } else {
                    by.to_owned()
                };
                let action = if m.demo() {
                    Action::Select(i)
                } else if hero {
                    Action::Do(Cmd::Play(i))
                } else {
                    Action::Do(Cmd::Go(Page::Album(i)))
                };
                (name.to_owned(), sub, "本地音乐".to_string(), action)
            }
            Item::Remote(i) => {
                let s = &m.online.recommend[i];
                cover.clone_from(&s.cover);
                source_id.clone_from(&s.source);
                let album = !hero && s.album_shelf().is_some();
                let title = if album {
                    s.album.clone()
                } else {
                    s.title.clone()
                };
                let sub = if hero {
                    song_subtitle(&s.artist, &s.album)
                } else {
                    s.artist.clone()
                };
                let cmd = if album {
                    Cmd::SongDetail(i, true, false)
                } else {
                    Cmd::Remote(i, true)
                };
                (
                    title,
                    sub,
                    platform(m, &s.source).to_owned(),
                    Action::Do(cmd),
                )
            }
        };
        let face = if mine {
            r
        } else if hero {
            Rect {
                top: r.top + 22.,
                ..r
            }
        } else {
            Rect {
                bottom: r.top + side,
                ..r
            }
        };
        let kind = if mine {
            Kind::Row
        } else if hero {
            Kind::Card
        } else {
            Kind::Album
        };
        let (raised, hover, _) = m.effect(kind, action, face);
        m.register(r, action);
        let image = if mine {
            self.p.water(raised, 14., m.light, 0.7)?;
            self.p.fill(
                raised,
                14.,
                if m.light { 0x000000 } else { 0xffffff },
                if m.light { 9. / 255. } else { 18. / 255. } * hover,
            );
            rect(raised.left + 10., raised.top + 11., 46., 46.)
        } else {
            if hero {
                optics::hero_shadow(&self.p, raised, m.light);
            }
            raised
        };
        let radius = if mine {
            9.
        } else if hero {
            15.
        } else {
            14.
        };
        if let Some(ref cov) = custom_cover {
            if !self.p.draw_cover_image(cov, image, radius, 1.)? {
                self.draw_cover(m, path, &cover, image, radius, if mine { 18. } else { 30. })?;
            }
        } else {
            self.draw_cover(m, path, &cover, image, radius, if mine { 18. } else { 30. })?;
        }
        if mine {
            let text_w = (raised.right - image.right - 20.).max(40.);
            let card_hovered = inside(r, m.cursor.0, m.cursor.1);
            let marquee_seed = item_marquee_seed(row, item, m) ^ 0x4d49_0002;
            let (sc, sa) = crate::view::sub_ink(m);
            self.hover_marquee(
                m,
                marquee_seed,
                card_hovered,
                &title,
                rect(image.right + 11., image.top + 1., text_w, 24.),
                13.5,
                Semi,
                c,
                1.,
            )?;
            self.p.text(
                &sub,
                rect(image.right + 11., image.top + 24., text_w, 18.),
                11.5,
                Text,
                sc,
                sa,
            )?;
        } else if hero {
            self.p.text(
                &format!("{source} · 精选"),
                rect(r.left + 2., r.top, side - 4., 16.),
                11.5,
                Text,
                c,
                0.78,
            )?;
            optics::shade(&self.p, image)?;
            optics::hero_rim(&self.p, image, hover)?;
            let card_hovered = inside(r, m.cursor.0, m.cursor.1);
            let marquee_seed = item_marquee_seed(row, item, m) ^ 0x4645_0003;
            self.hover_marquee(
                m,
                marquee_seed,
                card_hovered,
                &title,
                rect(image.left + 14., image.bottom - 54., 155., 22.),
                15.,
                Bold,
                0xffffff,
                1.,
            )?;
            self.p.text(
                &sub,
                rect(image.left + 14., image.bottom - 32., 155., 18.),
                11.5,
                Text,
                0xffffff,
                0.77,
            )?;
            let playing = is_item_playing(m, item);
            let play = play_action(m, item, action, playing);
            let btn = rect(image.right - 46., image.bottom - 47., 34., 34.);
            self.card_play_button(m, btn, play, 1., playing)?;
        } else {
            if let Some((text, with_triangle)) = badge {
                self.draw_play_count_badge(image, &text, with_triangle)?;
            }
            let playing = is_item_playing(m, item);
            let play = play_action(m, item, action, playing);
            let btn_opacity = if playing || super::play_button::loading(m, play) {
                1.
            } else {
                hover
            };
            let show_source_badge = browse_mode
                && matches!(row, Row::Albums | Row::Detail)
                && should_show_badge(&m.online.selected)
                && !source_id.is_empty()
                && btn_opacity <= 0.08;
            if show_source_badge {
                let src_badge = resolve_badge(&source_id, &m.online.plugins);
                self.album_overlay_badge(m, image, &src_badge)?;
            }
            if btn_opacity > 0.01 {
                let btn = rect(image.right - 43., image.bottom - 43., 34., 34.);
                self.card_play_button(m, btn, play, btn_opacity, playing)?;
            }
            let card_hovered = inside(r, m.cursor.0, m.cursor.1);
            let marquee_seed = item_marquee_seed(row, item, m) ^ 0x4341_0004;
            let (sc, sa) = crate::view::sub_ink(m);
            self.hover_marquee(
                m,
                marquee_seed,
                card_hovered,
                &title,
                rect(r.left + 1., face.bottom + 8., side - 2., 34.),
                14.,
                CardTitle,
                c,
                1.,
            )?;
            let by = rect(r.left + 1., face.bottom + 43., side - 2., 19.);
            self.p.text(&sub, by, 12., Text, sc, sa)?;
            if let Some(cmd) = artist {
                m.register(by, Action::Do(cmd));
            }
        }
        Ok(())
    }
}
