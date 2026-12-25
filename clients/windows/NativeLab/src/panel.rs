// 浮层固定采样底图，只平移内容；退场期间拦截穿透点击。
mod popovers;

use crate::{
    glass::{self, Variant},
    interactions::scaled,
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    slider::{self, Style},
    stage::layout::StageLayout,
    view::{ink, Scene},
    widgets::*,
};
use popovers::*;
use windows::core::Result;

fn volume_pill_rect(bar: Option<Rect>, w: f32, h: f32, slide: f32) -> Rect {
    let fallback = rect(w - 220., h - 68., 180., 52.);
    let b = bar.unwrap_or(fallback);
    let right = b.right - 12.;
    let cy = (b.top + b.bottom) * 0.5;
    let pw = 156. * (0.24 + 0.76 * slide.clamp(0., 1.));
    rect(right - pw, cy - 18., pw, 36.)
}

fn sources_popover_rect(enabled_count: usize, h: f32, slide: f32) -> Rect {
    let base_h = (92. + enabled_count as f32 * 36.).min((h - 148.).max(112.));
    let base = rect(12., 124., 216., base_h);
    let scale = 0.94 + 0.06 * slide.clamp(0., 1.);
    let dy = -6. * (1. - slide.clamp(0., 1.));
    scaled(base, scale, dy)
}

impl Scene {
    pub fn overlay_bounds(&self, m: &Model) -> Option<Rect> {
        let area = match m.shell.panel {
            Some(Panel::Queue | Panel::Comments) => rect(self.w - 390., 48., 376., self.h - 136.),
            Some(Panel::Sources) => rect(8., 116., 224., (self.h - 140.).max(120.)),
            Some(Panel::Volume) => {
                let r = volume_pill_rect(m.shell.bar, self.w, self.h, 1.);
                rect(r.left - 24., r.top - 48., r.right - r.left + 40., 104.)
            }
            Some(Panel::Quality) => {
                let count = if !m.online.quality_options.is_empty() {
                    m.online.quality_options.len()
                } else {
                    m.online.qualities.len() + 1
                };
                let q = StageLayout::quality_popover(self.w, self.h, count);
                rect(
                    (q.left - 12.).max(0.),
                    (q.top - 16.).max(0.),
                    q.right - q.left + 24.,
                    q.bottom - q.top + 24.,
                )
            }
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
        if let Some(kind) = m.shell.edit.filter(|kind| *kind != Edit::Search) {
            let r = rect((self.w - 492.) / 2., (self.h - 160.) / 2., 492., 160.);
            self.gpu.surface(r, 22., m.light, 1., Variant::Panel, 0.)?;
            let heading = match kind {
                Edit::Search => "搜索歌曲、歌手、专辑",
                Edit::Note(_) => "听歌笔记 · 仅本机本次播放可见",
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
        let slide = m.shell.slide.v;
        let right = self.w;
        let height = self.h;
        let centered = |w, h| rect((right - w) * 0.5, (height - h) * 0.5, w, h);
        let enabled_sources = m.online.plugins.iter().filter(|p| p.enabled).count();
        let quality_count = if !m.online.quality_options.is_empty() {
            m.online.quality_options.len()
        } else {
            m.online.qualities.len() + 1
        };
        let r = match panel {
            Queue | Comments => rect(right - 390., 48., 376., height - 136.),
            Volume => volume_pill_rect(m.shell.bar, right, height, slide),
            Sources => sources_popover_rect(enabled_sources, height, slide),
            Quality => {
                let base = StageLayout::quality_popover(right, height, quality_count);
                scaled(base, 0.88 + 0.12 * slide, -10. * (1. - slide))
            }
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
        let (sub, sub_a) = glass::ink(light, true);
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        let (variant, rad) = match panel {
            Volume => (Variant::Pill, 18.),
            Sources => (Variant::Pill, 20.),
            Quality => (Variant::Panel, 16.),
            _ => (Variant::Panel, 22.),
        };
        self.gpu.surface(r, rad, light, k, variant, 0.)?;
        let p = &self.p;
        p.layer(r, rad, k)?;

        // 1. 悬浮播放条内嵌式向左展开音量药丸（左滑杆 + 右动态音量键 + 上方百分比微气泡）。
        if panel == Volume {
            let pw = r.right - r.left;
            if pw >= 56. {
                let cy = (r.top + r.bottom) * 0.5;
                let slider_w = (pw - 13. - 8. - 28. - 5.).max(0.);
                if slider_w > 8. {
                    slider::draw(
                        p,
                        m,
                        rect(r.left + 13., cy - 10., slider_w, 20.),
                        Style::PillVolume,
                        light,
                    )?;
                }
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Pop(Volume)),
                    rect(r.right - 33., cy - 14., 28., 28.),
                    volume_glyph(m.media.volume()),
                    c,
                    alpha,
                    15.5,
                    hover_tint,
                    light,
                )?;
            }
            p.pop();
            self.volume_hud(
                m.media.volume(),
                light,
                r.right,
                r.top,
                m.shell.micro.hud,
                k,
            )?;
            return Ok(());
        }

        let dx = if matches!(panel, Queue | Comments) {
            (1. - slide) * if m.shell.leaving { 14. } else { 18. }
        } else {
            0.
        };
        let x = r.left + 17. + dx;
        let w = (r.right - r.left - 34.).max(1.);
        let y = r.top + 13.;

        // 2. 紧凑菜单头（声源切换与动态音质）vs 标准抽屉/对话框头。
        let mut start = match panel {
            Sources => {
                p.text(
                    "切换音乐声源",
                    rect(r.left + 17., r.top + 10., 120., 20.),
                    10.5,
                    Bold,
                    sub,
                    sub_a,
                )?;
                p.text(
                    "管理",
                    rect(r.right - 47., r.top + 10., 34., 20.),
                    10.5,
                    Center,
                    sub,
                    sub_a,
                )?;
                m.register(
                    rect(r.right - 50., r.top + 8., 40., 24.),
                    Action::Do(Cmd::Go(Page::Sources)),
                );
                r.top + 36.
            }
            Quality => {
                let heading = quality_source_name(m)
                    .map(|name| format!("{name} · 播放音质"))
                    .unwrap_or_else(|| "选择播放音质".into());
                p.text(
                    &heading,
                    rect(
                        r.left + 14.,
                        r.top + 8.,
                        (r.right - r.left - 28.).max(1.),
                        20.,
                    ),
                    10.5,
                    Bold,
                    sub,
                    sub_a,
                )?;
                r.top + 32.
            }
            _ => {
                let title = match panel {
                    Quit => "关闭 Coda-Omni",
                    Qr => "扫码登录",
                    Queue => "播放列表",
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
                    rect(x, y, (w - 36.).max(1.), 30.),
                    16.5,
                    Bold,
                    c,
                    alpha,
                )?;
                if panel == Queue && !m.media.queue.is_empty() {
                    p.text(
                        &format!("{} 首", m.media.queue.len()),
                        rect(x + 76., y + 2., 58., 28.),
                        11.5,
                        Text,
                        sub,
                        sub_a,
                    )?;
                    label(
                        p,
                        m,
                        rect(x + w - 178., y + 1., 76., 27.),
                        m.media.mode.label(),
                        Cmd::Mode,
                    )?;
                    label(
                        p,
                        m,
                        rect(x + w - 96., y + 1., 58., 27.),
                        "清空",
                        Cmd::Clear,
                    )?;
                } else if panel == Comments
                    && (m.online.comment_total > 0 || !m.online.local_notes.is_empty())
                {
                    p.text(
                        &format!(
                            "{} 条",
                            m.online
                                .comment_total
                                .saturating_add(m.online.local_notes.len())
                        ),
                        rect(x + 76., y + 2., 64., 28.),
                        11.5,
                        Text,
                        sub,
                        sub_a,
                    )?;
                }
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Dismiss),
                    rect(x + w - 28., y + 1., 28., 28.),
                    "\u{e8bb}",
                    sub,
                    sub_a,
                    11.,
                    hover_tint,
                    light,
                )?;
                if matches!(panel, Queue | Comments) {
                    p.fill(rect(r.left, y + 39., r.right - r.left, 0.8), 0., c, 0.08);
                }
                y + 46.
            }
        };

        if panel == Comments {
            let pill = rect(x, start, 152., 30.);
            p.fill(
                rect(
                    x + if m.online.comments_latest { 77. } else { 3. },
                    start + 3.,
                    72.,
                    24.,
                ),
                12.,
                c,
                0.12,
            );
            if m.count() > 0 {
                label(
                    p,
                    m,
                    rect(x + w - 108., start + 1., 108., 28.),
                    "写听歌笔记",
                    Cmd::Input(Edit::Note(m.index())),
                )?;
            }
            p.fill(pill, 15., c, if light { 0.06 } else { 0.09 });
            label(
                p,
                m,
                rect(x + 3., start + 3., 72., 24.),
                "热门",
                Cmd::Comments(false),
            )?;
            label(
                p,
                m,
                rect(x + 77., start + 3., 72., 24.),
                "最新",
                Cmd::Comments(true),
            )?;
            start += 40.;
        }

        let mut t = start - m.shell.offset;
        let clip = rect(
            r.left,
            start,
            r.right - r.left,
            (r.bottom - start - 10.).max(1.),
        );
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
            Sources => render_sources_body(p, m, r, light, &mut t, start)?,
            Quality => render_quality_body(p, m, r, light, &mut t, start)?,
            Queue => render_queue_body(p, m, r, x, w, light, &mut t, start)?,
            Comments => render_comments_body(p, m, r, x, w, light, &mut t, start)?,
            Quit => {
                p.logo(rect(x, t, 38., 38.), light)?;
                p.text(
                    "是否保留后台播放？",
                    rect(x + 48., t, (w - 48.).max(1.), 38.),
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

#[cfg(test)]
mod tests;
