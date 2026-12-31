// 插件更新悬浮条与侧栏更新徽标悬停提示绘制（从 view.rs 拆分以控制单文件体量）。
use super::{button, ink, Scene};
use crate::{
    model::{Action, Model},
    paint::{Font::*, *},
};
use windows::core::Result;

impl Scene {
    pub(super) fn draw_update_overlays(&mut self, m: &mut Model, theme: bool) -> Result<()> {
        if !m.stage.open
            && m.shell.panel.is_none()
            && m.shell.edit.is_none()
            && m.page != crate::model::Page::Sources
        {
            if let Some((msg, is_failed)) = m
                .online
                .force_update_banner()
                .map(|(s, f)| (s.to_string(), f))
            {
                let bw = (self.w - 320.).clamp(280., 560.);
                let bx = 256. + ((self.w - 256. - bw) * 0.5).max(0.);
                let bar = rect(bx, 12., bw, 36.);
                let tint = if is_failed { 0xfa2d48 } else { 0x3b82f6 };
                self.p
                    .fill(bar, 18., if theme { 0xffffff } else { 0x1a1c22 }, 0.96);
                self.p.fill(bar, 18., tint, if theme { 0.12 } else { 0.22 });
                self.p.edge(bar, 18., tint, 0.42);
                let tw = if is_failed {
                    (bw - 122.).max(60.)
                } else {
                    (bw - 28.).max(60.)
                };
                self.p
                    .text(&msg, rect(bx + 14., 12., tw, 36.), 12., Bold, ink(m), 0.95)?;
                if is_failed {
                    crate::widgets::primary(
                        &self.p,
                        m,
                        rect(bx + bw - 100., 16., 58., 28.),
                        "重试",
                        crate::shell::Cmd::RetryForceUpdate,
                    )?;
                    button(
                        &self.p,
                        m,
                        Action::Do(crate::shell::Cmd::DismissForceUpdateBanner),
                        rect(bx + bw - 36., 16., 28., 28.),
                        "\u{e711}",
                        ink(m),
                        10.5,
                    )?;
                }
            }
        }
        if !m.stage.open
            && m.shell.panel.is_none()
            && m.shell.edit.is_none()
            && inside(rect(152., 18., 74., 25.), m.cursor.0, m.cursor.1)
            && (m.online.update_count() > 0 || m.online.force_update_banner().is_some())
        {
            let detail = m.online.update_details();
            let tip_w = (self.w - 156.).clamp(220., 360.);
            let inner_w = (tip_w - 28.).max(80.);
            let est_lines: usize = detail
                .lines()
                .map(|line| {
                    let w = self.p.measure_width(line, 12., Text);
                    ((w / inner_w).ceil() as usize).max(1)
                })
                .sum::<usize>()
                .clamp(1, 6);
            let height = 20. * (est_lines as f32) + 16.;
            let tip_left = 142_f32.min((self.w - tip_w - 12.).max(12.));
            let tip = rect(tip_left, 48., tip_w, height);
            self.p
                .fill(tip, 10., if theme { 0xffffff } else { 0x222328 }, 0.98);
            self.p
                .edge(tip, 10., ink(m), if theme { 0.12 } else { 0.20 });
            self.p.wrapped(
                detail,
                rect(tip.left + 14., tip.top + 8., inner_w, height - 16.),
                12.,
                ink(m),
                0.95,
            )?;
        }
        Ok(())
    }
}
