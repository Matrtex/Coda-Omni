// 浮层固定采样底图，只平移内容；退场期间拦截穿透点击。
use crate::{
    glass::{self, Variant},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    slider::{self, Style},
    view::{ink, Scene},
    widgets::*,
};
use windows::core::Result;
impl Scene {
    pub fn overlay_bounds(&self, m: &Model) -> Option<Rect> {
        let area = match m.shell.panel {
            Some(Panel::Queue | Panel::Comments) => rect(self.w - 390., 48., 376., self.h - 136.),
            Some(Panel::Sources) => rect(14., 123., 216., self.h - 167.),
            Some(Panel::Volume) => rect(self.w * 0.5 + 100., self.h - 152., 518., 147.),
            Some(_) => rect(self.w * 0.5 - 262., 15., 524., self.h - 30.),
            None if m.shell.ttl > 0. || m.shell.edit.is_some() => {
                rect(self.w * 0.14, self.h * 0.48 - 114., self.w * 0.72, 230.)
            }
            None if m.shell.chrome.v > 0. => rect(self.w - 192., 1., 191., 48.),
            None => return None,
        };
        Some(area)
    }
    pub fn overlays(&mut self, m: &mut Model) -> Result<()> {
        if let Some(panel) = m.shell.panel {
            m.hotspots.clear();
            m.register(rect(0., 0., self.w, self.h), Action::Do(Cmd::Dismiss));
            if panel == Panel::Flip {
                self.flip(m)?;
            } else {
                self.popover(m, panel)?;
            }
            if m.shell.leaving {
                m.hotspots.clear();
            }
        }
        if let Some(kind) = m.shell.edit {
            let r = rect((self.w - 492.) / 2., (self.h - 160.) / 2., 492., 160.);
            self.gpu.surface(r, 22., m.light, 1., Variant::Panel, 0.)?;
            let heading = match kind {
                Edit::Search => "搜索歌曲、歌手、专辑",
                Edit::Hub => "输入插件源地址",
                Edit::Proxy => "输入代理地址",
                Edit::Create => "输入新歌单名称",
                Edit::Rename(_) => "修改歌单名称",
            };
            self.p.text(
                heading,
                rect(r.left + 25., r.top + 15., 438., 28.),
                16.,
                Bold,
                ink(m),
                0.95,
            )?;
            self.p.text(
                "Enter 确认    ·    Esc 取消",
                rect(r.left + 25., r.bottom - 46., 438., 28.),
                12.,
                Text,
                ink(m),
                0.64,
            )?;
        }
        if m.shell.ttl > 0. {
            let a = ((2.35 - m.shell.ttl) / 0.17)
                .min(m.shell.ttl / 0.19)
                .clamp(0., 1.);
            let width =
                (m.shell.toast.chars().count() as f32 * 14. + 70.).clamp(152., self.w * 0.63);
            let r = rect(
                (self.w - width) / 2.,
                self.h * 0.48 + 10. * (1. - a),
                width,
                51.,
            );
            self.gpu.surface(r, 20., m.light, a, Variant::Panel, 0.)?;
            self.p.text(&m.shell.toast, r, 13.5, Center, ink(m), a)?;
        }
        if (m.shell.busy || m.media.importing) && !m.stage.open {
            let x = 240. + (self.w - 240.) * m.loading;
            self.p
                .fill(rect(x, 0., (self.w - x).min(84.), 2.5), 1., ink(m), 0.61);
        }
        Ok(())
    }
    fn popover(&mut self, m: &mut Model, panel: Panel) -> Result<()> {
        use Panel::*;
        let k = m.shell.fade.v;
        let right = self.w;
        let height = self.h;
        let centered = |w, h| rect((right - w) * 0.5, (height - h) * 0.5, w, h);
        let r = match panel {
            Queue | Comments => rect(right - 390., 48., 376., height - 136.),
            Volume => {
                let end = m.shell.bar.map_or(right - 40., |r| r.right);
                let w = 209. * (0.24 + 0.76 * m.shell.slide.v);
                rect(end - 4. - w, height - 63.5, w, 43.)
            }
            Sources => rect(
                14.,
                123.,
                216.,
                (99. + m.online.plugins.len() as f32 * 39.).min(height - 167.),
            ),
            Quality => centered(
                288.,
                (136. + m.online.qualities.len() as f32 * 39.).min(height - 108.),
            ),
            Track(_) => centered(293., 420.),
            Add(_) => centered(
                341.,
                (135. + m.media.playlists.len() as f32 * 39.).min(height - 110.),
            ),
            Qr => centered(310., 361.),
            Disclaimer => centered(495., 270.),
            Sleep => centered(294., 300.),
            _ => centered(369., 184.),
        };
        m.register(r, Action::Do(Cmd::Block));
        if k <= 0. {
            return Ok(());
        }
        let light = m.light;
        let (c, alpha) = glass::ink(light, false);
        let (variant, rad) = match panel {
            Volume => (Variant::Pill, 21.5),
            Sources => (Variant::Pill, 18.),
            Quality => (Variant::Panel, 16.),
            _ => (Variant::Panel, 22.),
        };
        self.gpu.surface(r, rad, light, k, variant, 0.)?;
        let p = &self.p;
        p.layer(r, rad, k)?;
        let dx = if matches!(panel, Queue | Comments) {
            (1. - m.shell.slide.v) * if m.shell.leaving { 14. } else { 18. }
        } else {
            0.
        };
        let x = r.left + 17. + dx;
        let w = r.right - r.left - 34.;
        let y = r.top + 13.;
        if panel == Volume && w < 56. {
            p.pop();
            return Ok(());
        }
        if panel == Volume {
            icon(
                p,
                m,
                rect(x - 9., r.top + 6., 31., 31.),
                "\u{e995}",
                Cmd::Mute,
            )?;
            slider::draw(
                p,
                m,
                rect(x + 26., r.top + 9., w - 26., 25.),
                Style::PillVolume,
                light,
            )?;
            p.pop();
            if m.shell.micro.hud > 0. {
                let hud = rect(r.right - 98., r.top - 49., 92., 37.);
                let a = (m.shell.micro.hud / 0.2).min(1.) * k;
                self.gpu.surface(hud, 18.5, light, a, Variant::Pill, 0.)?;
                self.p.text(
                    &format!("{:.0}%", m.media.volume() * 100.),
                    hud,
                    13.,
                    Center,
                    c,
                    alpha * a,
                )?;
            }
            return Ok(());
        }
        let title = match panel {
            Quit => "关闭 Coda-Omni",
            Qr => "扫码登录",
            Queue => "播放队列",
            Sources => "切换音乐声源",
            Quality => "播放音质",
            Track(_) => "歌曲操作",
            Comments => "歌曲评论",
            Delete(_) => "删除歌单",
            RemovePlugin(_) => "卸载插件",
            Add(_) => "加入歌单",
            Sleep => "定时关闭",
            Disclaimer => "第三方插件使用说明",
            _ => "",
        };
        p.text(
            title,
            rect(x, y, w - 32., 30.),
            if panel == Sources { 14. } else { 17. },
            Bold,
            c,
            alpha,
        )?;
        icon(
            p,
            m,
            rect(x + w - 29., y, 29., 29.),
            "\u{e8bb}",
            Cmd::Dismiss,
        )?;
        if panel == Queue {
            label(p, m, rect(x + w - 102., y, 62., 28.), "清空", Cmd::Clear)?;
        }
        let mut start = y + 44.;
        if panel == Comments {
            label(p, m, rect(x, start, 82., 28.), "热门", Cmd::Comments(false))?;
            label(
                p,
                m,
                rect(x + 90., start, 82., 28.),
                "最新",
                Cmd::Comments(true),
            )?;
            start += 39.;
        }
        let mut t = start - m.shell.offset;
        let clip = rect(r.left, start, r.right - r.left, r.bottom - start - 12.);
        if let (Qr, Some((id, path))) = (panel, &m.online.qr) {
            let key = *id | (1usize << 62);
            p.queue_path(key, path);
            p.image(key, rect(x + 18., start + 4., 240., 240.), 0., false, 1.)?;
            p.text(
                "请使用对应平台的官方应用扫码",
                rect(x, start + 254., w, 24.),
                12.,
                Center,
                c,
                0.75,
            )?;
        }
        p.clip(clip);
        let cursor = m.hotspots.len();
        match panel {
            Queue => {
                let n = m.media.queue.len();
                if n == 0 {
                    p.text(
                        "队列里还没有歌曲",
                        rect(x, t + 30., w, 36.),
                        14.,
                        Center,
                        c,
                        0.57,
                    )?;
                }
                let first = (m.shell.offset / 54.).floor() as usize;
                let end = n.min(first + ((r.bottom - start) / 54.).ceil() as usize + 1);
                for j in first..end {
                    let i = m.media.queue[j];
                    let y = t + j as f32 * 54.;
                    let row = rect(x, y, w, 53.);
                    let hover = inside(row, m.cursor.0, m.cursor.1);
                    if hover || i == m.index() {
                        p.fill(row, 9., c, 0.07);
                    }
                    m.register(row, Action::Do(Cmd::QueuePlay(i)));
                    p.image(i, rect(x + 4., y + 8., 37., 37.), 7., false, 1.)?;
                    let (title, artist) = m.info(i);
                    let width = w - if hover { 143. } else { 83. };
                    p.text(
                        title,
                        rect(x + 52., y + 6., width, 22.),
                        13.,
                        Bold,
                        c,
                        alpha,
                    )?;
                    p.text(
                        artist,
                        rect(x + 52., y + 27., width, 20.),
                        11.,
                        Text,
                        c,
                        0.63,
                    )?;
                    if hover {
                        if j > 0 {
                            icon(
                                p,
                                m,
                                rect(x + w - 90., y + 12., 28., 28.),
                                "\u{e70e}",
                                Cmd::Move(j, -1),
                            )?;
                        }
                        if j + 1 < n {
                            icon(
                                p,
                                m,
                                rect(x + w - 61., y + 12., 28., 28.),
                                "\u{e70d}",
                                Cmd::Move(j, 1),
                            )?;
                        }
                    }
                    icon(
                        p,
                        m,
                        rect(x + w - 32., y + 12., 28., 28.),
                        "\u{e711}",
                        Cmd::Remove(i),
                    )?;
                }
                t += n as f32 * 54.;
            }
            Comments => {
                if m.online.comments.is_empty() {
                    p.text(
                        if m.shell.busy {
                            "正在加载评论…"
                        } else {
                            "当前歌曲暂无评论"
                        },
                        rect(x, t + 12., w, 38.),
                        14.,
                        Center,
                        c,
                        0.63,
                    )?;
                }
                for line in &m.online.comments {
                    if t < r.bottom && t + 75. > start {
                        p.wrapped(line, rect(x, t, w, 67.), 13., c, alpha)?;
                        p.fill(rect(x, t + 73., w, 0.6), 0., c, 0.08);
                    }
                    t += 84.;
                }
            }
            Quit => {
                p.logo(rect(x, t, 38., 38.), light)?;
                p.text(
                    "是否保留后台播放？",
                    rect(x + 48., t, w - 48., 38.),
                    14.,
                    Text,
                    c,
                    0.94,
                )?;
                label(
                    p,
                    m,
                    rect(x + w - 247., t + 57., 118., 34.),
                    "最小化到托盘",
                    Cmd::Tray,
                )?;
                label(
                    p,
                    m,
                    rect(x + w - 117., t + 57., 117., 34.),
                    "直接退出",
                    Cmd::Exit,
                )?;
            }
            Disclaimer => {
                for line in [
                    "插件由第三方独立提供，可能连接外部网络或访问你授权的账号内容。",
                    "请核实来源、使用权限和隐私条款，仅导入你信任的插件。",
                    "不得绕过付费、版权或访问限制。你可以随时停用或卸载插件。",
                ] {
                    p.text(line, rect(x, t, w, 29.), 13., Text, c, 0.84)?;
                    t += 32.;
                }
                t += 27.;
                label(p, m, rect(x + w - 206., t, 85., 35.), "取消", Cmd::Dismiss)?;
                label(
                    p,
                    m,
                    rect(x + w - 111., t, 110., 35.),
                    "我已阅读并同意",
                    Cmd::Accept,
                )?;
            }
            Delete(_) | RemovePlugin(_) => {
                let (info, cmd) = if let Delete(i) = panel {
                    ("只移除歌单，保留本地音乐文件。", Cmd::Delete(i))
                } else if let RemovePlugin(i) = panel {
                    ("卸载后将无法继续使用此插件。", Cmd::Uninstall(i))
                } else {
                    unreachable!()
                };
                p.text(info, rect(x, t, w, 27.), 13., Text, c, 0.74)?;
                label(
                    p,
                    m,
                    rect(x + w - 186., t + 53., 85., 34.),
                    "取消",
                    Cmd::Dismiss,
                )?;
                label(p, m, rect(x + w - 91., t + 53., 90., 34.), "确认", cmd)?;
            }
            _ => {
                let mut ops: Vec<(String, Cmd)> = vec![];
                match panel {
                    Sources => {
                        ops.push(("全部声源".into(), Cmd::Choose(None)));
                        for (i, p) in m
                            .online
                            .plugins
                            .iter()
                            .enumerate()
                            .filter(|(_, p)| p.enabled)
                        {
                            ops.push((p.name.clone(), Cmd::Choose(Some(i))));
                        }
                    }
                    Quality => {
                        ops.push(("自动选择音质".into(), Cmd::Quality(usize::MAX)));
                        for (i, name) in m.online.qualities.iter().enumerate() {
                            ops.push((name.clone(), Cmd::Quality(i)));
                        }
                    }
                    Track(i) => {
                        ops.extend(
                            [
                                ("立即播放", Cmd::Play(i)),
                                ("下一首播放", Cmd::Next(i)),
                                ("加入播放队列", Cmd::Enqueue(i)),
                                (
                                    if m.media.favorites.contains(&i) {
                                        "取消喜欢"
                                    } else {
                                        "我喜欢"
                                    },
                                    Cmd::Favorite(i),
                                ),
                                ("加入歌单", Cmd::Pop(Add(i))),
                                ("查看歌手", Cmd::Go(Page::Artist(i))),
                                ("查看专辑", Cmd::Go(Page::Album(i))),
                            ]
                            .map(|(n, c)| (n.to_string(), c)),
                        );
                        if let Page::Playlist(p) = m.page {
                            ops.push(("从歌单移除".into(), Cmd::RemoveFrom(p, i)));
                        }
                    }
                    Add(i) => {
                        ops.push(("新建歌单".into(), Cmd::Input(Edit::Create)));
                        for (j, l) in m.media.playlists.iter().enumerate() {
                            ops.push((l.name.clone(), Cmd::Add(j, i)));
                        }
                    }
                    Sleep => {
                        for n in [15, 30, 45, 60, 90] {
                            ops.push((format!("{n} 分钟后停止"), Cmd::Sleep(n)));
                        }
                        ops.push((
                            format!("取消定时  ·  剩余 {} 分钟", m.media.sleep_left()),
                            Cmd::Sleep(0),
                        ));
                    }
                    _ => {}
                }
                for (s, c) in ops {
                    if t + 35. > start && t < r.bottom {
                        label(p, m, rect(x, t, w, 32.), &s, c)?;
                    }
                    t += 39.;
                }
            }
        }
        for (hit, _) in &mut m.hotspots[cursor..] {
            hit.top = hit.top.max(clip.top);
            hit.bottom = hit.bottom.min(clip.bottom);
        }
        m.shell.panel_limit = (t + m.shell.offset - clip.bottom).max(0.);
        m.shell.scroll_to = m.shell.scroll_to.min(m.shell.panel_limit);
        p.unclip();
        p.pop();
        Ok(())
    }
}
