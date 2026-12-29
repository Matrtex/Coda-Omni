// 来源行保留一个主要操作和更多菜单，拖拽中的浮动行最后绘制。
use super::*;
use crate::interactions::Kind;
use crate::online::Plugin;
pub(crate) fn selected(p: &Plugin, preference: Option<&String>) -> Option<usize> {
    let id = preference?;
    p.levels
        .iter()
        .position(|q| q.id == *id && q.available && q.selectable)
}

fn status(plugin: &Plugin) -> String {
    if !plugin.enabled {
        "已停用".into()
    } else if plugin.logged_in {
        let who = if plugin.nickname.is_empty() {
            "已登录"
        } else {
            &plugin.nickname
        };
        if plugin.membership.is_empty() {
            who.into()
        } else {
            format!("{who} · {}", plugin.membership)
        }
    } else if plugin.methods().contains(&crate::signin::Method::Website) {
        "应用未登录 · 官网登录仅在浏览器生效".into()
    } else if plugin.can_login {
        if plugin.methods().len() == 1 {
            plugin.auth_hint()
        } else {
            "未登录 · 点击登录同步歌单".into()
        }
    } else if plugin.player_origin.is_some() {
        "未登录 · 可在官方播放器中登录".into()
    } else {
        plugin.description.clone()
    }
}

impl Scene {
    pub(super) fn installed_group(
        &mut self,
        m: &mut Model,
        top: f32,
        w: f32,
        enabled: bool,
    ) -> Result<f32> {
        let mut rows: Vec<_> = m
            .online
            .plugins
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lx && p.enabled == enabled)
            .map(|(i, _)| i)
            .collect();
        let end = top + rows.len() as f32 * 64.;
        if end < 0. || top > self.h {
            return Ok(end);
        }
        self.p
            .fill(rect(X, top, w, end - top), 16., index::paper(m), 1.);
        let drag = m
            .shell
            .index
            .drag
            .as_ref()
            .filter(|_| enabled)
            .and_then(|d| d.preview(&mut rows, m));
        for (n, i) in rows.into_iter().enumerate() {
            let y = top + n as f32 * 64.;
            if y + 64. < 0. || y > self.h {
                continue;
            }
            if n > 0 {
                self.draw_card_divider(m, X + 108., w - 128., y);
            }
            if drag.is_some_and(|d| d.0 == i) {
                continue;
            }
            self.source_row(m, i, y, w)?;
        }
        if let Some((i, offset)) = drag {
            let r = rect(X + 3., top + offset, w - 6., 64.);
            self.p.fill(r, 14., index::paper(m), 1.);
            self.p.fill(r, 14., index::red(m), 0.08);
            self.p.edge(r, 14., index::red(m), 0.38);
            self.source_row(m, i, top + offset, w)?;
        }
        Ok(end)
    }
    fn source_row(&self, m: &mut Model, i: usize, y: f32, w: f32) -> Result<()> {
        let p = &m.online.plugins[i];
        let primary = p.enabled && m.online.primary_source_id() == Some(p.id.as_str());
        let picked = m.shell.editing_source.as_ref() == Some(&p.id);
        let login = p.enabled && p.can_login && !p.logged_in;
        let enabled = p.enabled;
        let quality = p.levels.len() > 1;
        let level = selected(p, m.shell.prefs.platform_qualities.get(&p.id))
            .map_or("最高可用", |j| {
                let q = &p.levels[j];
                crate::stage::localized_quality_label(&q.id, &q.label)
            })
            .to_owned();
        let (name, detail) = (p.name.clone(), status(p));
        let mut logo = p.icon.clone();
        if logo.is_empty() {
            if let Some(entry) = m.online.catalog.iter().find(|e| p.belongs_to(e)) {
                logo.clone_from(&entry.icon);
            }
        }
        let end = X + w;
        let cy = y + 32.;
        let c = ink(m);
        let muted = index::muted(m);
        if enabled {
            let a = Action::Do(Cmd::SourceHandle(i));
            let r = rect(X + 9., cy - 19., 38., 38.);
            m.register(r, a);
            let (_, h, d) = m.effect(Kind::Row, a, r);
            self.p.fill(r, 10., c, h * 0.04 + d * 0.04);
            for delta in [-4., 0., 4.] {
                self.p.fill(
                    rect(X + 20., cy + delta - 0.85, 16., 1.7),
                    0.85,
                    muted,
                    0.60 + 0.4 * h,
                );
            }
        }
        let lx = X + if enabled { 54. } else { 20. };
        self.platform_logo(m, &logo, &name, rect(lx, cy - 18., 36., 36.))?;
        let x = lx + 52.;
        let more = rect(end - 50., cy - 16., 32., 32.);
        let mut right = more.left - 10.;
        if !enabled || login {
            right -= 62.;
            self.index_action(
                m,
                rect(right, cy - 15., 62., 30.),
                if login { "登录" } else { "启用" },
                if login { Cmd::Auth(i) } else { Cmd::Enable(i) },
                true,
                false,
            )?;
        } else if quality {
            right -= 122.;
            let r = rect(right, cy - 16., 122., 32.);
            let a = Action::Do(Cmd::PlatformQuality(i));
            m.register(r, a);
            if picked && m.shell.panel == Some(Panel::PlatformQuality) {
                m.shell.platform_anchor = Some(r);
            }
            let (_, h, d) = m.effect(Kind::Row, a, r);
            self.p.fill(r, 9., c, h * 0.04 + d * 0.04);
            index::right(
                &self.p,
                &level,
                Rect {
                    right: r.right - 23.,
                    ..r
                },
                13.5,
                Text,
                muted,
            )?;
            self.p.text(
                "\u{e70d}",
                rect(r.right - 19., r.top, 15., 32.),
                11.,
                Icon,
                muted,
                1.,
            )?;
        }
        let tw = right - x - 10.;
        self.p
            .text(&name, rect(x, y + 10., tw, 23.), 15.5, Semi, c, 1.)?;
        let dx = if primary {
            self.p
                .fill(rect(x, y + 41., 5., 5.), 2.5, index::red(m), 1.);
            self.p.text(
                "主音源",
                rect(x + 11., y + 33., 48., 20.),
                12.5,
                Text,
                c,
                1.,
            )?;
            62.
        } else {
            0.
        };
        self.p.text(
            &detail,
            rect(x + dx, y + 33., tw - dx, 20.),
            12.5,
            Text,
            muted,
            1.,
        )?;
        let a = Action::Do(Cmd::PlatformActions(i));
        m.register(more, a);
        let open = picked && m.shell.panel == Some(Panel::PlatformActions);
        if open || (picked && m.shell.panel == Some(Panel::PlatformQuality) && (login || !quality))
        {
            m.shell.platform_anchor = Some(more);
        }
        let (_, h, d) = m.effect(Kind::Circle, a, more);
        self.p
            .fill(more, 16., c, if open { 0.10 } else { h * 0.04 + d * 0.04 });
        for j in [-1., 0., 1.] {
            self.p.fill(
                rect(more.left + 14.7 + 5. * j, cy - 1.3, 2.6, 2.6),
                1.3,
                c,
                0.78,
            );
        }
        Ok(())
    }
}
