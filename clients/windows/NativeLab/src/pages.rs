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
mod sources;
const X: f32 = 276.;
impl Model {
    fn title(&self) -> &str {
        match self.page {
            Page::Home => "主页",
            Page::Discover => "新发现",
            Page::Wall => "专辑墙",
            Page::Library => "本地音乐",
            Page::Search => "搜索",
            Page::Flow => "封面流",
            Page::History => "最近播放",
            Page::Report => "近 30 天听歌报告",
            Page::Settings => "设置与关于",
            Page::Favorites => "我喜欢的音乐",
            Page::Sources => "音乐平台与插件中心",
            Page::Collection => "我的歌单",
            Page::Playlist(p) => self.media.playlists.get(p).map_or("歌单", |p| &p.name),
            Page::Remote => &self.shell.heading,
            Page::Artist(i) => self.media.tracks.get(i).map_or("歌手", |t| &t.artist),
            Page::Album(i) => self.media.tracks.get(i).map_or("专辑", |t| &t.album),
        }
    }
    fn populate(&mut self) {
        let fixture = self.demo();
        let len = self.count();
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
            Page::Search => ids.extend(&self.shell.results),
            Page::Favorites => ids.extend(&media.favorites),
            Page::History => ids.extend(&media.history),
            Page::Report => ids.extend(media.records.iter().map(|r| r.track)),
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
        m.populate();
        let w = self.w - X - 36.;
        let c = ink(m);
        let y = 40. - m.scroll;
        let p = &self.p;
        let top = if !m.shell.back.is_empty() { 34. } else { 0. };
        if top > 0. {
            icon(p, m, rect(X - 5., y + 8., 32., 32.), "\u{e72b}", Cmd::Back)?;
        }
        p.text(
            m.title(),
            rect(X + top, y, w - 240., 46.),
            32.,
            Bold,
            c,
            0.95,
        )?;
        let sub = match m.page {
            Page::Home | Page::Discover => {
                if m.online.plugins.is_empty() {
                    "本地音乐资料库"
                } else {
                    "音乐声源聚合推荐"
                }
            }
            Page::Search => "搜索歌曲、歌手和专辑",
            Page::Sources => {
                if m.online.ready {
                    "插件运行于独立的本地沙盒"
                } else {
                    "本地桥接服务未就绪，仍可使用本地曲库"
                }
            }
            Page::Settings => "Coda-Omni  ·  Windows 原生测试版",
            Page::Flow | Page::Wall => "导入本地音乐后即可浏览",
            Page::Report => "本机听歌记录",
            _ => "",
        };
        if sub.is_empty() {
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
            p.text(sub, rect(X, y + 46., w, 22.), 12., Text, c, 0.52)?;
        }
        p.fill(
            rect(X, y + 80., w, 0.8),
            0.,
            c,
            if m.light { 0.04 } else { 0.08 },
        );
        let mut t = y + 102.;
        match m.page {
            Page::Home | Page::Discover => {
                if y + 68. > 0. {
                    self.material_button(
                        m,
                        rect(X + w - 167., y + 32., 122., 34.),
                        "音乐平台与插件",
                        Cmd::Go(Page::Sources),
                        Variant::Standalone,
                    )?;
                    icon(
                        &self.p,
                        m,
                        rect(X + w - 36., y + 32., 36., 34.),
                        "\u{e72c}",
                        Cmd::Refresh,
                    )?;
                }
                if !m.media.playlists.is_empty() && m.page == Page::Home {
                    t = self.playlists(m, t, true)?;
                }
                if !m.online.shelves.is_empty() {
                    t = self.shelves(m, t, false)?;
                }
                if !m.online.recommend.is_empty() {
                    t = self.remote_rows(m, t, true)?;
                }
                if !m.shell.selection.is_empty() {
                    t = self.cards(m, t)?;
                    t = self.songs(m, t, "为你挑选")?;
                } else if m.online.recommend.is_empty() && m.online.shelves.is_empty() {
                    t = self.welcome(m, t)?;
                }
            }
            Page::Search => {
                let q = if m.shell.query.is_empty() {
                    "搜索歌曲、歌手、专辑…".to_owned()
                } else {
                    m.shell.query.clone()
                };
                label(
                    p,
                    m,
                    rect(X, t, w - 100., 38.),
                    &q,
                    Cmd::Input(Edit::Search),
                )?;
                label(
                    p,
                    m,
                    rect(X + w - 90., t, 90., 38.),
                    "搜索",
                    Cmd::Input(Edit::Search),
                )?;
                t += 64.;
                if !m.mosaic.library_only && !m.online.results.is_empty() {
                    t = self.shelves(m, t, true)?;
                }
                if !m.mosaic.library_only && !m.online.songs.is_empty() && !m.shell.query.is_empty()
                {
                    t = self.remote_rows(m, t, false)?;
                }
                t = self.songs(m, t, "本地结果")?;
            }
            Page::Remote => {
                if !m.online.results.is_empty() {
                    t = self.shelves(m, t, true)?;
                }
                t = self.remote_rows(m, t, false)?;
                if m.online.can_prefetch() && t - self.h < 360. {
                    m.online.more();
                }
                if m.online.has_more {
                    label(p, m, rect(X, t, 128., 34.), "加载更多", Cmd::More)?;
                    t += 46.;
                }
            }
            Page::Sources => {
                t = self.source_page(m, t)?;
            }
            Page::Settings => {
                t = self.settings(m, t)?;
            }
            Page::Report => {
                t = self.report(m, t)?;
                t = self.songs(m, t, "最近播放记录")?;
            }
            Page::Collection => {
                t = self.playlists(m, t, false)?;
            }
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
                    Page::Playlist(i) => {
                        label(
                            p,
                            m,
                            rect(X + w - 184., y + 32., 90., 32.),
                            "重命名",
                            Cmd::Input(Edit::Rename(i)),
                        )?;
                        label(
                            p,
                            m,
                            rect(X + w - 86., y + 32., 86., 32.),
                            "删除歌单",
                            Cmd::Pop(Panel::Delete(i)),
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
    fn welcome(&mut self, m: &mut Model, t: f32) -> Result<f32> {
        let c = ink(m);
        let w = self.w - X - 36.;
        let cx = X + w / 2.;
        self.p.fill(
            rect(X, t, w, 195.),
            22.,
            if m.light { 0xf2f3f6 } else { 0x16161a },
            1.,
        );
        let busy = m.media.importing || m.shell.busy;
        let title = if m.media.importing {
            "正在导入本地音乐…"
        } else if busy {
            "正在加载首页推荐…"
        } else {
            "欢迎使用 Coda-Omni 纯净音乐播放器"
        };
        self.p.text(
            title,
            rect(cx - 171., t + 28., 390., 34.),
            20.,
            Bold,
            c,
            0.95,
        )?;
        self.p.text(
            if busy {
                "歌单和歌曲会陆续显示"
            } else {
                "将音乐文件或文件夹拖到窗口，或在插件中心添加音乐声源。"
            },
            rect(X + 12., t + 66., w - 24., 24.),
            13.,
            Center,
            c,
            0.62,
        )?;
        self.material_button(
            m,
            rect(cx - 158., t + 115., 155., 36.),
            "音乐平台与插件中心",
            Cmd::Go(Page::Sources),
            Variant::Standalone,
        )?;
        self.material_button(
            m,
            rect(cx + 7., t + 115., 151., 36.),
            "导入本地音乐",
            Cmd::Files,
            Variant::Standalone,
        )?;
        Ok(t + 221.)
    }
    fn playlists(&self, m: &mut Model, t: f32, short: bool) -> Result<f32> {
        let p = &self.p;
        let w = self.w - X - 36.;
        let cols = ((w + 12.) / 232.).floor().max(1.) as usize;
        let item = (w + 12.) / cols as f32;
        p.text(
            "我的歌单  ›",
            rect(X, t, 180., 28.),
            19.,
            Bold,
            ink(m),
            0.94,
        )?;
        m.register(rect(X, t, 126., 28.), Action::Do(Cmd::Go(Page::Collection)));
        label(
            p,
            m,
            rect(X + w - 104., t, 104., 30.),
            "新建歌单",
            Cmd::Input(Edit::Create),
        )?;
        let count = if short {
            m.media.playlists.len().min(cols)
        } else {
            m.media.playlists.len()
        };
        for i in 0..count {
            let y = t + 42. + (i / cols) as f32 * 83.;
            if y + 72. < 0. || y > self.h {
                continue;
            }
            let x = X + (i % cols) as f32 * item;
            let list = &m.media.playlists[i];
            let r = rect(x, y, item - 12., 68.);
            p.fill(
                r,
                15.,
                ink(m),
                if inside(r, m.cursor.0, m.cursor.1) {
                    0.08
                } else {
                    0.035
                },
            );
            if let Some(&id) = list.tracks.first() {
                p.queue_cover(m, id);
                p.image(id, rect(x + 11., y + 11., 46., 46.), 8., false, 1.)?;
            }
            p.text(
                &list.name,
                rect(x + 68., y + 11., item - 90., 25.),
                13.,
                Bold,
                ink(m),
                0.94,
            )?;
            p.text(
                &format!("{} 首", list.tracks.len()),
                rect(x + 68., y + 36., item - 90., 20.),
                11.,
                Text,
                ink(m),
                0.55,
            )?;
            m.register(r, Action::Do(Cmd::Go(Page::Playlist(i))));
        }
        Ok(t + 58. + count.div_ceil(cols) as f32 * 83.)
    }
    fn cards(&mut self, m: &mut Model, t: f32) -> Result<f32> {
        let w = self.w - X - 36.;
        let cols = ((w + 16.) / 180.).floor().clamp(3., 8.) as usize;
        let step = (w + 16.) / cols as f32;
        let side = step - 16.;
        let c = ink(m);
        self.p.text(
            "热门唱片与发现  ›",
            rect(X, t, 275., 32.),
            20.,
            Bold,
            c,
            0.95,
        )?;
        m.register(rect(X, t, 171., 32.), Action::Wall);
        for n in 0..cols.min(m.shell.selection.len()) {
            let i = m.shell.selection[n];
            let x = X + n as f32 * step;
            let y = t + 46.;
            if y + side + 55. < 0. || y >= self.h {
                continue;
            }
            let card = rect(x, y, side, side);
            let action = if m.demo() {
                Action::Select(i)
            } else {
                Action::Do(Cmd::Go(Page::Album(i)))
            };
            let (raised, hover, _) = m.effect(crate::interactions::Kind::Album, action, card);
            self.p.queue_cover(m, i);
            self.p.image(i, raised, 14., false, 1.)?;
            m.register(card, action);
            if hover > 0. {
                let r = rect(raised.right - 45., raised.bottom - 45., 34., 34.);
                let play = Action::Do(Cmd::Play(i));
                self.gpu
                    .surface(r, 17., m.light, hover, Variant::Chip, response(m, r, play))?;
                self.p.text("\u{e768}", r, 14., Icon, c, 0.94 * hover)?;
                m.register(r, play);
            }
            let (title, artist) = m.info(i);
            self.p
                .text(title, rect(x, y + side + 7., side, 21.), 13., Bold, c, 0.94)?;
            self.p.text(
                artist,
                rect(x, y + side + 29., side, 19.),
                11.5,
                Text,
                c,
                0.62,
            )?;
        }
        Ok(t + side + 124.)
    }
    fn songs(&self, m: &mut Model, t: f32, title: &str) -> Result<f32> {
        let p = &self.p;
        let w = self.w - X - 36.;
        let c = ink(m);
        p.text(title, rect(X, t, 260., 32.), 20., Bold, c, 0.95)?;
        if m.shell.selection.is_empty() {
            p.text(
                if m.shell.busy {
                    "正在加载…"
                } else {
                    "暂无歌曲"
                },
                rect(X, t + 55., w, 46.),
                15.,
                Center,
                c,
                0.52,
            )?;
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
            let liked = m.media.favorites.contains(&i);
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
