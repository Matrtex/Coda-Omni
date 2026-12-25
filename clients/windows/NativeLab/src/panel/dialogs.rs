// 退出确认、插件免责声明与曲目/歌单/定时菜单等居中浮层内容绘制。
use crate::{
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    widgets::label,
};
use windows::core::Result;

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
    let mut ops: Vec<(String, Cmd)> = vec![];
    match panel {
        Panel::Track(i) => {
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
                    ("加入歌单", Cmd::Pop(Panel::Add(i))),
                    ("查看歌手", Cmd::Go(Page::Artist(i))),
                    ("查看专辑", Cmd::Go(Page::Album(i))),
                ]
                .map(|(n, c)| (n.to_string(), c)),
            );
            if let Page::Playlist(pl) = m.page {
                ops.push(("从歌单移除".into(), Cmd::RemoveFrom(pl, i)));
            }
        }
        Panel::Add(i) => {
            ops.push(("新建歌单".into(), Cmd::Input(Edit::Create)));
            for (j, l) in m.media.playlists.iter().enumerate() {
                ops.push((l.name.clone(), Cmd::Add(j, i)));
            }
        }
        Panel::Sleep => {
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
        if *t + 35. > start && *t < r.bottom {
            label(p, m, rect(x, *t, w, 32.), &s, c)?;
        }
        *t += 39.;
    }
    Ok(())
}
