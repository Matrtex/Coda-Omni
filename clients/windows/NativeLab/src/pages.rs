// 根据本机与插件返回的实际数据绘制页面，只提交视口内的行与封面请求。
use crate::{
    glass::Variant,
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    view::{ink, time, Scene},
    widgets::*,
};
use windows::core::Result;
pub(crate) mod badges;
pub(crate) mod carousel;
use carousel::Row;
mod discover;
mod home;
pub(crate) mod hub;
mod library;
mod search;
pub(crate) use search::HitRevision;
mod search_sections;
pub(crate) mod index;
mod settings;
mod settings_extra;
mod sources;
pub(crate) use sources::is_immersive_detail_page;
pub(crate) mod spinner;
const X: f32 = 276.;
impl Model {
    fn title(&self) -> &str {
        match self.page {
            Page::Home => self
                .online
                .plugins
                .iter()
                .find(|p| p.id == self.online.selected && p.enabled)
                .map_or("主页", |p| p.name.as_str()),
            Page::Discover => "新发现",
            Page::Wall => "专辑墙",
            Page::Library => "本地音乐",
            Page::Search => "搜索",
            Page::Flow => "封面流",
            Page::History => "最近播放",
            Page::Report => "近 30 天听歌报告",
            Page::Settings => "设置",
            Page::Favorites => "我喜欢的音乐",
            Page::Sources => "音乐平台",
            Page::Collection => "我的歌单",
            Page::Browse(row) => row.title(self),
            Page::Playlist(p) => self.media.playlists.get(p).map_or("歌单", |p| &p.name),
            Page::Remote => &self.shell.heading,
            Page::Artist(i) => self.media.tracks.get(i).map_or("歌手", |t| &t.artist),
            Page::Album(i) => self.media.tracks.get(i).map_or("专辑", |t| &t.album),
        }
    }
    fn populate(&mut self) {
        let fixture = self.demo();
        let len = self.count();
        if self.page == Page::Favorites {
            let fp = crate::media::FavoritesCacheKey {
                len: self.media.favorites.len(),
                first: self.media.favorites.first().copied(),
                last: self.media.favorites.last().copied(),
                revision: self.media.revision,
                favorites_revision: self.media.favorites_revision,
                sort: self.shell.prefs.favorites_sort,
                streams: self.shell.streams.len(),
                plugins: self.online.plugins.len(),
            };
            if self.shell.favorites_cache == Some(fp)
                && self.shell.selection.len() == self.media.favorites.len()
            {
                return;
            }
            let server_sorted = self.online.likes.server_sorted
                && self.online.likes.sort == self.shell.prefs.favorites_sort;
            let paging_active = self.online.likes.pending > 0
                || self.online.has_pending_likes_pages()
                || self.online.has_more_likes();
            // 兼容旧版未排序 Bridge：点击播放触发 extend_queue 期间冻结可见行顺序，分页完成后统一落位。
            if !server_sorted
                && self.online.likes.extend_queue
                && paging_active
                && self.shell.favorites_cache.is_some()
            {
                return;
            }
            self.shell.favorites_cache = Some(fp);
            if server_sorted {
                // Bridge 已在全平台内存排好全局顺序，逐页只追加新曲目，绝不打乱/逆序可见行。
                if self.media.cloud_likes.len() == self.media.favorites.len() {
                    self.shell.selection = self.media.favorites.clone();
                } else {
                    let mut seen: std::collections::HashSet<usize> =
                        std::collections::HashSet::with_capacity(self.media.favorites.len());
                    let mut next = Vec::with_capacity(self.media.favorites.len());
                    for &id in &self.media.favorites {
                        if !self.media.cloud_likes.contains(&id) && seen.insert(id) {
                            next.push(id);
                        }
                    }
                    for &id in &self.media.favorites {
                        if self.media.cloud_likes.contains(&id) && seen.insert(id) {
                            next.push(id);
                        }
                    }
                    self.shell.selection = next;
                }
            } else {
                self.shell.selection = self.media.sorted_favorites(
                    self.shell.prefs.favorites_sort,
                    &self.shell.streams,
                    &self.online.plugins,
                );
            }
            return;
        }
        let key = (self.page, self.media.revision, len);
        if matches!(self.page, Page::Library | Page::Album(_) | Page::Artist(_))
            && self.shell.cached == Some(key)
        {
            return;
        }
        self.shell.cached = Some(key);
        let ids = &mut self.shell.selection;
        ids.clear();
        let media = &self.media;
        match self.page {
            Page::Library => ids.extend(
                media
                    .tracks
                    .iter()
                    .enumerate()
                    .filter_map(|(i, t)| (!t.path.as_os_str().is_empty()).then_some(i))
                    .rev(),
            ),
            Page::Home | Page::Discover => ids.extend(
                (0..media.tracks.len())
                    .rev()
                    .filter(|&i| !media.tracks[i].path.as_os_str().is_empty())
                    .take(16),
            ),
            Page::History => ids.extend(&media.history),
            Page::Report => ids.extend(media.records.iter().map(|r| r.track)),
            Page::Browse(Row::Featured | Row::Albums) => ids.extend(
                (0..media.tracks.len())
                    .rev()
                    .filter(|&i| !media.tracks[i].path.as_os_str().is_empty())
                    .take(16),
            ),
            Page::Playlist(i) => {
                if let Some(p) = media.playlists.get(i) {
                    ids.extend(&p.tracks);
                }
            }
            Page::Album(i) | Page::Artist(i) => {
                if let Some(track) = media.tracks.get(i) {
                    ids.extend(media.tracks.iter().enumerate().filter_map(|(n, t)| {
                        let matches = if self.page == Page::Artist(i) {
                            t.artist == track.artist
                        } else {
                            t.album == track.album
                        };
                        (matches
                            && (!t.path.as_os_str().is_empty()
                                || self.shell.streams.contains_key(&n)))
                        .then_some(n)
                    }));
                }
            }
            _ => {}
        }
        if fixture && matches!(self.page, Page::Library | Page::Home | Page::Discover) {
            ids.extend(0..len);
        }
    }
}
impl Scene {
    pub fn page(&mut self, m: &mut Model) -> Result<()> {
        if m.page == Page::Search {
            return self.search_hub(m);
        }
        m.populate();
        let w = self.w - X - 36.;
        let c = ink(m);
        let y = 40. - m.scroll;
        let kind = m.shell.detail.as_ref().map(|item| item.kind.as_str());
        let base = m.hotspots.len();
        let special = match m.page {
            Page::Sources => Some(self.source_page(m, y)?),
            Page::Settings => Some(self.settings(m, y)?),
            Page::Discover => Some(self.discover_page(m, y)?),
            Page::Remote if matches!(kind, Some("artist" | "album")) => {
                Some(self.record_detail(m, y)?)
            }
            Page::Favorites | Page::Playlist(_) => Some(self.library_page(m, y)?),
            Page::Artist(_) => Some(self.local_detail_page(m, y, true)?),
            Page::Album(_) => Some(self.local_detail_page(m, y, false)?),
            Page::Remote if matches!(kind, Some("playlist" | "liked")) => {
                Some(self.library_page(m, y)?)
            }
            _ => None,
        };
        if let Some(end) = special {
            if matches!(m.page, Page::Sources | Page::Settings) {
                let index = &mut m.shell.index;
                index.viewport = self.h;
                index.columns = if w >= 510. { 3 } else { 2 };
                index.controls.clear();
                index.controls.extend_from_slice(&m.hotspots[base..]);
            }
            m.shell.content_h = end + m.scroll;
            return Ok(());
        }
        let p = &self.p;
        let detail = matches!(
            m.page,
            Page::Artist(_)
                | Page::Album(_)
                | Page::Playlist(_)
                | Page::Remote
                | Page::Library
                | Page::History
                | Page::Collection
                | Page::Browse(_)
        );
        let top = if detail && !m.shell.back.is_empty() {
            34.
        } else {
            0.
        };
        if top > 0. {
            icon(p, m, rect(X - 5., y + 8., 32., 32.), "\u{e72b}", Cmd::Back)?;
        }
        p.text(
            m.title(),
            rect(X + top, y, w - 240., 46.),
            34.,
            Bold,
            c,
            0.95,
        )?;
        let selected;
        let sub = match m.page {
            Page::Home if !m.online.selected.is_empty() => {
                selected = format!("正在浏览 {} 音源", m.title());
                &selected
            }
            Page::Home => "全平台声源聚合推荐",
            Page::Discover => "热门唱片、歌单和新歌",
            Page::Search => "搜索歌曲、歌手和专辑",
            Page::Settings => "个性化外观、平台音质、网络代理分流与在线更新",
            Page::Flow | Page::Wall => "导入本地音乐后即可浏览",
            Page::Report => "本机听歌记录",
            _ => "",
        };
        if matches!(m.page, Page::Collection | Page::Browse(_)) {
            let row = if let Page::Browse(row) = m.page {
                row
            } else {
                Row::Mine
            };
            p.text(
                &format!("共 {} 项", row.items(m).len()),
                rect(X, y + 46., w, 22.),
                12.,
                Text,
                c,
                0.52,
            )?;
        } else if sub.is_empty() {
            p.text(
                &format!(
                    "{} 首",
                    if m.page == Page::Remote {
                        m.online.songs.len()
                    } else {
                        m.shell.selection.len()
                    }
                ),
                rect(X, y + 46., w, 22.),
                12.,
                Text,
                c,
                0.52,
            )?;
        } else {
            p.text(
                sub,
                rect(X + 1., y + 46., w - 96., 22.),
                if m.page == Page::Settings { 13. } else { 12. },
                Text,
                c,
                if m.page == Page::Settings {
                    0.62
                } else if m.light {
                    0.40
                } else {
                    0.36
                },
            )?;
        }
        p.fill(
            rect(X, y + 80., w, 0.8),
            0.,
            c,
            if m.light { 0.04 } else { 0.08 },
        );
        let mut t = y + 102.;
        match m.page {
            Page::Home => {
                if y + 66. > 0. {
                    self.home_controls(m, y)?;
                }
                t = self.carousel(m, t, Row::Mine)?;
                t = self.carousel(m, t, Row::Recommended)?;
                t = self.carousel(m, t, Row::Featured)?;
                if !m.online.recommend.is_empty() {
                    t = self.track_recommendations(m, t, true)?;
                } else if !m.shell.selection.is_empty() {
                    t = self.track_recommendations(m, t, false)?;
                }
                t = self.carousel(m, t, Row::Albums)?;
                if m.shell.selection.is_empty()
                    && m.online.recommend.is_empty()
                    && m.online.shelves.is_empty()
                {
                    t = self.welcome(m, t)?;
                }
            }
            Page::Search => {}
            Page::Remote => {
                t = self.remote_detail(m, t)?;
            }
            Page::Sources | Page::Settings => unreachable!(),
            Page::Report => {
                label(
                    p,
                    m,
                    rect(X + w - 104., y + 20., 104., 32.),
                    "最近播放",
                    Cmd::Go(Page::History),
                )?;
                t = self.report(m, t)?;
                t = self.report_records(m, t)?;
            }
            Page::Collection => {
                t = self.browse(m, t, Row::Mine)?;
            }
            Page::Browse(row) => t = self.browse(m, t, row)?,
            Page::Flow | Page::Wall => {
                t = self.welcome(m, t)?;
            }
            _ => {
                match m.page {
                    Page::Library => {
                        label(
                            p,
                            m,
                            rect(X + w - 213., y + 32., 100., 32.),
                            "导入文件",
                            Cmd::Files,
                        )?;
                        label(
                            p,
                            m,
                            rect(X + w - 107., y + 32., 107., 32.),
                            "导入文件夹",
                            Cmd::Folder,
                        )?;
                    }
                    Page::History => label(
                        p,
                        m,
                        rect(X + w - 95., y + 32., 95., 32.),
                        "清空历史",
                        Cmd::ClearHistory,
                    )?,
                    _ => {}
                }
                t = self.songs(m, t, "歌曲")?;
            }
        }
        m.shell.content_h = t + m.scroll;
        Ok(())
    }
    fn songs(&self, m: &mut Model, t: f32, title: &str) -> Result<f32> {
        let p = &self.p;
        let w = self.w - X - 36.;
        let c = ink(m);
        p.text(title, rect(X, t, 260., 32.), 20., Bold, c, 0.95)?;
        if m.shell.selection.is_empty() {
            if m.shell.busy {
                p.loading_compact(m, rect(X, t + 48., w, 36.), "正在加载…", true, 1.)?;
            } else {
                p.text("暂无歌曲", rect(X, t + 55., w, 46.), 15., Center, c, 0.52)?;
            }
            return Ok(t + 111.);
        }
        label(
            p,
            m,
            rect(X + w - 98., t, 98., 32.),
            "播放全部",
            Cmd::PlayAll,
        )?;
        let row = if m.shell.prefs.compact { 46. } else { 64. };
        let start = t + 44.;
        let count = m.shell.selection.len();
        for n in ((-start / row).floor().max(0.) as usize)
            ..count.min(((self.h - start) / row).ceil().max(0.) as usize)
        {
            let i = m.shell.selection[n];
            let y = start + n as f32 * row;
            let r = rect(X - 7., y, w + 14., row - 1.);
            let (face, hover, _) =
                m.effect(crate::interactions::Kind::Row, Action::Do(Cmd::Play(i)), r);
            let y = y - 1.2 * hover;
            p.fill(
                face,
                11.,
                c,
                (0.06 * hover).max(if i == m.index() { 0.028 } else { 0. }),
            );
            m.register(r, Action::Do(Cmd::Play(i)));
            let d = row - 16.;
            p.image(i, rect(X + 1., y + 8., d, d), 8., false, 1.)?;
            let (title, artist) = m.info(i);
            p.text(
                title,
                rect(X + d + 13., y + row / 2. - 20., w * 0.44, 21.),
                13.5,
                Bold,
                c,
                0.95,
            )?;
            p.text(
                artist,
                rect(X + d + 13., y + row / 2. + 1., w * 0.44, 19.),
                11.5,
                Text,
                c,
                0.62,
            )?;
            if let Some(track) = m.media.tracks.get(i) {
                p.text(
                    &track.album,
                    rect(X + w * 0.56, y, w * 0.19, row),
                    12.,
                    Text,
                    c,
                    0.61,
                )?;
                p.text(
                    &time(track.duration as f32),
                    rect(X + w - 94., y, 48., row),
                    12.,
                    Text,
                    c,
                    0.59,
                )?;
            }
            let liked = m.favorite_checked(i);
            crate::view::button(
                p,
                m,
                Action::Do(Cmd::Favorite(i)),
                rect(X + w - 142., y + (row - 30.) / 2., 30., 30.),
                if liked { "\u{eb52}" } else { "\u{eb51}" },
                if liked { 0xfa2d48 } else { c },
                14.,
            )?;
            icon(
                p,
                m,
                rect(X + w - 34., y + (row - 30.) / 2., 32., 30.),
                "\u{e712}",
                Cmd::Pop(Panel::Track(i)),
            )?;
            p.fill(
                rect(X + d + 14., y + row - 0.6, w - d - 14., 0.6),
                0.,
                c,
                0.07,
            );
        }
        Ok(start + row * count as f32)
    }
}
