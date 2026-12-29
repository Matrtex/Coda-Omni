// 已安装平台分组列表行绘制：提供 ↑/↓ 调序、★ 主音源置顶、内联音质胶囊与账号快捷操作。
use super::*;
use crate::online::Plugin;

const INSTALLED_ROW_H: f32 = 58.;
const STAR_DARK: u32 = 0xffb340;
const STAR_LIGHT: u32 = 0xd97706;

pub(crate) fn selected(p: &Plugin, preference: Option<&String>) -> Option<usize> {
    let id = preference?;
    p.levels
        .iter()
        .position(|q| q.id == *id && q.available && q.selectable)
}

fn star_color(light: bool) -> u32 {
    if light {
        STAR_LIGHT
    } else {
        STAR_DARK
    }
}

fn has_native_addon_warning(plugin: &Plugin) -> bool {
    plugin.enabled && plugin.has_native_addon && !plugin.native_addon_error.is_empty()
}

fn status(plugin: &Plugin) -> String {
    if !plugin.enabled {
        "已停用".into()
    } else if has_native_addon_warning(plugin) {
        crate::signin::NATIVE_ADDON_TAMPER_NOTICE.into()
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
    pub(super) fn installed_group(&mut self, m: &mut Model, top: f32, w: f32) -> Result<f32> {
        let count = m.online.plugins.iter().take_while(|p| !p.lx).count();
        let total_h = count as f32 * INSTALLED_ROW_H;
        let end = top + total_h;
        if end < 0. || top > self.h {
            return Ok(end);
        }
        water_card(&self.p, m, rect(X, top, w, total_h), 16.)?;
        let active_count = m.online.active_source_count();
        let primary_id = m.online.primary_source_id().map(str::to_owned);
        let c = ink(m);
        let div_alpha = if m.light { 0.065 } else { 0.075 };
        for i in 0..count {
            let row_y = top + i as f32 * INSTALLED_ROW_H;
            if row_y + INSTALLED_ROW_H < 0. || row_y > self.h {
                continue;
            }
            if i > 0 {
                self.p.fill(
                    rect(X + 14., row_y, (w - 28.).max(1.), 0.6),
                    0.,
                    c,
                    div_alpha,
                );
            }
            self.installed_row(m, i, row_y, w, active_count, primary_id.as_deref())?;
        }
        Ok(end)
    }

    fn reorder_button(
        &self,
        m: &mut Model,
        r: Rect,
        glyph: &str,
        cmd: Option<Cmd>,
        c: u32,
    ) -> Result<()> {
        if let Some(cmd) = cmd {
            let act = Action::Do(cmd);
            let (face, h, d) = m.effect(crate::interactions::Kind::Button, act, r);
            if h > 0.001 || d > 0.001 {
                self.p.fill(face, 5.5, c, 0.075 * h + 0.07 * d);
            }
            self.p.text(glyph, face, 9., Icon, c, 0.48 + 0.44 * h)?;
            m.register(r, act);
        } else {
            self.p.text(glyph, r, 9., Icon, c, 0.16)?;
        }
        Ok(())
    }

    fn installed_row(
        &mut self,
        m: &mut Model,
        i: usize,
        row_y: f32,
        w: f32,
        active_count: usize,
        primary_id: Option<&str>,
    ) -> Result<()> {
        let c = ink(m);
        let star = star_color(m.light);
        let p = &m.online.plugins[i];
        let is_active = p.enabled && !p.lx;
        let is_primary = is_active && primary_id == Some(p.id.as_str());
        let picked = m.shell.editing_source.as_ref() == Some(&p.id);
        let auth = p.enabled && (p.logged_in || p.can_login);
        let quality = is_active && p.levels.len() > 1 && p.levels.iter().any(|q| q.selectable);
        let level = selected(p, m.shell.prefs.platform_qualities.get(&p.id)).map_or_else(
            || "最高可用".to_string(),
            |idx| {
                let level = &p.levels[idx];
                crate::stage::localized_quality_label(&level.id, &level.label).to_owned()
            },
        );
        let (name, version, mut logo, detail) =
            (p.name.clone(), p.version_badge(), p.icon.clone(), status(p));
        if logo.is_empty() {
            if let Some(entry) = m.online.catalog.iter().find(|entry| p.belongs_to(entry)) {
                logo.clone_from(&entry.icon);
            }
        }
        let (avatar, logged, enabled, native_warn) = (
            p.avatar.clone(),
            p.logged_in,
            p.enabled,
            has_native_addon_warning(p),
        );
        let cy = row_y + INSTALLED_ROW_H * 0.5;

        let logo_x = if active_count > 0 { X + 70. } else { X + 16. };
        if is_active {
            self.reorder_button(
                m,
                rect(X + 12., cy - 19., 22., 18.),
                "\u{e70e}",
                (i > 0).then_some(Cmd::MoveSource(i, -1)),
                c,
            )?;
            self.reorder_button(
                m,
                rect(X + 12., cy + 1., 22., 18.),
                "\u{e70d}",
                (i + 1 < active_count).then_some(Cmd::MoveSource(i, 1)),
                c,
            )?;
            let star_r = rect(X + 38., cy - 12., 24., 24.);
            if is_primary {
                self.p
                    .fill(star_r, 12., star, if m.light { 0.13 } else { 0.16 });
                self.p.text("\u{e735}", star_r, 12.5, Icon, star, 0.96)?;
            } else {
                let act = Action::Do(Cmd::SetPrimarySource(i));
                let (face, h, d) = m.effect(crate::interactions::Kind::Circle, act, star_r);
                if h > 0.001 || d > 0.001 {
                    self.p
                        .fill(face, 12., star, (0.14 * h + 0.08 * d).min(0.24));
                }
                self.p.text(
                    if h > 0.35 { "\u{e735}" } else { "\u{e734}" },
                    face,
                    12.5,
                    Icon,
                    if h > 0.35 { star } else { c },
                    if h > 0.35 { 0.92 } else { 0.36 },
                )?;
                m.register(star_r, act);
            }
        } else if active_count > 0 {
            self.p.fill(rect(X + 47., cy - 3., 6., 6.), 3., c, 0.22);
        }

        let mut right = X + w - if w < 540. { 12. } else { 16. };
        let more = rect(right - 28., cy - 14., 28., 28.);
        let a = Action::Do(Cmd::PlatformActions(i));
        let open = picked && m.shell.panel == Some(Panel::PlatformActions);
        if open {
            m.shell.platform_anchor = Some(more);
        }
        let (face, h, d) = m.effect(crate::interactions::Kind::Circle, a, more);
        self.p.fill(
            face,
            14.,
            c,
            if open {
                0.13
            } else {
                0.045 + 0.065 * h + 0.05 * d
            },
        );
        let scale = (face.right - face.left) / 28.;
        for k in [-1., 0., 1.] {
            let x = (face.left + face.right) * 0.5 + 4.4 * k * scale;
            self.p.fill(
                rect(
                    x - 1.15 * scale,
                    cy - 1.15 * scale,
                    2.3 * scale,
                    2.3 * scale,
                ),
                1.5,
                c,
                0.82,
            );
        }
        m.register(more, a);
        right = more.left - 8.;

        if auth || !enabled {
            let btn_w = if !enabled {
                56.
            } else if logged {
                if w >= 660. { 62. } else { 54. }
            } else {
                58.
            };
            let r = rect(right - btn_w, cy - 14., btn_w, 28.);
            if !enabled {
                label(&self.p, m, r, "启用", Cmd::Enable(i))?;
            } else if logged {
                label(&self.p, m, r, "退出", Cmd::Auth(i))?;
            } else {
                primary(&self.p, m, r, "登录", Cmd::Auth(i))?;
            }
            right = r.left - 8.;
        }

        if quality {
            let q_w = if w < 580. { 94. } else { 114. };
            let r = rect(right - q_w, cy - 14., q_w, 28.);
            let action = Action::Do(Cmd::PlatformQuality(i));
            let open = picked && m.shell.panel == Some(Panel::PlatformQuality);
            if open {
                m.shell.platform_anchor = Some(r);
            }
            let (face, h, d) = m.effect(crate::interactions::Kind::Glass, action, r);
            self.p.fill(
                face,
                14.,
                c,
                if open {
                    0.115
                } else {
                    0.045 + 0.045 * h + 0.04 * d
                },
            );
            self.p.edge(face, 14., c, 0.075 + 0.055 * h);
            self.p.text(
                &level,
                rect(face.left + 11., face.top, q_w - 30., 28.),
                11.5,
                Bold,
                c,
                0.92,
            )?;
            self.p.text(
                if open { "\u{e70e}" } else { "chevronDown" },
                rect(face.right - 22., face.top, 14., 28.),
                10.,
                Icon,
                c,
                0.62,
            )?;
            m.register(r, action);
            right = r.left - 10.;
        }

        self.platform_logo(m, &logo, &name, rect(logo_x, cy - 18., 36., 36.))?;
        let mut left = logo_x + 46.;
        self.row_title(
            &name,
            &version,
            is_primary,
            is_active.then_some(i + 1),
            rect(left, row_y + 9., (right - left - 4.).max(24.), 21.),
            c,
            m.light,
        )?;
        let warn_col = if m.light { 0xcc2539 } else { 0xff606e };
        if native_warn {
            self.p.fill(rect(left, row_y + 37.5, 5., 5.), 2.5, warn_col, 0.96);
            left += 10.;
        } else if logged && enabled {
            let r = rect(left, row_y + 33., 14., 14.);
            let id = self.p.queue_remote_sized(
                &mut m.online,
                &avatar,
                crate::online::CoverSize::Thumb160,
            );
            if !avatar.is_empty() && self.p.albums.bitmap(id, false).is_some() {
                self.p.image(id, r, 7., false, 1.)?;
                left += 19.;
            } else {
                self.p.fill(rect(left, row_y + 37., 6., 6.), 3., 0x38bc7a, 1.);
                left += 11.;
            }
        } else {
            self.p.fill(rect(left, row_y + 37.5, 5., 5.), 2.5, c, 0.28);
            left += 10.;
        }
        self.p.text(
            &detail,
            rect(left, row_y + 30., (right - left - 4.).max(10.), 20.),
            11.5,
            Text,
            if native_warn { warn_col } else { c },
            if native_warn {
                0.95
            } else if enabled {
                0.62
            } else {
                0.45
            },
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn row_title(
        &self,
        name: &str,
        version: &str,
        is_primary: bool,
        rank: Option<usize>,
        r: Rect,
        c: u32,
        light: bool,
    ) -> Result<()> {
        let width = (r.right - r.left).max(10.);
        let badge_w = if is_primary {
            46.
        } else if rank.is_some() {
            24.
        } else {
            0.
        };
        let ver_w = if version.is_empty() {
            0.
        } else {
            (self.p.measure_width(version, 10.5, Text).ceil() + 4.).min(width * 0.34)
        };
        let reserve = badge_w + if badge_w > 0. { 6. } else { 0. } + ver_w;
        let name_w = (self.p.measure_width(name, 13.5, Bold).ceil() + 2.)
            .min((width - reserve).max(width * 0.56));
        self.p
            .text(name, rect(r.left, r.top, name_w, 21.), 13.5, Bold, c, 0.96)?;
        let mut cur = r.left + name_w + 6.;
        if is_primary && cur + 42. <= r.right {
            let star = star_color(light);
            let pill = rect(cur, r.top + 2., 42., 17.);
            self.p
                .fill(pill, 8.5, star, if light { 0.13 } else { 0.16 });
            self.p.text("主音源", pill, 10., CenterBold, star, 0.98)?;
            cur = pill.right + 6.;
        } else if let Some(n) = rank.filter(|_| cur + 20. <= r.right) {
            self.p.text(
                &format!("#{n}"),
                rect(cur, r.top + 1., 22., 20.),
                10.5,
                Bold,
                c,
                0.46,
            )?;
            cur += 24.;
        }
        if !version.is_empty() && cur + 24. <= r.right {
            self.p.text(
                version,
                rect(cur, r.top + 1., (r.right - cur).max(1.), 20.),
                10.5,
                Text,
                c,
                0.42,
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::Plugin;

    #[test]
    fn installed_row_hides_permanent_native_button_and_only_warns_on_integrity_error() {
        let mut normal = Plugin::default();
        normal.id = "demo-native".into();
        normal.name = "原生扩展源".into();
        normal.enabled = true;
        normal.installed = true;
        normal.has_native_addon = true;
        normal.native_addon_approved = true;
        normal.logged_in = true;
        normal.nickname = "听友".into();
        assert!(!has_native_addon_warning(&normal));
        assert_eq!(status(&normal), "听友");

        // 即使未登录或显式停用原生扩展（无哈希篡改），也不显示篡改告警文案。
        normal.native_addon_approved = false;
        assert!(!has_native_addon_warning(&normal));
        assert_eq!(status(&normal), "听友");

        // 磁盘哈希校验失败/篡改时，展示明确重装告警。
        normal.native_addon_error = crate::signin::NATIVE_ADDON_TAMPER_NOTICE.into();
        assert!(has_native_addon_warning(&normal));
        assert_eq!(status(&normal), "原生扩展校验失败，请重新安装插件");

        // 确认平台卡片行生产代码不再渲染常驻「启用原生扩展」按钮（防止误回归）。
        let prod = include_str!("rows.rs").split("#[cfg(test)]").next().unwrap_or("");
        assert!(!prod.contains("Panel::NativeAddon") && !prod.contains("启用原生"));
    }
}
