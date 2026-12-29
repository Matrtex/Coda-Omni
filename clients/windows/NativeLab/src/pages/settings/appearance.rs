// 外观设置复用现有主题按钮与缩放档位，显示当前窗口实际采用的比例。
use super::*;

impl Scene {
    pub(super) fn settings_appearance(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        self.draw_section_title(m, top, "外观")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(2) + 44.;
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        water_card(&self.p, m, rect(X, card_top, w, card_h), CARD_RADIUS)?;

        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 0), 38.),
            "外观主题",
            "也可以点击窗口右上角的太阳或月亮图标切换外观",
            (30., 28.),
            [(
                if m.light {
                    "切换到深色"
                } else {
                    "切换到浅色"
                },
                Cmd::Theme,
                false,
            )],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 0));
        let y = stacked_row_y(card_top, 1);
        let selected = m.shell.prefs.ui_scale;
        let actual = (self.gpu.dpi() * 100 + 48) / 96;
        let desc = if selected != 0 && actual < selected as u32 {
            format!("当前窗口可显示 {actual}%，扩大窗口可恢复所选比例")
        } else {
            format!("当前 {actual}% · 手动选择后固定比例，窗口较小时自动适配")
        };
        self.draw_row_copy(m, ix, y, iw - 128., "界面缩放", &desc)?;
        let options = crate::ui_scale::OPTIONS;
        self.settings_pill(
            m,
            rect(ir - 110., y + 3., 110., 30.),
            options[0].1,
            Cmd::UiScale(0),
            selected == 0,
            false,
        )?;
        let step = ((iw + 6.) / (options.len() - 1) as f32).min(84.);
        for (i, &(pct, label)) in options[1..].iter().enumerate() {
            let r = rect(ix + step * i as f32, y + 50., step - 6., 30.);
            self.settings_pill(m, r, label, Cmd::UiScale(pct), selected == pct, false)?;
        }
        Ok(card_top + card_h + SECTION_GAP)
    }
}
