// 外观、音质与窗口行为使用同一底槽，长列表按触发点就近展开。
use super::*;
use crate::shell::DesktopLyricsStyle::*;

impl Scene {
    pub(super) fn settings_appearance(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = self.w - X - 36.;
        let (x, end) = (X + PAD_X, X + w - PAD_X);
        self.group_title(m, top, 1, "外观与播放", "")?;
        let y = top + SECTION_HEAD_H;
        let h = stacked_card_height(4);
        if visible_in_viewport(y, y + h, self.h) {
            self.p.fill(rect(X, y, w, h), CARD_RADIUS, index::paper(m), 1.);
            for (i, label) in ["外观主题", "界面缩放", "优先播放音质", "关闭主窗口时"]
                .iter()
                .enumerate()
            {
                if i > 0 {
                    self.draw_card_divider(m, x, end - x, stacked_divider_y(y, i - 1));
                }
                self.p.text(
                    label,
                    rect(x, y + i as f32 * 48., 122., 48.),
                    15.,
                    Text,
                    ink(m),
                    1.,
                )?;
            }
            self.segment(
                m,
                rect(end - 164., y + 8., 164., 32.),
                &[
                    ("浅色", Cmd::Appearance(true), m.light),
                    ("深色", Cmd::Appearance(false), !m.light),
                ],
                false,
            )?;
            let pct = m.shell.prefs.ui_scale;
            let actual = (self.gpu.dpi() * 100 + 48) / 96;
            let mut label = crate::ui_scale::OPTIONS
                .iter()
                .find(|v| v.0 == pct)
                .unwrap_or(&crate::ui_scale::OPTIONS[0])
                .1
                .to_string();
            if actual < u32::from(pct) {
                label = format!("{label} · 当前 {actual}%");
            }
            for (i, text, cmd, icon) in [
                (1, label.as_str(), Cmd::Pop(Panel::ScaleMenu), "\u{e70d}"),
                (2, "按平台设置", Cmd::Go(Page::Sources), "\u{e76c}"),
            ] {
                let r = rect(end - 200., y + i as f32 * 48. + 6., 206., 36.);
                if i == 1 {
                    m.shell.platform_anchor = Some(r);
                }
                let a = Action::Do(cmd);
                m.register(r, a);
                let (_, hover, press) = m.effect(crate::interactions::Kind::Row, a, r);
                self.p.fill(r, 10., ink(m), hover * 0.04 + press * 0.04);
                index::right(
                    &self.p,
                    text,
                    Rect {
                        right: end - 16.,
                        ..r
                    },
                    14.,
                    Text,
                    index::muted(m),
                )?;
                self.p.text(
                    icon,
                    rect(end - 12., r.top, 14., 36.),
                    11.,
                    Icon,
                    index::muted(m),
                    1.,
                )?;
            }
            let (tray, exit) = (m.shell.prefs.tray, m.shell.prefs.exit);
            let sw = (w - 178.).min(336.);
            self.segment(
                m,
                rect(end - sw, y + 152., sw, 32.),
                &[
                    ("每次询问", Cmd::Policy(0), !tray && !exit),
                    ("最小化到托盘", Cmd::Policy(1), tray),
                    ("直接退出", Cmd::Policy(2), !tray && exit),
                ],
                false,
            )?;
        }
        let group = y + h + SECTION_GAP;
        self.group_title(m, group, 2, "桌面歌词", "LYRICS / THEME")?;
        let y = group + SECTION_HEAD_H;
        let narrow = w < 510.;
        let h = if narrow { 96. } else { 48. };
        if visible_in_viewport(y, y + h, self.h) {
            let card = rect(X, y, w, h);
            self.p.fill(card, CARD_RADIUS, index::paper(m), 1.);
            // 横向并列时只响应开关所在的半行，保留外侧同心圆角。
            let row = rect(X, y, if narrow { w } else { 166. + 2. * PAD_X }, ROW_STEP);
            self.index_toggle(
                m,
                if narrow { card } else { row },
                row,
                m.shell.prefs.desktop,
                Cmd::Desktop,
            )?;
            self.p
                .text("显示桌面歌词", rect(x, y, 110., 48.), 15., Text, ink(m), 1.)?;
            let sy = if narrow {
                self.draw_card_divider(m, x, end - x, y + 48.);
                y + 48.
            } else {
                y
            };
            self.p.text(
                "显示样式",
                rect(if narrow { x } else { end - 286. }, sy, 74., 48.),
                14.,
                Text,
                index::muted(m),
                1.,
            )?;
            let style = m.shell.prefs.desktop_style;
            self.segment(
                m,
                rect(end - 206., sy + 8., 206., 32.),
                &[
                    ("经典居中", Cmd::DesktopStyle(Classic), style == Classic),
                    (
                        "左侧鱼眼",
                        Cmd::DesktopStyle(LeftFisheye),
                        style == LeftFisheye,
                    ),
                ],
                false,
            )?;
        }
        Ok(y + h + 10.)
    }
}
