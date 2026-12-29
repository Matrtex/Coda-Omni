// 紧凑菜单按当前来源能力生成条目，绘制和键盘使用同一顺序。
use super::platform_menu::{anchored, can_set_primary, has_native_addon_toggle};
use super::*;
use crate::pages::index;

pub(super) fn compact(w: f32, h: f32, anchor: Rect, width: f32, height: f32) -> Rect {
    let r = anchored(w, h, anchor, width, height);
    let height = height.min(h - 24.);
    let y = if r.top > anchor.top {
        r.top
    } else {
        r.bottom - height
    };
    rect(
        r.left,
        y.clamp(12., (h - height - 12.).max(12.)),
        width,
        height,
    )
}
pub(super) fn source_items(m: &Model, i: usize) -> Vec<(&'static str, Cmd)> {
    let p = &m.online.plugins[i];
    let mut v = Vec::new();
    if can_set_primary(m, i) {
        v.push(("设为主音源", Cmd::SetPrimarySource(i)));
    }
    if p.enabled {
        if m.online.plugins[..i].iter().any(|p| p.enabled && !p.lx) {
            v.push(("上移", Cmd::MoveSource(i, -1)));
        }
        if m.online.plugins[i + 1..].iter().any(|p| p.enabled && !p.lx) {
            v.push(("下移", Cmd::MoveSource(i, 1)));
        }
        if p.levels.len() > 1 {
            v.push(("优先音质", Cmd::PlatformQuality(i)));
        }
        if has_native_addon_toggle(m, i) {
            v.push((
                if p.native_addon_approved {
                    "停用原生扩展…"
                } else {
                    "启用原生扩展…"
                },
                Cmd::Pop(Panel::NativeAddon(i)),
            ));
        }
        if p.logged_in {
            v.push(("退出登录…", Cmd::Pop(Panel::Logout(i))));
        }
    }
    v.push((
        if p.enabled {
            "停用平台"
        } else {
            "启用平台"
        },
        Cmd::Enable(i),
    ));
    v.push(("卸载插件…", Cmd::Pop(Panel::RemovePlugin(i))));
    v
}
impl Scene {
    pub(super) fn index_menu(&self, m: &mut Model, i: usize, r: Rect, panel: Panel) -> Result<()> {
        let c = ink(m);
        let scale = panel == Panel::ScaleMenu;
        let items = if scale {
            crate::ui_scale::OPTIONS
                .iter()
                .map(|&(n, t)| (t, Cmd::UiScale(n)))
                .collect::<Vec<_>>()
        } else {
            let p = &m.online.plugins[i];
            let (url, name, version) = (p.icon.clone(), p.name.clone(), p.version_badge());
            index::mark(&self.p, m, r.left + 16., r.top + 20., "SOURCE / INDEX")?;
            self.platform_logo(m, &url, &name, rect(r.left + 16., r.top + 36., 30., 30.))?;
            self.p.text(
                &name,
                rect(r.left + 56., r.top + 36., 120., 30.),
                15.,
                Semi,
                c,
                1.,
            )?;
            index::right(
                &self.p,
                &version,
                rect(r.right - 86., r.top + 36., 70., 30.),
                11.5,
                Mono,
                index::muted(m),
            )?;
            self.p.fill(
                rect(r.left + 16., r.top + 73., r.right - r.left - 32., 0.5),
                0.,
                c,
                0.08,
            );
            source_items(m, i)
        };
        let mut y = r.top + if scale { 6. } else { 76. };
        for (label, cmd) in items {
            let row = rect(r.left + 7., y, r.right - r.left - 14., 32.);
            let a = Action::Do(cmd);
            m.register(row, a);
            let (_, h, d) = m.effect(Kind::Row, a, row);
            self.p.fill(row, 9., c, 0.045 * h + 0.045 * d);
            let tint = if matches!(cmd, Cmd::Pop(Panel::RemovePlugin(_))) {
                index::red(m)
            } else {
                c
            };
            self.p.text(
                label,
                Rect {
                    left: row.left + 11.,
                    right: row.right - 30.,
                    ..row
                },
                13.5,
                Text,
                tint,
                1.,
            )?;
            if cmd == Cmd::UiScale(m.shell.prefs.ui_scale) {
                crate::glyphs::draw_checkmark(
                    &self.p.dc,
                    rect(row.right - 24., y + 11., 12., 10.),
                    rgba(index::red(m), 1.),
                )?;
            } else if let Cmd::PlatformQuality(i) = cmd {
                let p = &m.online.plugins[i];
                let value =
                    crate::pages::hub::selected(p, m.shell.prefs.platform_qualities.get(&p.id))
                        .map_or("最高可用", |j| {
                            crate::stage::localized_quality_label(
                                &p.levels[j].id,
                                &p.levels[j].label,
                            )
                        });
                index::right(
                    &self.p,
                    value,
                    rect(row.right - 143., y, 116., 32.),
                    12.5,
                    Text,
                    index::muted(m),
                )?;
                self.p.text(
                    "\u{e76c}",
                    rect(row.right - 23., y, 16., 32.),
                    10.,
                    Icon,
                    c,
                    0.6,
                )?;
            }
            y += 32.;
        }
        Ok(())
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn index_confirmation(
    p: &Paint,
    m: &mut Model,
    panel: Panel,
    x: f32,
    w: f32,
    t: f32,
    c: u32,
) -> Result<()> {
    let name = m
        .online
        .plugins
        .iter()
        .find(|p| Some(&p.id) == m.shell.editing_source.as_ref())
        .map_or("当前平台", |p| p.name.as_str());
    let (info, cmd, verb) = match panel {
        Panel::ClearCache => (
            "删除已缓存的音轨，保留本地音乐和歌单。".into(),
            Cmd::AudioCacheClear,
            "清空缓存",
        ),
        Panel::Logout(i) => (
            format!("退出「{name}」后需重新登录才能同步账号。"),
            Cmd::Auth(i),
            "退出登录",
        ),
        Panel::RemovePlugin(i) if m.shell.remove_target.as_ref().is_some_and(|(_, lx)| *lx) => (
            "将移除本机保存的 LX 脚本，原始文件会保留。".into(),
            Cmd::Uninstall(i),
            "删除",
        ),
        Panel::RemovePlugin(i) => (
            format!("卸载「{name}」后将移除该插件提供的全部音源。"),
            Cmd::Uninstall(i),
            "卸载",
        ),
        _ => return Ok(()),
    };
    p.wrapped(&info, rect(x, t, w, 44.), 13., c, 0.74)?;
    for (j, (text, action)) in [("取消", Cmd::Dismiss), (verb, cmd)]
        .into_iter()
        .enumerate()
    {
        let r = rect(x + j as f32 * w * 0.5, t + 51., w * 0.5, 34.);
        let a = Action::Do(action);
        m.register(r, a);
        let (_, h, d) = m.effect(Kind::Row, a, r);
        p.fill(r, 9., c, 0.04 * h + 0.04 * d);
        p.text(
            text,
            r,
            14.,
            Center,
            if j == 0 {
                c
            } else {
                crate::pages::index::red(m)
            },
            1.,
        )?;
    }
    Ok(())
}
