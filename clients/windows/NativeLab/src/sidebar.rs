// 主框架共享侧栏、声源入口、按需展开的窗口工具与页面分发。
use crate::{
    glass::Variant,
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    view::{button, ink, Scene},
    widgets::*,
};
use windows::core::Result;
impl Scene {
    pub fn home(&mut self, m: &mut Model) -> Result<()> {
        self.p.fill(
            rect(0., 0., self.w, self.h),
            0.,
            if m.light { 0xfafafb } else { 0x0b0b0d },
            1.,
        );
        self.p.poster_grain(
            rect(240., 0., self.w - 240., self.h),
            m.light,
            if m.light { 0.052 } else { 0.068 },
        );
        match m.page {
            Page::Wall => self.wall(m)?,
            Page::Flow => self.coverflow(m)?,
            _ => self.page(m)?,
        }
        self.sidebar(m)?;
        Ok(())
    }
    fn sidebar(&mut self, m: &mut Model) -> Result<()> {
        let p = &self.p;
        let c = ink(m);
        p.fill(
            rect(0., 0., 240., self.h),
            0.,
            if m.light { 0xf3f3f5 } else { 0x111114 },
            1.,
        );
        p.poster_grain(
            rect(0., 0., 240., self.h),
            m.light,
            if m.light { 0.044 } else { 0.056 },
        );
        p.fill(
            rect(239.2, 0., 0.8, self.h),
            0.,
            c,
            if m.light { 0.05 } else { 0.08 },
        );
        let light = m.light;
        let icon_ink = |active| match (light, active) {
            (true, false) => 0x4e525c,
            (true, true) => 0x141518,
            (false, false) => 0x9a9ea8,
            (false, true) => 0xf6f7fa,
        };
        let neutral = icon_ink(false);
        p.logo(rect(20., 16., 30., 30.), m.light)?;
        p.text("Coda-Omni", rect(59., 15., 161., 31.), 15.5, Bold, c, 0.97)?;
        m.register(rect(14., 10., 210., 38.), Action::Home);
        let updates = m.online.catalog.iter().filter(|p| p.update).count();
        if updates != 0 {
            label(
                p,
                m,
                rect(158., 18., 65., 25.),
                &format!("{updates} 更新"),
                Cmd::Go(Page::Sources),
            )?;
        }
        let mut y = 58.;
        if !m.online.plugins.is_empty() {
            p.text("音乐声源", rect(20., y, 120., 18.), 10.5, Bold, c, 0.52)?;
            p.text("管理", rect(180., y, 44., 18.), 11., Center, c, 0.62)?;
            m.register(rect(176., y, 48., 21.), Action::Do(Cmd::Go(Page::Sources)));
            y += 24.;
            let r = rect(16., y, 208., 36.);
            let a = Action::Do(Cmd::Pop(Panel::Sources));
            self.gpu
                .surface(r, 18., m.light, 1., Variant::Pill, response(m, r, a))?;
            let name = m
                .online
                .plugins
                .iter()
                .find(|p| p.id == m.online.selected)
                .map_or("全部声源", |p| p.name.as_str());
            p.text("\u{e80a}", rect(27., y, 18., 36.), 14., Icon, c, 0.93)?;
            p.text(name, rect(54., y, 142., 36.), 13., Bold, c, 0.93)?;
            p.text("\u{e70d}", rect(194., y, 20., 36.), 10., Icon, c, 0.62)?;
            m.register(r, a);
            y += 48.;
        }
        let top = y;
        y -= m.shell.side_offset;
        let bottom = self.h - 66.;
        let rows = [
            (Page::Wall, "搜索", "\u{e721}"),
            (Page::Home, "主页", "\u{e80f}"),
            (Page::Discover, "新发现", "\u{e707}"),
            (Page::Flow, "封面流", "\u{e8a9}"),
            (Page::Home, "正在播放", "\u{e9d9}"),
            (Page::Favorites, "我喜欢的音乐", "\u{eb52}"),
            (Page::Report, "听歌报告", "\u{e9d2}"),
            (Page::Library, "本地音乐", "\u{e8b7}"),
            (Page::History, "最近播放", "\u{e81c}"),
        ];
        for (i, (page, title, glyph)) in rows.into_iter().enumerate() {
            if i == 5 {
                if y >= top && y + 36. <= bottom {
                    p.text("资料库", rect(20., y + 10., 160., 24.), 11., Bold, c, 0.47)?;
                }
                y += 38.;
            }
            if y >= top - 0.1 && y + 34. <= bottom {
                let a = match i {
                    1 => Action::Home,
                    4 => Action::Stage,
                    7 => Action::Library,
                    _ => Action::Do(Cmd::Go(page)),
                };
                let r = rect(14., y, 212., 34.);
                let active = i != 4 && (m.page == page || i == 0 && m.page == Page::Search);
                if active {
                    self.gpu.surface(
                        r,
                        11.,
                        m.light,
                        1.,
                        Variant::FeatheredNav,
                        response(m, r, a),
                    )?;
                } else if inside(r, m.cursor.0, m.cursor.1) {
                    p.fill(r, 11., c, 0.045);
                }
                let alpha = if active { 0.97 } else { 0.71 };
                p.text(
                    glyph,
                    rect(25., y, 17.5, 34.),
                    17.5,
                    Icon,
                    icon_ink(active),
                    1.,
                )?;
                p.text(
                    title,
                    rect(53., y, 148., 34.),
                    13.5,
                    if active { Bold } else { Text },
                    c,
                    alpha,
                )?;
                if i == 5 && !m.media.favorites.is_empty() {
                    p.text(
                        &m.media.favorites.len().to_string(),
                        rect(180., y, 38., 34.),
                        11.,
                        Center,
                        c,
                        0.5,
                    )?;
                }
                m.register(r, a);
            }
            y += 37.;
        }
        y += 14.;
        if y >= top && y + 32. <= bottom {
            p.text("我的歌单  ›", rect(20., y, 144., 30.), 11., Bold, c, 0.57)?;
            m.register(
                rect(14., y, 146., 32.),
                Action::Do(Cmd::Go(Page::Collection)),
            );
            icon(
                p,
                m,
                rect(193., y, 30., 30.),
                "\u{e710}",
                Cmd::Input(Edit::Create),
            )?;
        }
        y += 34.;
        for i in 0..m.media.playlists.len() {
            if y >= top && y + 34. <= bottom {
                let r = rect(14., y, 212., 34.);
                if m.page == Page::Playlist(i) || inside(r, m.cursor.0, m.cursor.1) {
                    p.fill(r, 10., c, 0.06);
                }
                let list = &m.media.playlists[i];
                if let Some(&id) = list.tracks.first() {
                    p.queue_cover(m, id);
                    p.image(id, rect(24., y + 6., 22., 22.), 5., false, 1.)?;
                } else {
                    p.text("\u{e8d6}", rect(24., y, 22., 34.), 13., Icon, c, 0.5)?;
                }
                p.text(&list.name, rect(54., y, 130., 34.), 12.5, Text, c, 0.76)?;
                p.text(
                    &list.tracks.len().to_string(),
                    rect(188., y, 31., 34.),
                    10.,
                    Center,
                    c,
                    0.49,
                )?;
                m.register(r, Action::Do(Cmd::Go(Page::Playlist(i))));
            }
            y += 37.;
        }
        m.shell.side_limit = (y + m.shell.side_offset - bottom + 12.).max(0.);
        m.shell.side_offset = m.shell.side_offset.min(m.shell.side_limit);
        let y = self.h - 48.;
        p.fill(rect(20., y - 10., 200., 0.7), 0., c, 0.07);
        let account = m
            .online
            .plugins
            .iter()
            .find(|p| p.enabled && p.logged_in && p.id == m.online.selected)
            .or_else(|| m.online.plugins.iter().find(|p| p.enabled && p.logged_in));
        let avatar = account.map(|a| a.avatar.clone()).unwrap_or_default();
        let title = account
            .map(|a| {
                if a.nickname.trim().is_empty() {
                    a.name.clone()
                } else {
                    a.nickname.clone()
                }
            })
            .unwrap_or_else(|| "音乐平台与插件".into());
        let tx = if avatar.is_empty() {
            p.text(
                "\u{e77b}",
                rect(25., y, 17., 34.),
                17.,
                Icon,
                icon_ink(m.page == Page::Sources),
                1.,
            )?;
            51.
        } else {
            self.remote_image(m, &avatar, rect(25., y + 6., 22., 22.), 11.)?;
            56.
        };
        p.text(&title, rect(tx, y, 161. - tx, 34.), 12.5, Text, c, 0.78)?;
        m.register(rect(14., y, 151., 34.), Action::Do(Cmd::Go(Page::Sources)));
        button(
            p,
            m,
            Action::Do(Cmd::Files),
            rect(166., y + 2., 30., 30.),
            "\u{e8b7}",
            neutral,
            16.,
        )?;
        button(
            p,
            m,
            Action::Do(Cmd::Desktop),
            rect(196., y + 2., 30., 30.),
            "\u{e7f4}",
            if m.shell.prefs.desktop {
                icon_ink(true)
            } else {
                neutral
            },
            16.,
        )
    }
    pub fn titlebar(&mut self, m: &mut Model) -> Result<()> {
        let k = m.shell.chrome.v;
        let c = ink(m);
        let right = self.w - 10.;
        let hot = rect(right - 173., 0., 183., 44.);
        m.shell.area = Some(hot);
        m.register(hot, Action::Do(Cmd::Block));
        for i in 0..3 {
            self.p.fill(
                rect(right - 43. + i as f32 * 12., 22., 5., 5.),
                2.5,
                c,
                (1. - k) * if m.light { 0.28 } else { 0.34 },
            );
        }
        if k < 0.001 {
            return Ok(());
        }
        let w = 169. * (0.44 + 0.56 * k);
        let r = rect(right - w, 9. + 1.28 * (1. - k), w, 32. * (0.92 + 0.08 * k));
        self.gpu.surface(r, 16., m.light, k, Variant::Pill, 0.)?;
        if k > 0.3 {
            self.p.layer(r, 16., k)?;
            for (i, (glyph, action)) in [
                ("\u{e713}", Action::Do(Cmd::Go(Page::Settings))),
                (if m.light { "\u{e708}" } else { "\u{e706}" }, Action::Theme),
                ("\u{e921}", Action::Do(Cmd::Minimize)),
                ("\u{e922}", Action::Do(Cmd::Maximize)),
                ("\u{e8bb}", Action::Do(Cmd::Close)),
            ]
            .into_iter()
            .enumerate()
            {
                let x =
                    right - 163. + 30. * i as f32 + if i >= 2 { 8. } else { 0. } + 10. * (1. - k);
                button(&self.p, m, action, rect(x, 13., 28., 24.), glyph, c, 12.)?;
            }
            self.p.pop();
        }
        Ok(())
    }
}
