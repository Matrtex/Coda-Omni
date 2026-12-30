// 绘制品牌、更新徽标与平台选择器，顶部固定区不参与歌单滚动。
use super::*;
impl Scene {
    pub(super) fn sidebar_top(&mut self, m: &mut Model, top: f32) -> Result<()> {
        let light = m.light;
        let c = ink(m);
        self.sidebar_backdrop(rect(0., 0., 240., top), light);

        // 1. 顶部纯净品牌标识、插件更新徽标与应用新版本醒目入口。
        let updates = {
            let n = m.online.update_count();
            if n > 0 {
                n
            } else {
                m.online.catalog.iter().filter(|p| p.update).count()
            }
        };
        let force_banner = m.online.force_update_banner();
        let has_app_update = m.online.release.has_offer();
        self.p.logo(rect(23., 19., 24., 24.), light)?;
        let title_w = if force_banner.is_some() || updates != 0 || has_app_update {
            92.
        } else {
            161.
        };
        self.p.text(
            "Coda-Omni",
            rect(59., 15., title_w, 31.),
            15.5,
            Bold,
            c,
            0.97,
        )?;
        if let Some((_, is_failed)) = force_banner {
            let badge_r = rect(152., 18., 74., 25.);
            let tint = if is_failed { 0xfa2d48 } else { 0x3b82f6 };
            self.p.fill(badge_r, 12.5, tint, if light { 0.16 } else { 0.26 });
            let badge = m.online.update_badge();
            let cmd = if is_failed { Cmd::RetryForceUpdate } else { Cmd::Go(Page::Sources) };
            label(&self.p, m, badge_r, &badge, cmd)?;
        } else if updates != 0 {
            let badge = if m.online.update_count() > 0 {
                m.online.update_badge()
            } else {
                format!("{updates} 更新")
            };
            label(
                &self.p,
                m,
                rect(152., 18., 74., 25.),
                &badge,
                Cmd::Go(Page::Sources),
            )?;
        } else if has_app_update {
            let badge_r = rect(152., 18., 74., 25.);
            self.p.fill(badge_r, 12.5, 0xfa2d48, if light { 0.14 } else { 0.24 });
            label(
                &self.p,
                m,
                badge_r,
                "发现新版",
                Cmd::Pop(Panel::AppUpdate),
            )?;
        }

        // 收起时只显示当前声源，登录状态与选中标记留在展开菜单。
        if !m.online.plugins.is_empty() {
            let hy = cloud::SOURCE_HEADER_Y;
            self.p
                .text("音乐声源", rect(20., hy, 120., 18.), 10.5, Bold, c, 0.52)?;
            self.p
                .text("管理", rect(180., hy, 44., 18.), 10.5, Center, c, 0.62)?;
            m.register(rect(176., hy, 48., 21.), Action::Do(Cmd::Go(Page::Sources)));

            let py = cloud::SOURCE_PILL_Y;
            let r = rect(16., py, 208., 36.);
            let a = Action::Do(Cmd::Pop(Panel::Sources));
            self.gpu
                .surface(r, 18., light, 1., Variant::Pill, response(m, r, a))?;
            let name = m
                .online
                .plugins
                .iter()
                .find(|p| p.enabled && p.id == m.online.selected)
                .map_or("全部声源", |p| p.name.as_str());
            self.p
                .text("\u{e80a}", rect(27., py, 18., 36.), 14., Icon, c, 0.93)?;
            self.p
                .text(name, rect(54., py, 142., 36.), 13., Bold, c, 0.93)?;
            self.p
                .text("\u{e70d}", rect(194., py, 20., 36.), 10., Icon, c, 0.62)?;
            m.register(r, a);
        }
        Ok(())
    }
}
