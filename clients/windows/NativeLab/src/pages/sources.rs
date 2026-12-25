// 插件管理、推荐与跨源搜索，呈现部分结果时保留可交互内容。
use super::*;
impl Scene {
    pub(super) fn source_page(&self, m: &mut Model, mut t: f32) -> Result<f32> {
        let p = &self.p;
        let w = self.w - X - 36.;
        let c = ink(m);
        for (n, (title, act)) in [
            ("配置插件源", Cmd::Input(Edit::Hub)),
            ("导入插件", Cmd::PluginFile),
            ("刷新", Cmd::Refresh),
        ]
        .into_iter()
        .enumerate()
        {
            label(p, m, rect(X + n as f32 * 122., t, 110., 34.), title, act)?;
        }
        t += 47.;
        let info = if m.online.status.is_empty() {
            "选择可信的外部插件源，或导入本地插件文件。"
        } else {
            &m.online.status
        };
        p.text(info, rect(X, t, w, 28.), 13., Text, c, 0.68)?;
        t += 51.;
        for installed in [true, false] {
            let title = if installed {
                "已安装"
            } else {
                "插件目录"
            };
            p.text(title, rect(X, t, 280., 32.), 19., Bold, c, 0.95)?;
            t += 45.;
            let count = if installed {
                m.online.plugins.len()
            } else {
                m.online.catalog.len()
            };
            if count == 0 {
                p.text(
                    if installed {
                        "暂无已安装插件"
                    } else {
                        "暂无可用目录"
                    },
                    rect(X, t, w, 32.),
                    13.,
                    Text,
                    c,
                    0.57,
                )?;
                t += 44.;
            }
            for i in 0..count {
                if t + 66. > 0. && t < self.h {
                    let plug = if installed {
                        &m.online.plugins[i]
                    } else {
                        &m.online.catalog[i]
                    };
                    let (enabled, logged, can, update, present) = (
                        plug.enabled,
                        plug.logged_in,
                        plug.can_login,
                        plug.update,
                        plug.installed,
                    );
                    p.fill(rect(X, t, w, 62.), 14., c, 0.039);
                    let image = if logged && !plug.avatar.is_empty() {
                        plug.avatar.clone()
                    } else {
                        plug.icon.clone()
                    };
                    let tx = X + if image.is_empty() { 15. } else { 63. };
                    let text_width = X + w - tx - if installed { 310. } else { 120. };
                    let title = if logged && !plug.nickname.trim().is_empty() {
                        format!("{}    {}", plug.name, plug.nickname)
                    } else {
                        plug.name.clone()
                    };
                    let hints = if logged {
                        format!("已登录    {}", plug.membership)
                    } else if installed && !enabled {
                        "已停用".into()
                    } else if installed && can {
                        plug.auth_hint()
                    } else {
                        plug.description.clone()
                    };
                    let detail = format!("{}    {hints}", plug.version_badge());
                    if !image.is_empty() {
                        self.remote_image(
                            m,
                            &image,
                            rect(X + 13., t + 12., 38., 38.),
                            if logged { 19. } else { 9. },
                        )?;
                    }
                    p.text(
                        &title,
                        rect(tx, t + 8., text_width, 24.),
                        14.,
                        Bold,
                        c,
                        0.96,
                    )?;
                    p.text(
                        &detail,
                        rect(tx, t + 32., text_width, 21.),
                        11.5,
                        Text,
                        c,
                        0.62,
                    )?;
                    if installed {
                        if logged || can {
                            label(
                                p,
                                m,
                                rect(X + w - 293., t + 15., 88., 32.),
                                if logged { "退出登录" } else { "登录" },
                                Cmd::Auth(i),
                            )?;
                        }
                        label(
                            p,
                            m,
                            rect(X + w - 197., t + 15., 88., 32.),
                            if enabled { "停用" } else { "启用" },
                            Cmd::Enable(i),
                        )?;
                        label(
                            p,
                            m,
                            rect(X + w - 101., t + 15., 88., 32.),
                            "卸载",
                            Cmd::Pop(Panel::RemovePlugin(i)),
                        )?;
                    } else if !present || update {
                        label(
                            p,
                            m,
                            rect(X + w - 101., t + 15., 88., 32.),
                            if update { "更新" } else { "下载" },
                            Cmd::Install(i),
                        )?;
                    } else {
                        p.text(
                            "已安装",
                            rect(X + w - 101., t + 15., 88., 32.),
                            12.,
                            Center,
                            c,
                            0.54,
                        )?;
                    }
                }
                t += 72.;
            }
            t += 18.;
        }
        Ok(t)
    }
    pub(super) fn settings(&self, m: &mut Model, mut t: f32) -> Result<f32> {
        let p = &self.p;
        let c = ink(m);
        let w = self.w - X - 36.;
        p.brand(rect(X, t, 46., 46.), m.light, true)?;
        p.text("Coda-Omni", rect(X + 58., t, 200., 46.), 17., Bold, c, 0.92)?;
        t += 68.;
        let pref = &m.shell.prefs;
        let options = [
            ("浅色外观", m.light, Cmd::Theme),
            ("主窗口置顶", pref.pinned, Cmd::Pin),
            (
                "全局快捷键   Ctrl + Alt + 空格 / ← / →",
                pref.hotkeys,
                Cmd::Preferences(1),
            ),
            ("桌面歌词", pref.desktop, Cmd::Desktop),
            ("紧凑歌曲列表", pref.compact, Cmd::Preferences(2)),
            ("显示翻译与音译", pref.show_lyrics, Cmd::Preferences(3)),
        ];
        for (name, value, cmd) in options {
            let r = rect(X, t, w, 48.);
            p.text(name, rect(X + 3., t, w - 70., 48.), 14., Text, c, 0.88)?;
            p.fill(
                rect(X + w - 49., t + 12., 44., 24.),
                12.,
                if value { 0x34b866 } else { c },
                if value { 1. } else { 0.17 },
            );
            p.fill(
                rect(X + w - if value { 27. } else { 47. }, t + 14., 20., 20.),
                10.,
                0xffffff,
                1.,
            );
            m.register(r, Action::Do(cmd));
            p.fill(rect(X, t + 47., w, 0.6), 0., c, 0.08);
            t += 49.;
        }
        t += 21.;
        for (n, (name, cmd)) in [
            ("定时关闭", Cmd::Pop(Panel::Sleep)),
            ("隐藏到托盘", Cmd::Tray),
            ("插件中心", Cmd::Go(Page::Sources)),
            ("专辑墙", Cmd::Go(Page::Wall)),
        ]
        .into_iter()
        .enumerate()
        {
            label(p, m, rect(X + n as f32 * 117., t, 107., 33.), name, cmd)?;
        }
        p.text(
            "Ctrl + O 导入音乐     Ctrl + K 搜索     空格 播放或暂停     Esc 返回",
            rect(X, t + 52., w, 32.),
            12.,
            Text,
            c,
            0.59,
        )?;
        p.text(
            if crate::product::LAB {
                "测试版使用独立曲库与插件目录。"
            } else {
                "升级后会保留旧版曲库原件。手动导入仅适用于空白资料库。"
            },
            rect(X, t + 84., w, 32.),
            12.,
            Text,
            c,
            0.59,
        )?;
        label(
            p,
            m,
            rect(X, t + 130., 166., 34.),
            "从旧版目录导入资料",
            Cmd::Migrate,
        )?;
        p.text(
            &m.media.status,
            rect(X + 179., t + 130., w - 180., 34.),
            12.,
            Text,
            c,
            0.7,
        )?;
        t += 194.;
        let app = format!("Windows  x64    v{}", crate::product::VERSION);
        p.text(&app, rect(X, t, w - 280., 34.), 15., Bold, c, 0.9)?;
        let action = m.online.release.action();
        label(
            p,
            m,
            rect(X + w - 258., t, 124., 34.),
            action,
            Cmd::DesktopUpdate(false),
        )?;
        label(
            p,
            m,
            rect(X + w - 126., t, 124., 34.),
            "热刷新插件",
            Cmd::DesktopUpdate(true),
        )?;
        t += 44.;
        for text in [&m.online.release.message, &m.online.release.notes] {
            if !text.is_empty() {
                p.text(text, rect(X, t, w, 27.), 12., Text, c, 0.72)?;
                t += 29.;
            }
        }
        t += 14.;
        let quality = match m.shell.prefs.quality.as_str() {
            "high" => 1,
            "standard" => 2,
            _ => 0,
        };
        let close = if m.shell.prefs.tray {
            1
        } else if m.shell.prefs.exit {
            2
        } else {
            0
        };
        for (n, (heading, values, chosen)) in [
            (
                "优先播放音质",
                ["无损 FLAC", "极高 320k", "标准 128k"],
                quality,
            ),
            (
                "关闭主窗口时",
                ["每次询问", "最小化到托盘", "直接退出"],
                close,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            p.text(heading, rect(X, t, 185., 36.), 14., Text, c, 0.91)?;
            for (i, text) in values.into_iter().enumerate() {
                let r = rect(X + w - 362. + i as f32 * 122., t, 116., 34.);
                if chosen == i {
                    p.fill(r, 17., c, 0.15);
                }
                label(
                    p,
                    m,
                    r,
                    text,
                    if n == 0 {
                        Cmd::Prefer(i as u8)
                    } else {
                        Cmd::Policy(i as u8)
                    },
                )?;
            }
            t += 52.;
        }
        t = self.proxy_settings(m, t + 12.)?;
        p.text("收藏快照", rect(X, t, 180., 38.), 17., Bold, c, 0.93)?;
        label(
            p,
            m,
            rect(X + w - 258., t, 124., 34.),
            "写入快照",
            Cmd::Sync(true),
        )?;
        label(
            p,
            m,
            rect(X + w - 126., t, 124., 34.),
            "合并快照",
            Cmd::Sync(false),
        )?;
        p.text(
            "使用本机桥接服务，快照不含本地文件路径或登录凭据。",
            rect(X, t + 41., w, 29.),
            12.,
            Text,
            c,
            0.6,
        )?;
        Ok(t + 80.)
    }
    pub(super) fn shelves(&self, m: &mut Model, t: f32, result: bool) -> Result<f32> {
        let w = self.w - X - 36.;
        let c = ink(m);
        let count = if result {
            m.online.results.len()
        } else {
            m.online.shelves.len()
        };
        let cols = ((w + 15.) / 184.).floor().clamp(3., 8.) as usize;
        let step = (w + 15.) / cols as f32;
        let side = step - 15.;
        let first = m.shell.shelf_start.min(count.saturating_sub(cols));
        self.p.text(
            if result {
                "歌手与专辑"
            } else {
                "为你专属推荐歌单"
            },
            rect(X, t, 320., 32.),
            20.,
            Bold,
            c,
            0.94,
        )?;
        if count > cols {
            icon(
                &self.p,
                m,
                rect(X + w - 68., t, 32., 32.),
                "\u{e76b}",
                Cmd::Shift(-1),
            )?;
            icon(
                &self.p,
                m,
                rect(X + w - 32., t, 32., 32.),
                "\u{e76c}",
                Cmd::Shift(1),
            )?;
        }
        if t + side + 85. > 0. && t < self.h {
            for n in 0..cols.min(count) {
                let i = n + first;
                let item = if result {
                    &m.online.results[i]
                } else {
                    &m.online.shelves[i]
                }
                .clone();
                let x = X + n as f32 * step;
                let r = rect(x, t + 43., side, side);
                let (face, _, _) = m.effect(
                    crate::interactions::Kind::Card,
                    Action::Do(Cmd::Shelf(i, result)),
                    r,
                );
                self.remote_image(m, &item.cover, face, 14.)?;
                self.p.text(
                    &item.name,
                    rect(x, r.bottom + 5., side, 24.),
                    13.,
                    Bold,
                    c,
                    0.94,
                )?;
                self.p.text(
                    if item.artist_shelf().is_some() {
                        &item.artist
                    } else {
                        &item.source
                    },
                    rect(x, r.bottom + 29., side, 18.),
                    11.,
                    Text,
                    c,
                    0.54,
                )?;
                m.register(
                    rect(x, r.top, side, side + 46.),
                    Action::Do(Cmd::Shelf(i, result)),
                );
                if item.artist_shelf().is_some() {
                    m.register(
                        rect(x, r.bottom + 29., side, 18.),
                        Action::Do(Cmd::ShelfArtist(i, result)),
                    );
                }
            }
        }
        m.shell.shelf_max = count.saturating_sub(cols);
        Ok(t + side + 114.)
    }
    pub(super) fn remote_rows(&self, m: &mut Model, t: f32, recommend: bool) -> Result<f32> {
        let w = self.w - X - 36.;
        let c = ink(m);
        let count = if recommend {
            m.online.recommend.len()
        } else {
            m.online.songs.len()
        };
        self.p.text(
            if recommend { "为你精选" } else { "歌曲" },
            rect(X, t, 250., 33.),
            20.,
            Bold,
            c,
            0.94,
        )?;
        if !recommend && m.page == Page::Remote {
            if let Some((done, total)) = m.online.page_progress() {
                self.p.text(
                    &format!("已加载 {done} / {total} 首"),
                    rect(X + 135., t, w - 155., 33.),
                    12.,
                    Text,
                    c,
                    0.65,
                )?;
            }
        }
        let start = t + 42.;
        let row = 62.;
        for i in ((-start / row).floor().max(0.) as usize)
            ..count.min(((self.h - start) / row).ceil().max(0.) as usize)
        {
            let song = if recommend {
                &m.online.recommend[i]
            } else {
                &m.online.songs[i]
            }
            .clone();
            let y = start + i as f32 * row;
            let r = rect(X - 6., y, w + 12., row - 1.);
            if inside(r, m.cursor.0, m.cursor.1) {
                self.p.fill(r, 12., c, 0.05);
            }
            self.remote_image(m, &song.cover, rect(X, y + 7., 48., 48.), 8.)?;
            self.p.text(
                &song.title,
                rect(X + 61., y + 10., w * 0.49, 23.),
                13.5,
                Bold,
                c,
                0.94,
            )?;
            self.p.text(
                &song.artist,
                rect(X + 61., y + 32., w * 0.49, 20.),
                11.5,
                Text,
                c,
                0.62,
            )?;
            self.p.text(
                &song.album,
                rect(X + w * 0.58, y, w * 0.27, row),
                12.,
                Text,
                c,
                0.61,
            )?;
            self.p.text(
                &time(song.duration as f32),
                rect(X + w - 58., y, 56., row),
                12.,
                Text,
                c,
                0.59,
            )?;
            m.register(r, Action::Do(Cmd::Remote(i, recommend)));
            if song.artist_shelf().is_some() {
                m.register(
                    rect(X + 61., y + 32., w * 0.49, 20.),
                    Action::Do(Cmd::SongDetail(i, recommend, true)),
                );
            }
            if song.album_shelf().is_some() {
                m.register(
                    rect(X + w * 0.58, y, w * 0.27, row),
                    Action::Do(Cmd::SongDetail(i, recommend, false)),
                );
            }
        }
        Ok(start + row * count as f32 + 14.)
    }
}
