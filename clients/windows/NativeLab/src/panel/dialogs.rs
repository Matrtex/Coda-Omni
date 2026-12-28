// 退出确认、插件免责声明、歌单/定时浮层与光标锚定紧凑曲目右键菜单绘制。
use crate::{
    glass::{self, Variant},
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    view::Scene,
    widgets::label,
};
use windows::core::Result;

const TRACK_MENU_W: f32 = 184.;
const TRACK_MENU_PAD: f32 = 6.;
const TRACK_MENU_ROW_H: f32 = 32.;
const TRACK_MENU_DIV_H: f32 = 9.;
const TRACK_MENU_MARGIN: f32 = 10.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TrackItemTone {
    Normal,
    Favorite,
    Danger,
}

#[derive(Clone, Copy)]
pub(super) struct TrackMenuItem {
    pub label: &'static str,
    pub glyph: &'static str,
    pub cmd: Cmd,
    pub tone: TrackItemTone,
}

pub(super) fn track_menu_entries(m: &Model, i: usize) -> Vec<Option<TrackMenuItem>> {
    let liked = m.favorite_checked(i);
    let mut entries = vec![
        Some(TrackMenuItem {
            label: "立即播放",
            glyph: "\u{e768}",
            cmd: Cmd::Play(i),
            tone: TrackItemTone::Normal,
        }),
        Some(TrackMenuItem {
            label: "下一首播放",
            glyph: "\u{e893}",
            cmd: Cmd::Next(i),
            tone: TrackItemTone::Normal,
        }),
        Some(TrackMenuItem {
            label: "加入播放队列",
            glyph: "\u{e8fd}",
            cmd: Cmd::Enqueue(i),
            tone: TrackItemTone::Normal,
        }),
        None,
        Some(TrackMenuItem {
            label: if liked { "取消喜欢" } else { "我喜欢" },
            glyph: if liked { "\u{eb52}" } else { "\u{eb51}" },
            cmd: Cmd::Favorite(i),
            tone: if liked {
                TrackItemTone::Favorite
            } else {
                TrackItemTone::Normal
            },
        }),
        Some(TrackMenuItem {
            label: "加入歌单",
            glyph: "\u{e710}",
            cmd: Cmd::Pop(Panel::Add(i)),
            tone: TrackItemTone::Normal,
        }),
        None,
        Some(TrackMenuItem {
            label: "查看歌手",
            glyph: "\u{e77b}",
            cmd: Cmd::Go(Page::Artist(i)),
            tone: TrackItemTone::Normal,
        }),
        Some(TrackMenuItem {
            label: "查看专辑",
            glyph: "\u{e8a9}",
            cmd: Cmd::Go(Page::Album(i)),
            tone: TrackItemTone::Normal,
        }),
    ];
    if m.player_url(i).is_some() {
        entries.insert(1, Some(TrackMenuItem {
            label: "打开官方播放器",
            glyph: "\u{e8a7}",
            cmd: Cmd::OpenPlayer(i),
            tone: TrackItemTone::Normal,
        }));
    }
    if let Page::Playlist(pl) = m.page {
        if let Some(pos) = m.media.playlists.get(pl).and_then(|l| l.tracks.iter().position(|&id| id == i)) {
            let len = m.media.playlists[pl].tracks.len();
            if pos > 0 {
                entries.push(Some(TrackMenuItem { label: "上移一位", glyph: "\u{e74a}", cmd: Cmd::MovePlaylistTrack(pl, pos, -1), tone: TrackItemTone::Normal }));
            }
            if pos + 1 < len {
                entries.push(Some(TrackMenuItem { label: "下移一位", glyph: "\u{e74b}", cmd: Cmd::MovePlaylistTrack(pl, pos, 1), tone: TrackItemTone::Normal }));
            }
        }
        entries.push(Some(TrackMenuItem {
            label: "从歌单移除",
            glyph: "\u{e711}",
            cmd: Cmd::RemoveFrom(pl, i),
            tone: TrackItemTone::Danger,
        }));
    }
    entries
}

pub(super) fn track_menu_dimensions(entries: &[Option<TrackMenuItem>]) -> (f32, f32) {
    let body_h: f32 = entries
        .iter()
        .map(|entry| {
            if entry.is_some() {
                TRACK_MENU_ROW_H
            } else {
                TRACK_MENU_DIV_H
            }
        })
        .sum();
    (TRACK_MENU_W, TRACK_MENU_PAD * 2. + body_h)
}

/// 将曲目右键菜单锚定在鼠标点击位置，贴近右缘或底缘时自动向内翻折并夹紧在窗口边界内。
pub(super) fn track_menu_rect(
    w: f32,
    h: f32,
    anchor: Option<(f32, f32)>,
    menu_w: f32,
    menu_h: f32,
) -> Rect {
    let mw = menu_w.min((w - TRACK_MENU_MARGIN * 2.).max(1.));
    let mh = menu_h.min((h - TRACK_MENU_MARGIN * 2.).max(1.));
    let max_x = (w - TRACK_MENU_MARGIN - mw).max(TRACK_MENU_MARGIN);
    let max_y = (h - TRACK_MENU_MARGIN - mh).max(TRACK_MENU_MARGIN);
    let (x, y) = if let Some((ax, ay)) = anchor {
        let rx = if ax + mw <= w - TRACK_MENU_MARGIN {
            ax
        } else if ax - mw >= TRACK_MENU_MARGIN {
            ax - mw
        } else {
            max_x
        };
        let ry = if ay + mh <= h - TRACK_MENU_MARGIN {
            ay
        } else if ay - mh >= TRACK_MENU_MARGIN {
            ay - mh
        } else {
            max_y
        };
        (
            rx.clamp(TRACK_MENU_MARGIN, max_x),
            ry.clamp(TRACK_MENU_MARGIN, max_y),
        )
    } else {
        (
            ((w - mw) * 0.5).clamp(TRACK_MENU_MARGIN, max_x),
            ((h - mh) * 0.5).clamp(TRACK_MENU_MARGIN, max_y),
        )
    };
    rect(x, y, mw, mh)
}

pub(super) fn track_menu_bounds(scene_w: f32, scene_h: f32, m: &Model, i: usize) -> Rect {
    let entries = track_menu_entries(m, i);
    let (mw, mh) = track_menu_dimensions(&entries);
    track_menu_rect(scene_w, scene_h, m.shell.track_menu_anchor, mw, mh)
}

pub(super) fn render_track_menu(scene: &mut Scene, m: &mut Model, i: usize) -> Result<()> {
    let entries = track_menu_entries(m, i);
    let (mw, mh) = track_menu_dimensions(&entries);
    let base = track_menu_rect(scene.w, scene.h, m.shell.track_menu_anchor, mw, mh);
    let k = m.shell.fade.v;
    let interactive = !m.shell.leaving;
    m.shell.track_menu_rect = interactive.then_some(base);
    if interactive {
        m.register(base, Action::Do(Cmd::Block));
    }
    if k <= 0.001 {
        return Ok(());
    }
    let slide = m.shell.slide.v.clamp(0., 1.);
    let flip_up = m
        .shell
        .track_menu_anchor
        .is_some_and(|(_, ay)| base.bottom <= ay + 1.);
    let dy = if flip_up { 4. } else { -4. } * (1. - slide);
    let r = scaled(base, 0.97 + 0.03 * slide, dy);
    let light = m.light;
    let (fg, fg_a) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let danger = if light { 0xcc2539 } else { 0xff606e };
    scene.gpu.surface(r, 14., light, k, Variant::Panel, 0.)?;
    let p = &scene.p;
    p.layer(r, 14., k)?;
    let mut y = r.top + TRACK_MENU_PAD;
    let row_x = r.left + TRACK_MENU_PAD;
    let row_w = (r.right - r.left - TRACK_MENU_PAD * 2.).max(1.);
    for entry in entries {
        let Some(item) = entry else {
            p.fill(
                rect(r.left + 12., y + 4., (r.right - r.left - 24.).max(1.), 0.7),
                0.,
                fg,
                if light { 0.09 } else { 0.12 },
            );
            y += TRACK_MENU_DIV_H;
            continue;
        };
        let row = rect(row_x, y, row_w, TRACK_MENU_ROW_H);
        let action = Action::Do(item.cmd);
        let (_, hover, press) = m.effect(Kind::Row, action, row);
        let face = scaled(row, 1. - 0.012 * press, 0.);
        if hover > 0.001 || press > 0.001 {
            let hover_a = if light { 0.065 } else { 0.095 };
            p.fill(face, 8., fg, hover_a * hover + 0.05 * press);
        }
        let (icon_col, icon_a, text_col, text_a) = match item.tone {
            TrackItemTone::Normal => (
                if hover > 0.3 { fg } else { sub },
                if hover > 0.3 { fg_a } else { sub_a },
                fg,
                fg_a,
            ),
            TrackItemTone::Favorite => (0xfa2d48, 0.96, fg, fg_a),
            TrackItemTone::Danger => (danger, 0.94, danger, 0.94),
        };
        p.text(
            item.glyph,
            rect(face.left + 10., face.top, 16., TRACK_MENU_ROW_H),
            12.5,
            Icon,
            icon_col,
            icon_a,
        )?;
        p.text(
            item.label,
            rect(
                face.left + 34.,
                face.top,
                (face.right - face.left - 44.).max(1.),
                TRACK_MENU_ROW_H,
            ),
            12.5,
            Text,
            text_col,
            text_a,
        )?;
        if interactive {
            m.register(row, action);
        }
        y += TRACK_MENU_ROW_H;
    }
    p.pop();
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_quit_body(
    p: &Paint,
    m: &mut Model,
    x: f32,
    w: f32,
    t: f32,
    c: u32,
    light: bool,
) -> Result<()> {
    let remember = rect(x, t + 59., (w - 252.).max(68.), 30.);
    let remember_action = Action::Do(Cmd::RememberClose);
    let (_, hover, press) = m.effect(crate::interactions::Kind::Button, remember_action, remember);
    if hover > 0.001 || press > 0.001 {
        p.fill(
            rect(
                remember.left - 4.,
                remember.top + 1.,
                remember.right - remember.left + 8.,
                28.,
            ),
            8.,
            c,
            0.055 * hover + 0.05 * press,
        );
    }
    let active = m.shell.remember_close;
    let box_rect = rect(x, t + 67., 14., 14.);
    p.edge(box_rect, 4., c, (0.54 + 0.28 * hover).min(1.));
    if active {
        p.text("\u{e73e}", box_rect, 10., Icon, c, 0.92)?;
    }
    p.text(
        "记住选择",
        rect(x + 18., remember.top, remember.right - x - 18., 30.),
        11.5,
        Text,
        c,
        (0.76 + 0.16 * hover).min(1.),
    )?;
    m.register(remember, remember_action);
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
    Ok(())
}

pub(super) fn render_disclaimer_body(
    p: &Paint,
    m: &mut Model,
    x: f32,
    w: f32,
    t: &mut f32,
    c: u32,
) -> Result<()> {
    for line in [
        "插件由第三方独立提供，可能连接外部网络或访问你授权的账号内容。",
        "请核实来源、使用权限和隐私条款，仅导入你信任的插件。",
        "不得绕过付费、版权或访问限制。你可以随时停用或卸载插件。",
    ] {
        p.text(line, rect(x, *t, w, 29.), 13., Text, c, 0.84)?;
        *t += 32.;
    }
    *t += 27.;
    label(p, m, rect(x + w - 206., *t, 85., 35.), "取消", Cmd::Dismiss)?;
    label(
        p,
        m,
        rect(x + w - 111., *t, 110., 35.),
        "我已阅读并同意",
        Cmd::Accept,
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_confirm_body(
    p: &Paint,
    m: &mut Model,
    panel: Panel,
    x: f32,
    w: f32,
    t: f32,
    c: u32,
) -> Result<()> {
    let (info, cmd) = match panel {
        Panel::Delete(i) => ("只移除歌单，保留本地音乐文件。", Cmd::Delete(i)),
        Panel::RemovePlugin(i) if m.shell.remove_target.as_ref().is_some_and(|(_, lx)| *lx) =>
            ("将移除本机保存的 LX 脚本，原始文件会保留。", Cmd::Uninstall(i)),
        Panel::RemovePlugin(i) => ("卸载后将无法继续使用此插件。", Cmd::Uninstall(i)),
        _ => return Ok(()),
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
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct CloudPlaylistEntry {
    pub name: String,
    pub source_name: String,
    pub track_count: Option<u64>,
}

/// 筛选与当前账号声源（及待加入曲目来源）匹配的云端自建歌单，保证与侧栏「创建的歌单」一致。
pub(super) fn matching_cloud_created_playlists(
    m: &Model,
    track_idx: usize,
) -> Vec<CloudPlaylistEntry> {
    use std::collections::HashMap;
    let selected = m.online.selected.trim();
    let aggregate = selected.is_empty() || selected.eq_ignore_ascii_case("aggregate");
    let track_source = m.shell.streams.get(&track_idx).map(|s| s.source.as_str());
    let eligible: HashMap<&str, (usize, &str)> = m
        .online
        .plugins
        .iter()
        .enumerate()
        .filter(|(_, p)| {
            p.enabled
                && !p.lx
                && p.logged_in
                && (aggregate || p.id == selected || track_source == Some(p.id.as_str()))
        })
        .map(|(rank, p)| {
            let name = if p.name.trim().is_empty() {
                p.id.as_str()
            } else {
                p.name.as_str()
            };
            (p.id.as_str(), (rank, name))
        })
        .collect();
    if eligible.is_empty() {
        return Vec::new();
    }
    let mut rows: Vec<(usize, usize, CloudPlaylistEntry)> = Vec::new();
    for (idx, shelf) in m.online.shelves.iter().enumerate() {
        if !shelf.account
            || shelf.kind != "playlist"
            || shelf.id.trim().is_empty()
            || shelf.name.trim().is_empty()
        {
            continue;
        }
        let group = shelf.group.trim();
        if !group.is_empty() && group != "创建的歌单" {
            continue;
        }
        let Some(&(rank, source_name)) = eligible.get(shelf.source.as_str()) else {
            continue;
        };
        rows.push((
            rank,
            idx,
            CloudPlaylistEntry {
                name: shelf.name.clone(),
                source_name: source_name.to_owned(),
                track_count: shelf.track_count,
            },
        ));
    }
    rows.sort_by_key(|(rank, idx, _)| (*rank, *idx));
    rows.into_iter().map(|(_, _, entry)| entry).collect()
}

/// 计算「加入歌单」弹窗理想高度：同时涵盖新建键、本机歌单与云端自建歌单分区并夹紧在视口内。
pub(super) fn add_panel_height(m: &Model, track_idx: usize, viewport_h: f32) -> f32 {
    let cloud = matching_cloud_created_playlists(m, track_idx);
    let mut h = 135. + m.media.playlists.len() as f32 * 39.;
    if !cloud.is_empty() {
        h += 34. + cloud.len() as f32 * 40.;
    }
    h.min((viewport_h - 110.).max(180.))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_menu_ops_body(
    p: &Paint,
    m: &mut Model,
    panel: Panel,
    r: Rect,
    x: f32,
    w: f32,
    t: &mut f32,
    start: f32,
) -> Result<()> {
    if let Panel::Add(i) = panel {
        let light = m.light;
        let (fg, fg_a) = glass::ink(light, false);
        let (sub, sub_a) = glass::ink(light, true);
        if *t + 35. > start && *t < r.bottom {
            label(p, m, rect(x, *t, w, 32.), "＋  新建本地歌单", Cmd::Input(Edit::Create))?;
        }
        *t += 39.;
        for j in 0..m.media.playlists.len() {
            let row = rect(x, *t, w, 34.);
            if row.bottom > start && row.top < r.bottom {
                let name = m.media.playlists[j].name.clone();
                let count_label = format!("{} 首", m.media.playlists[j].tracks.len());
                let action = Action::Do(Cmd::Add(j, i));
                let (face, hover, press) = m.effect(Kind::Row, action, row);
                p.fill(
                    face,
                    10.,
                    fg,
                    0.055 + hover * 0.06 + press * 0.08,
                );
                p.text(
                    &name,
                    rect(face.left + 12., face.top, (w - 76.).max(1.), 34.),
                    12.5,
                    Text,
                    fg,
                    fg_a,
                )?;
                p.text(
                    &count_label,
                    rect(face.right - 56., face.top, 46., 34.),
                    11.,
                    Center,
                    sub,
                    sub_a,
                )?;
                m.register(row, action);
            }
            *t += 39.;
        }
        let cloud = matching_cloud_created_playlists(m, i);
        if !cloud.is_empty() {
            if *t + 26. > start && *t < r.bottom {
                p.fill(rect(x, *t + 4., w, 0.7), 0., fg, if light { 0.08 } else { 0.12 });
                p.text(
                    &format!("云端创建的歌单（{}）· 只读同步", cloud.len()),
                    rect(x + 2., *t + 10., w - 4., 18.),
                    11.,
                    Bold,
                    sub,
                    sub_a,
                )?;
            }
            *t += 32.;
            for entry in cloud {
                let row = rect(x, *t, w, 34.);
                if row.bottom > start && row.top < r.bottom {
                    let action = Action::Do(Cmd::CloudPlaylistReadOnly);
                    let (face, hover, _) = m.effect(Kind::Row, action, row);
                    p.fill(face, 10., fg, 0.035 + hover * 0.04);
                    let badge = match entry.track_count.filter(|&n| n > 0) {
                        Some(n) => format!("{n} 首 · 只读"),
                        None => format!("{} · 只读", entry.source_name),
                    };
                    let badge_w = (badge.chars().count() as f32 * 8.2 + 12.).min(108.);
                    p.text(
                        &entry.name,
                        rect(face.left + 12., face.top, (w - badge_w - 20.).max(1.), 34.),
                        12.5,
                        Text,
                        fg,
                        fg_a * 0.74,
                    )?;
                    p.text(
                        &badge,
                        rect(face.right - badge_w - 8., face.top, badge_w, 34.),
                        10.5,
                        Center,
                        sub,
                        sub_a * 0.85,
                    )?;
                    m.register(row, action);
                }
                *t += 39.;
            }
        }
        return Ok(());
    }
    let mut ops: Vec<(String, Cmd)> = vec![];
    if panel == Panel::Sleep {
        for n in [15, 30, 45, 60, 90] {
            ops.push((format!("{n} 分钟后停止"), Cmd::Sleep(n)));
        }
        ops.push((
            format!("取消定时  ·  剩余 {} 分钟", m.media.sleep_left()),
            Cmd::Sleep(0),
        ));
    }
    for (s, c) in ops {
        if *t + 35. > start && *t < r.bottom {
            label(p, m, rect(x, *t, w, 32.), &s, c)?;
        }
        *t += 39.;
    }
    Ok(())
}
