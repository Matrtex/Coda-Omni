// 音乐平台中心按声源呈现账号、版本和平台声明的音质，独立于单曲实时切换。
use super::*;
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
            format!("{who}  ·  {}", plugin.membership)
        }
    } else if plugin.can_login {
        if plugin.methods().len() == 1 {
            plugin.auth_hint()
        } else {
            "未登录".into()
        }
    } else {
        plugin.description.clone()
    }
}

impl Scene {
    pub(super) fn source_page(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = self.w - X - 36.;
        m.shell.platform_anchor = None;
        let c = ink(m);
        self.p
            .text("音乐平台", rect(X, top, w - 136., 44.), 34., Bold, c, 0.96)?;
        if top + 38. > 0. {
            self.material_button(
                m,
                rect(X + w - 86., top + 8., 86., 29.),
                "检查更新",
                Cmd::Refresh,
                Variant::Standalone,
            )?;
        }
        let mut t = top + 56.;
        let no_sources = m.online.plugins.is_empty() && m.online.catalog.is_empty();
        if no_sources {
            water_card(&self.p, m, rect(X, t, w, 53.), 14.)?;
            self.p.text(
                if m.online.status.is_empty() {
                    "暂未获取到社区平台目录，请检查网络代理或展开下方高级选项手动导入。"
                } else {
                    &m.online.status
                },
                rect(X + 16., t, w - 106., 53.),
                12.5,
                Text,
                c,
                0.67,
            )?;
            label(
                &self.p,
                m,
                rect(X + w - 70., t + 13., 54., 27.),
                "重试",
                Cmd::Refresh,
            )?;
            t += 74.;
        } else {
            let summary = if m.online.status.is_empty() {
                "管理账号、播放音质和平台插件"
            } else {
                &m.online.status
            };
            self.p
                .text(summary, rect(X, t - 9., w, 24.), 12.5, Text, c, 0.62)?;
            t += 32.;
        }
        if !m.online.plugins.is_empty() {
            self.p
                .text("已安装", rect(X, t, 80., 24.), 16., Bold, c, 0.94)?;
            self.p.text(
                "默认以当前账号可用的最高音质播放",
                rect(X + 66., t + 1., w - 70., 24.),
                12.,
                Text,
                c,
                0.54,
            )?;
            t += 35.;
            for i in 0..m.online.plugins.len() {
                t = self.installed_source(m, i, t, w)?;
            }
            t += 12.;
        }
        let count = m
            .online
            .catalog
            .iter()
            .filter(|p| !p.installed || p.update)
            .count();
        if count > 0 {
            self.p
                .text("可用平台", rect(X, t, w, 24.), 16., Bold, c, 0.94)?;
            t += 35.;
            for i in 0..m.online.catalog.len() {
                let p = &m.online.catalog[i];
                if p.installed && !p.update {
                    continue;
                }
                if t + 76. > 0. && t < self.h {
                    let title = if p.update { "更新" } else { "下载" };
                    let (name, url, version, desc) = (
                        p.name.clone(),
                        p.icon.clone(),
                        p.version_badge(),
                        p.description.clone(),
                    );
                    water_card(&self.p, m, rect(X, t, w, 76.), 17.)?;
                    self.platform_logo(m, &url, &name, rect(X + 16., t + 16., 44., 44.))?;
                    self.platform_title(&name, &version, rect(X + 74., t + 13., w - 190., 25.), c)?;
                    self.p.text(
                        &desc,
                        rect(X + 74., t + 38., w - 190., 23.),
                        12.,
                        Text,
                        c,
                        0.62,
                    )?;
                    primary(
                        &self.p,
                        m,
                        rect(X + w - 94., t + 22., 76., 32.),
                        title,
                        Cmd::Install(i),
                    )?;
                }
                t += 86.;
            }
            t += 12.;
        }
        self.p
            .text("本地曲库", rect(X, t, w, 24.), 16., Bold, c, 0.94)?;
        t += 35.;
        let r = rect(X, t, w, 66.);
        water_card(&self.p, m, r, 16.)?;
        self.p.fill(rect(X + 17., t + 14., 38., 38.), 10., c, 0.075);
        self.p.text(
            "\u{e8b7}",
            rect(X + 17., t + 14., 38., 38.),
            19.,
            Icon,
            c,
            0.65,
        )?;
        self.p.text(
            "本地无损音乐",
            rect(X + 69., t + 11., w - 205., 24.),
            14.,
            Bold,
            c,
            0.96,
        )?;
        self.p.text(
            "FLAC · WAV · M4A · MP3 与同名 LRC 歌词，支持直接拖入窗口",
            rect(X + 69., t + 34., w - 205., 20.),
            12.,
            Text,
            c,
            0.62,
        )?;
        m.register(r, Action::Library);
        if t + 66. > 0. && t < self.h {
            self.material_button(
                m,
                rect(X + w - 92., t + 19., 76., 28.),
                "导入音频",
                Cmd::Files,
                Variant::Standalone,
            )?;
        }
        t += 82.;
        let advanced = rect(X, t, 220., 32.);
        self.p.text(
            "高级选项 · 自定义源与本地导入",
            rect(X + 4., t, 182., 32.),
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
            rect(X + 186., t, 14., 32.),
            10.,
            Icon,
            c,
            0.53,
        )?;
        m.register(advanced, Action::Do(Cmd::ToggleAdvanced));
        if m.shell.advanced_sources {
            t += 41.;
            water_card(&self.p, m, rect(X, t, w, 68.), 16.)?;
            self.p.text(
                "插件源",
                rect(X + 17., t + 10., w - 278., 22.),
                13.,
                Bold,
                c,
                0.9,
            )?;
            self.p.text(
                if m.online.hub.is_empty() {
                    "社区目录"
                } else {
                    &m.online.hub
                },
                rect(X + 17., t + 33., w - 278., 22.),
                12.,
                Text,
                c,
                0.68,
            )?;
            label(
                &self.p,
                m,
                rect(X + w - 235., t + 18., 107., 32.),
                "配置插件源",
                Cmd::Input(Edit::Hub),
            )?;
            label(
                &self.p,
                m,
                rect(X + w - 118., t + 18., 101., 32.),
                "导入插件",
                Cmd::PluginFile,
            )?;
            t += 64.;
        }
        Ok(t + 48.)
    }

    pub(crate) fn platform_logo(
        &self,
        m: &mut Model,
        url: &str,
        name: &str,
        r: Rect,
    ) -> Result<()> {
        let radius = (r.right - r.left) * 0.265;
        if !url.is_empty() {
            let id = self.p.queue_remote(&mut m.online, url);
            if self.p.albums.bitmap(id, false).is_some() {
                return self.p.image(id, r, radius, false, 1.);
            }
        }
        let tint = badges::accent_for_source(name);
        self.p
            .fill(r, radius, tint, if m.light { 0.15 } else { 0.24 });
        self.p.text(
            &badges::artist_initial(name),
            r,
            17.,
            CenterBold,
            ink(m),
            0.82,
        )
    }

    fn platform_title(&self, name: &str, version: &str, r: Rect, c: u32) -> Result<()> {
        let width = (r.right - r.left).max(10.);
        let ver = (badges::estimate_text_width(version, 11.5) + 5.).min(width * 0.45);
        let name_w = (badges::estimate_text_width(name, 15.) + 3.).min((width - ver - 10.).max(8.));
        self.p
            .text(name, rect(r.left, r.top, name_w, 25.), 15., Bold, c, 0.96)?;
        self.p.text(
            version,
            rect(r.left + name_w + 8., r.top + 1., ver, 25.),
            11.5,
            Text,
            c,
            0.48,
        )
    }

    fn installed_source(&mut self, m: &mut Model, i: usize, t: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        let p = &m.online.plugins[i];
        let end = t + 90.;
        if t + 80. < 0. || t > self.h {
            return Ok(end);
        }
        let picked = m.shell.editing_source.as_ref() == Some(&p.id);
        let auth = p.enabled && (p.logged_in || p.can_login);
        let quality =
            p.enabled && !p.lx && p.levels.len() > 1 && p.levels.iter().any(|q| q.selectable);
        let level = selected(p, m.shell.prefs.platform_qualities.get(&p.id)).map_or_else(
            || "最高可用".to_string(),
            |index| p.levels[index].label.clone(),
        );
        let (name, version, mut logo, detail) =
            (p.name.clone(), p.version_badge(), p.icon.clone(), status(p));
        if logo.is_empty() {
            if let Some(entry) = m.online.catalog.iter().find(|entry| p.belongs_to(entry)) {
                logo.clone_from(&entry.icon);
            }
        }
        let avatar = p.avatar.clone();
        let logged = p.logged_in;
        let enabled = p.enabled;
        let outer = rect(X, t, w, 80.);
        water_card(&self.p, m, outer, 17.)?;
        let cy = t + 40.;
        let mut right = outer.right - 16.;
        if w < 540. {
            right = outer.right - 10.;
        }
        let more = rect(right - 32., cy - 16., 32., 32.);
        let a = Action::Do(Cmd::PlatformActions(i));
        let open = picked && m.shell.panel == Some(Panel::PlatformActions);
        if open {
            m.shell.platform_anchor = Some(more);
        }
        let (face, h, d) = m.effect(crate::interactions::Kind::Circle, a, more);
        self.p.fill(
            face,
            18.,
            c,
            if open {
                0.13
            } else {
                0.055 + 0.06 * h + 0.05 * d
            },
        );
        let scale = (face.right - face.left) / 32.;
        for k in [-1., 0., 1.] {
            let x = (face.left + face.right) * 0.5 + 5. * k * scale;
            self.p.fill(
                rect(
                    x - 1.22 * scale,
                    cy - 1.22 * scale,
                    2.44 * scale,
                    2.44 * scale,
                ),
                2.,
                c,
                0.85,
            );
        }
        m.register(more, a);
        right = more.left - 10.;
        if auth || !enabled {
            let width = if w >= 540. || (logged && enabled) {
                84.
            } else {
                66.
            };
            let r = rect(right - width, cy - 16., width, 32.);
            if !enabled {
                label(&self.p, m, r, "启用", Cmd::Enable(i))?;
            } else if logged {
                label(&self.p, m, r, "退出登录", Cmd::Auth(i))?;
            } else {
                primary(&self.p, m, r, "登录", Cmd::Auth(i))?;
            }
            right = r.left - 10.;
        }
        if quality {
            let width = if w < 540. { 114. } else { 154. };
            let r = rect(right - width, cy - 16., width, 32.);
            let action = Action::Do(Cmd::PlatformQuality(i));
            let open = picked && m.shell.panel == Some(Panel::PlatformQuality);
            if open {
                m.shell.platform_anchor = Some(r);
            }
            let (face, h, d) = m.effect(crate::interactions::Kind::Glass, action, r);
            self.p.fill(
                face,
                18.,
                c,
                if open {
                    0.115
                } else {
                    0.044 + 0.046 * h + 0.04 * d
                },
            );
            self.p.edge(face, 18., c, 0.075 + 0.06 * h);
            let mut left = face.left + 13.;
            if width > 120. {
                self.p
                    .text("音质", rect(left, face.top, 30., 32.), 12., Text, c, 0.55)?;
                left += 34.;
            }
            self.p.text(
                &level,
                rect(left, face.top, face.right - left - 28., 32.),
                12.5,
                Bold,
                c,
                0.95,
            )?;
            self.p.text(
                if open { "\u{e70e}" } else { "chevronDown" },
                rect(face.right - 25., face.top, 15., 32.),
                11.,
                Icon,
                c,
                0.64,
            )?;
            m.register(r, action);
            right = r.left - 14.;
        }
        self.platform_logo(m, &logo, &name, rect(X + 16., cy - 22., 44., 44.))?;
        let mut left = X + 74.;
        self.platform_title(
            &name,
            &version,
            rect(left, t + 14., (right - left).max(18.), 25.),
            c,
        )?;
        if logged && enabled {
            let r = rect(left, t + 44., 16., 16.);
            let id = self.p.queue_remote(&mut m.online, &avatar);
            if !avatar.is_empty() && self.p.albums.bitmap(id, false).is_some() {
                self.p.image(id, r, 8., false, 1.)?;
                left += 22.;
            } else {
                self.p.fill(rect(left, t + 49., 6., 6.), 3., 0x38bc7a, 1.);
                left += 12.;
            }
        }
        self.p.text(
            &detail,
            rect(left, t + 40., (right - left).max(10.), 23.),
            12.,
            Text,
            c,
            0.64,
        )?;
        Ok(end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
