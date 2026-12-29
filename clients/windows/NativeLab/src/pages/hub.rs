// 音乐平台中心：分组优先级排序列表、双列可用平台卡片、本地曲库与高级选项。
mod rows;
mod lx;

use super::*;
pub(crate) use rows::selected;

const AVAIL_CARD_H: f32 = 64.;
const AVAIL_GAP: f32 = 10.;

fn available_columns(width: f32) -> (usize, f32) {
    if width >= 520. {
        (2, (width - AVAIL_GAP) * 0.5)
    } else {
        (1, width)
    }
}

impl Scene {
    fn right_hint(&self, text: &str, right: f32, top: f32, c: u32, alpha: f32) -> Result<()> {
        let tw = self.p.measure_width(text, 11.5, Text).ceil() + 6.;
        let edge = right - 2.;
        self.p
            .text(text, rect(edge - tw, top, tw, 20.), 11.5, Text, c, alpha)
    }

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
        let mut t = top + 52.;
        if let Some((banner_msg, is_failed)) = m.online.force_update_banner().map(|(s, f)| (s.to_string(), f)) {
            let r = rect(X, t, w, 46.);
            let tint = if is_failed { 0xfa2d48 } else { 0x3b82f6 };
            self.p.fill(r, 14., tint, if m.light { 0.12 } else { 0.20 });
            self.p.edge(r, 14., tint, 0.35);
            let text_w = if is_failed { (w - 104.).max(40.) } else { (w - 32.).max(40.) };
            self.p.text(&banner_msg, rect(X + 14., t, text_w, 46.), 12.5, Bold, c, 0.94)?;
            if is_failed {
                primary(&self.p, m, rect(X + w - 82., t + 9., 68., 28.), "重试", Cmd::RetryForceUpdate)?;
            }
            t += 58.;
        }
        if m.online.plugins.is_empty() && m.online.catalog.is_empty() {
            water_card(&self.p, m, rect(X, t, w, 53.), 14.)?;
            let msg = if m.online.status.is_empty() {
                "暂未获取到社区平台目录，请检查网络代理或展开下方高级选项手动导入。"
            } else {
                &m.online.status
            };
            self.p
                .text(msg, rect(X + 16., t, w - 106., 53.), 12.5, Text, c, 0.67)?;
            label(
                &self.p,
                m,
                rect(X + w - 70., t + 13., 54., 27.),
                "重试",
                Cmd::Refresh,
            )?;
            t += 70.;
        } else {
            let summary = if m.online.status.is_empty() {
                "从上到下即为搜索与播放优先级，首位 (★) 自动作为主音源"
            } else {
                &m.online.status
            };
            self.p
                .text(summary, rect(X, t - 6., w, 22.), 12.5, Text, c, 0.62)?;
            t += 28.;
        }
        let count = m.online.plugins.iter().filter(|p| !p.lx).count();
        if count > 0 {
            let heading = if w >= 480. {
                format!("已安装 · 按优先级排序 ({count})")
            } else {
                format!("已安装 ({count})")
            };
            self.p
                .text(&heading, rect(X, t, 260., 22.), 15., Bold, c, 0.94)?;
            if w >= 540. {
                self.right_hint("点击 ↑/↓ 调序 · ★ 置顶主音源", X + w, t + 1., c, 0.48)?;
            }
            t = self.installed_group(m, t + 30., w)? + 18.;
        }
        let avail: Vec<usize> = (0..m.online.catalog.len())
            .filter(|&i| !m.online.catalog[i].installed || m.online.catalog[i].update)
            .collect();
        if !avail.is_empty() {
            self.p.text(
                &format!("可用平台 ({})", avail.len()),
                rect(X, t, 200., 22.),
                15.,
                Bold,
                c,
                0.94,
            )?;
            if w >= 500. {
                self.right_hint("按需下载至本机沙盒", X + w, t + 1., c, 0.48)?;
            }
            t = self.available_grid(m, &avail, t + 30., w)? + 16.;
        }
        t = self.local_library_section(m, t, w)?;
        Ok(self.advanced_section(m, t, w)? + 44.)
    }

    fn available_grid(&mut self, m: &mut Model, avail: &[usize], top: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        let (cols, card_w) = available_columns(w);
        let rows = avail.len().div_ceil(cols);
        for (slot, &i) in avail.iter().enumerate() {
            let cx = X + (slot % cols) as f32 * (card_w + AVAIL_GAP);
            let cy = top + (slot / cols) as f32 * (AVAIL_CARD_H + AVAIL_GAP);
            if cy + AVAIL_CARD_H < 0. || cy > self.h {
                continue;
            }
            let p = &m.online.catalog[i];
            let title = if p.update { "更新" } else { "下载" };
            let (name, url, version, desc) = (
                p.name.clone(),
                p.icon.clone(),
                p.version_badge(),
                p.description.clone(),
            );
            water_card(&self.p, m, rect(cx, cy, card_w, AVAIL_CARD_H), 15.)?;
            self.platform_logo(m, &url, &name, rect(cx + 12., cy + 14., 36., 36.))?;
            let text_w = (card_w - 134.).max(20.);
            self.platform_title(&name, &version, rect(cx + 58., cy + 11., text_w, 20.), c)?;
            self.p.text(
                &desc,
                rect(cx + 58., cy + 33., text_w, 18.),
                11.,
                Text,
                c,
                0.56,
            )?;
            primary(
                &self.p,
                m,
                rect(cx + card_w - 70., cy + 18., 58., 28.),
                title,
                Cmd::Install(i),
            )?;
        }
        Ok(top + rows as f32 * (AVAIL_CARD_H + AVAIL_GAP) - AVAIL_GAP)
    }

    fn local_library_section(&mut self, m: &mut Model, mut t: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        self.p
            .text("本地曲库", rect(X, t, w, 22.), 15., Bold, c, 0.94)?;
        t += 30.;
        let r = rect(X, t, w, 62.);
        water_card(&self.p, m, r, 15.)?;
        self.p.fill(rect(X + 14., t + 13., 36., 36.), 9.5, c, 0.075);
        self.p.text(
            "\u{e8b7}",
            rect(X + 14., t + 13., 36., 36.),
            18.,
            Icon,
            c,
            0.65,
        )?;
        self.p.text(
            "本地无损音乐",
            rect(X + 62., t + 11., (w - 170.).max(40.), 22.),
            13.5,
            Bold,
            c,
            0.96,
        )?;
        self.p.text(
            "FLAC · WAV · M4A · MP3 与同名 LRC 歌词，支持直接拖入窗口",
            rect(X + 62., t + 33., (w - 170.).max(40.), 18.),
            11.5,
            Text,
            c,
            0.60,
        )?;
        m.register(r, Action::Library);
        if t + 62. > 0. && t < self.h {
            self.material_button(
                m,
                rect(X + w - 88., t + 17., 74., 28.),
                "导入音频",
                Cmd::Files,
                Variant::Standalone,
            )?;
        }
        Ok(t + 76.)
    }

    fn advanced_section(&mut self, m: &mut Model, mut t: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        self.p.text(
            "高级选项 · 洛雪音源与插件导入",
            rect(X + 4., t, 182., 30.),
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
            rect(X + 186., t, 14., 30.),
            10.,
            Icon,
            c,
            0.53,
        )?;
        m.register(rect(X, t, 220., 30.), Action::Do(Cmd::ToggleAdvanced));
        if m.shell.advanced_sources {
            t += 38.;
            water_card(&self.p, m, rect(X, t, w, 64.), 15.)?;
            self.p.text(
                "插件源",
                rect(X + 16., t + 10., (w - 266.).max(40.), 20.),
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
                rect(X + 16., t + 32., (w - 266.).max(40.), 20.),
                11.5,
                Text,
                c,
                0.65,
            )?;
            label(
                &self.p,
                m,
                rect(X + w - 228., t + 17., 104., 30.),
                "配置插件源",
                Cmd::Input(Edit::Hub),
            )?;
            label(
                &self.p,
                m,
                rect(X + w - 114., t + 17., 100., 30.),
                "导入插件",
                Cmd::PluginFile,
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
        self.p
            .text(&badges::artist_initial(name), r, 15.5, CenterBold, ink(m), 0.82)
    }

    fn platform_title(&self, name: &str, version: &str, r: Rect, c: u32) -> Result<()> {
        let width = (r.right - r.left).max(10.);
        let ver = if version.is_empty() {
            0.
        } else {
            (self.p.measure_width(version, 10.5, Text).ceil() + 4.).min(width * 0.40)
        };
        let name_limit = if ver > 0. {
            (width - ver - 6.).max(width * 0.56)
        } else {
            width
        };
        let name_w = (self.p.measure_width(name, 13., Bold).ceil() + 2.).min(name_limit);
        self.p
            .text(name, rect(r.left, r.top, name_w, 20.), 13., Bold, c, 0.96)?;
        if !version.is_empty() && r.left + name_w + 6. < r.right {
            self.p.text(
                version,
                rect(
                    r.left + name_w + 6.,
                    r.top + 1.,
                    (r.right - (r.left + name_w + 6.)).max(1.),
                    20.,
                ),
                10.5,
                Text,
                c,
                0.44,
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

    #[test]
    fn available_grid_uses_two_columns_at_desktop_width_and_collapses_when_narrow() {
        assert_eq!(available_columns(900.), (2, 445.));
        assert_eq!(available_columns(480.), (1, 480.));
    }
}
