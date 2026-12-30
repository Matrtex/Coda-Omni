// 音乐平台唱片内页：按优先级浏览、折叠停用组与管理可用插件。
mod drag;
mod lx;
mod rows;
use super::*;
pub(crate) use drag::SourceDrag;
pub(crate) use rows::selected;

pub(super) fn resolve_plugin_logo_url(
    online: &crate::online::Online,
    p: &crate::online::Plugin,
) -> String {
    if !p.icon.is_empty() {
        return p.icon.clone();
    }
    if p.installed
        && !p.lx
        && !p.package.is_empty()
        && !p.package.contains(['/', '\\', '#', '?', '%'])
    {
        let local = format!("/api/plugins/{}/icon", p.package);
        if !online.cover_failed(&local) {
            return local;
        }
    }
    online
        .catalog
        .iter()
        .find(|e| p.belongs_to(e) && !e.icon.is_empty())
        .map(|e| e.icon.clone())
        .unwrap_or_default()
}

impl Scene {
    pub(crate) fn source_page(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = self.w - X - 36.;
        let end = X + w;
        m.shell.platform_anchor = None;
        self.index_title(m, top, "音乐平台", "Platforms")?;
        let check_w = self.index_action_width("检查更新");
        self.index_action(
            m,
            rect(end - check_w, top + 6., check_w, 30.),
            "检查更新",
            Cmd::Refresh,
            false,
            false,
        )?;
        let mut t = top + 52.;
        if let Some((banner_msg, is_failed)) = m
            .online
            .force_update_banner()
            .map(|(s, f)| (s.to_string(), f))
        {
            let r = rect(X, t, w, 46.);
            let tint = if is_failed { 0xfa2d48 } else { 0x3b82f6 };
            self.p
                .fill(r, 14., tint, if m.light { 0.12 } else { 0.20 });
            self.p.edge(r, 14., tint, 0.35);
            let text_w = if is_failed {
                (w - 138.).max(40.)
            } else {
                (w - 32.).max(40.)
            };
            self.p.text(
                &banner_msg,
                rect(X + 14., t, text_w, 46.),
                12.5,
                Bold,
                ink(m),
                0.94,
            )?;
            if is_failed {
                self.index_action(
                    m,
                    rect(end - 116., t + 9., 68., 28.),
                    "重试",
                    Cmd::RetryForceUpdate,
                    true,
                    false,
                )?;
                crate::view::button(
                    &self.p,
                    m,
                    Action::Do(Cmd::DismissForceUpdateBanner),
                    rect(end - 40., t + 9., 28., 28.),
                    "\u{e711}",
                    ink(m),
                    11.,
                )?;
            }
            t += 58.;
        }
        let count = m.online.active_source_count();
        let mut group = 1;
        if count > 0 {
            self.group_title(m, t, group, "已启用", &format!("{count} SOURCES"))?;
            group += 1;
            t = self.installed_group(m, t + 31., w, true)?;
            self.p.text(
                "拖动把手调整播放优先级，首位为主音源。",
                rect(X + 20., t + 6., w - 40., 22.),
                12.5,
                Text,
                index::muted(m),
                1.,
            )?;
            t += 42.;
        }
        let disabled: Vec<_> = m
            .online
            .plugins
            .iter()
            .filter(|p| !p.lx && !p.enabled)
            .map(|p| (resolve_plugin_logo_url(&m.online, p), p.name.clone()))
            .collect();
        if !disabled.is_empty() {
            let hit = rect(X, t, w, 52.);
            let a = Action::Do(Cmd::ToggleDisabled);
            m.register(hit, a);
            let (_, h, d) = m.effect(crate::interactions::Kind::Row, a, hit);
            self.p.fill(hit, index::GROUP_RADIUS, index::paper(m), 1.);
            index::row_feedback(&self.p, hit, hit, ink(m), 0.04 * h + 0.04 * d);
            let mut x = X + 20.;
            for (url, name) in disabled.iter().take(4) {
                self.p
                    .fill(rect(x - 1., t + 12., 28., 28.), 8., index::paper(m), 1.);
                self.platform_logo_alpha(m, url, name, rect(x, t + 13., 26., 26.), 0.78)?;
                x += 21.;
            }
            self.p
                .text("已停用", rect(x + 17., t, 112., 52.), 15., Text, ink(m), 1.)?;
            index::right(
                &self.p,
                &format!("{} 个平台", disabled.len()),
                rect(end - 150., t, 110., 52.),
                13.,
                Text,
                index::muted(m),
            )?;
            self.p.text(
                if m.shell.index.expanded {
                    "\u{e70e}"
                } else {
                    "\u{e76c}"
                },
                rect(end - 34., t, 18., 52.),
                11.,
                Icon,
                index::muted(m),
                1.,
            )?;
            t += 52.;
            if m.shell.index.expanded {
                t = self.installed_group(m, t + 6., w, false)?;
            }
            t += 24.;
        }
        let mut seen = std::collections::HashSet::new();
        let avail: Vec<_> = m
            .online
            .catalog
            .iter()
            .enumerate()
            .filter(|(_, p)| (!p.installed || p.update) && seen.insert(&p.id))
            .map(|(i, _)| i)
            .collect();
        if !avail.is_empty() {
            self.group_title(m, t, group, "可用平台", &format!("{} PLUGINS", avail.len()))?;
            t += 31.;
            self.p.fill(
                rect(X, t, w, 64. * avail.len() as f32),
                16.,
                index::paper(m),
                1.,
            );
            for (n, i) in avail.into_iter().enumerate() {
                let y = t;
                t += 64.;
                if y + 64. < 0. || y > self.h {
                    continue;
                }
                let p = &m.online.catalog[i];
                let (name, url, desc) = (p.name.clone(), p.icon.clone(), p.description.clone());
                let busy = m.online.installing.contains(&p.id);
                let title = if busy {
                    "获取中…"
                } else if m.online.failed_installs.contains(&p.id) {
                    "重试"
                } else if p.update {
                    "更新"
                } else {
                    "获取"
                };
                if n > 0 {
                    self.draw_card_divider(m, X + 74., w - 94., y);
                }
                self.platform_logo(m, &url, &name, rect(X + 20., y + 14., 36., 36.))?;
                self.p.text(
                    &name,
                    rect(X + 74., y + 10., w - 188., 23.),
                    15.5,
                    Semi,
                    ink(m),
                    1.,
                )?;
                self.p.text(
                    &desc,
                    rect(X + 74., y + 33., w - 188., 20.),
                    12.5,
                    Text,
                    index::muted(m),
                    1.,
                )?;
                self.index_action(
                    m,
                    rect(end - 90., y + 17., 70., 30.),
                    title,
                    Cmd::Install(i),
                    true,
                    busy,
                )?;
            }
            t += 22.;
        }
        if !m.online.status.is_empty()
            || (count == 0 && disabled.is_empty() && m.online.catalog.is_empty())
        {
            let msg = if m.online.status.is_empty() {
                "暂无平台目录，可通过高级选项导入插件。"
            } else {
                &m.online.status
            };
            self.p.text(
                msg,
                rect(X + 16., t, w - 104., 32.),
                12.5,
                Text,
                index::muted(m),
                1.,
            )?;
            if m.online.catalog.is_empty() {
                let retry_w = self.index_action_width("重试");
                self.index_action(
                    m,
                    rect(end - retry_w, t, retry_w, 30.),
                    "重试",
                    Cmd::Refresh,
                    false,
                    false,
                )?;
            }
            t += 42.;
        }
        let r = rect(X, t, w, 54.);
        self.p.fill(r, 16., index::paper(m), 1.);
        self.p.text(
            "\u{e8d6}",
            rect(X + 16., t, 32., 54.),
            18.,
            Icon,
            index::muted(m),
            1.,
        )?;
        self.p.text(
            "本地曲库",
            rect(X + 60., t, 120., 54.),
            15.,
            Text,
            ink(m),
            1.,
        )?;
        m.register(r, Action::Library);
        let import_w = self.index_action_width("导入音频…");
        self.index_action(
            m,
            rect(end - 20. - import_w, t + 12., import_w, 30.),
            "导入音频…",
            Cmd::Files,
            false,
            false,
        )?;
        Ok(self.advanced_section(m, t + 70., w)? + 100.)
    }

    fn advanced_section(&mut self, m: &mut Model, mut t: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        let adv_label = "高级选项 · 洛雪音源与插件导入";
        let adv_tw = self.p.measure_width(adv_label, 12., Text).ceil();
        self.p.text(
            adv_label,
            rect(X + 4., t, adv_tw + 2., 30.),
            12.,
            Text,
            c,
            0.53,
        )?;
        self.p.text(
            if m.shell.advanced_sources {
                "\u{e70e}"
            } else {
                "\u{e70d}"
            },
            rect(X + 8. + adv_tw, t, 14., 30.),
            10.,
            Icon,
            c,
            0.53,
        )?;
        m.register(rect(X, t, adv_tw + 26., 30.), Action::Do(Cmd::ToggleAdvanced));
        if m.shell.advanced_sources {
            t += 38.;
            self.p.fill(rect(X, t, w, 64.), 16., index::paper(m), 1.);
            let import_w = self.index_action_width("导入插件");
            let config_w = self.index_action_width("配置插件源");
            let import_x = X + w - 20. - import_w;
            let config_x = import_x - 8. - config_w;
            let copy_w = (config_x - (X + 16.) - 12.).max(40.);
            self.p.text(
                "插件源",
                rect(X + 16., t + 10., copy_w, 20.),
                13.,
                Bold,
                c,
                0.9,
            )?;
            let hub = if m.online.hub.is_empty() {
                "社区目录"
            } else {
                &m.online.hub
            };
            self.p.text(
                hub,
                rect(X + 16., t + 32., copy_w, 20.),
                11.5,
                Text,
                c,
                0.65,
            )?;
            self.index_action(
                m,
                rect(config_x, t + 17., config_w, 30.),
                "配置插件源",
                Cmd::Input(Edit::Hub),
                false,
                false,
            )?;
            self.index_action(
                m,
                rect(import_x, t + 17., import_w, 30.),
                "导入插件",
                Cmd::PluginFile,
                false,
                false,
            )?;
            t = self.lx_group(m, t + 74., w)?;
        }
        Ok(t)
    }

    pub(crate) fn platform_logo(
        &self,
        m: &mut Model,
        url: &str,
        name: &str,
        r: Rect,
    ) -> Result<()> {
        self.platform_logo_alpha(m, url, name, r, 1.)
    }

    pub(crate) fn platform_logo_alpha(
        &self,
        m: &mut Model,
        url: &str,
        name: &str,
        r: Rect,
        opacity: f32,
    ) -> Result<()> {
        let radius = (r.right - r.left) * 0.265;
        if !url.is_empty() {
            let id = self.p.queue_remote(&mut m.online, url);
            if self.p.albums.bitmap(id, false).is_some() {
                return self.p.image(id, r, radius, false, opacity);
            }
        }
        let tint = badges::accent_for_source(name);
        self.p.fill(
            r,
            radius,
            tint,
            (if m.light { 0.15 } else { 0.24 }) * opacity,
        );
        self.p.text(
            &badges::artist_initial(name),
            r,
            15.5,
            CenterBold,
            ink(m),
            0.82 * opacity,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::Plugin;

    #[test]
    fn disabled_plugin_logo_resolves_local_icon_and_catalog_fallback() {
        let mut online = crate::online::Online::default();
        let mut p = Plugin::default();
        p.id = "migu".into();
        p.package = "migu-pack".into();
        p.name = "咪咕音乐".into();
        p.enabled = false;
        p.installed = true;
        let mut cat = Plugin::default();
        cat.id = "migu-pack".into();
        cat.name = "咪咕音乐".into();
        cat.icon = "https://cdn.example.test/migu.png".into();
        online.catalog.push(cat);
        assert_eq!(
            resolve_plugin_logo_url(&online, &p),
            "/api/plugins/migu-pack/icon"
        );
        online.inject_cover_failed_for_test(
            "/api/plugins/migu-pack/icon",
            crate::online::CoverSize::Full,
            std::time::Duration::from_secs(1),
        );
        assert_eq!(
            resolve_plugin_logo_url(&online, &p),
            "https://cdn.example.test/migu.png"
        );
        p.icon = "https://cdn.example.test/override.png".into();
        assert_eq!(
            resolve_plugin_logo_url(&online, &p),
            "https://cdn.example.test/override.png"
        );
        let mut plain = Plugin::default();
        plain.id = "no-icon".into();
        plain.name = "无图标源".into();
        plain.enabled = false;
        plain.installed = false;
        assert!(resolve_plugin_logo_url(&online, &plain).is_empty());
    }

    #[test]
    fn each_source_keeps_its_own_preference_and_reset() {
        let mut m = Model::new();
        for id in ["alpha", "beta"] {
            let mut p = Plugin::default();
            p.id = id.to_owned();
            p.enabled = true;
            for quality in ["ultra", "basic"] {
                p.levels.push(crate::online::QualityOption {
                    id: quality.into(),
                    available: true,
                    selectable: true,
                    ..Default::default()
                });
            }
            m.online.plugins.push(p);
        }
        m.command(Cmd::PlatformQuality(0));
        m.command(Cmd::Prefer(0, Some(1)));
        m.command(Cmd::Prefer(1, Some(1)));
        assert_eq!(m.shell.prefs.platform_qualities.len(), 1);
        m.command(Cmd::PlatformQuality(1));
        m.command(Cmd::Prefer(1, Some(0)));
        let bytes = serde_json::to_vec(&m.shell.prefs).unwrap();
        let restored: crate::shell::Prefs = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(restored.platform_qualities["alpha"], "basic");
        assert_eq!(restored.platform_qualities["beta"], "ultra");
        m.command(Cmd::PlatformQuality(1));
        m.command(Cmd::Prefer(1, None));
        assert!(!m.shell.prefs.platform_qualities.contains_key("beta"));
        assert_eq!(m.shell.prefs.platform_qualities["alpha"], "basic");
    }
}
