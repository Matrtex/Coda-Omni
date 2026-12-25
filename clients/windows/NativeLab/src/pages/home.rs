// 首页标题、账号入口和无内容时的引导卡片，沿用旧版双主题尺寸和登录状态。
use super::{badges::estimate_text_width, *};
use crate::interactions::Kind;

impl Scene {
    pub(super) fn home_controls(&mut self, m: &mut Model, y: f32) -> Result<()> {
        let right = self.w - 36.;
        let account = crate::sidebar::account_summary(m);
        let (title, avatar) = (account.title, account.avatar);
        let inset = if avatar.is_empty() { 24.5 } else { 36. };
        let width = (title
            .chars()
            .map(|c| if c.is_ascii() { 7. } else { 13. })
            .sum::<f32>()
            + inset
            + 13.)
            .clamp(88., 172.);
        let r = rect(right - 42. - width, y + 16., width, 34.);
        let action = Action::Do(Cmd::Go(Page::Sources));
        let (face, hover, press) = m.effect(Kind::Glass, action, r);
        self.gpu.surface(
            face,
            16.,
            m.light,
            1.,
            Variant::Standalone,
            0.68 * hover * (1. - press) + 0.95 * press,
        )?;
        let col = ink(m);
        if avatar.is_empty() {
            self.p.fill(
                rect(face.left + 11., face.top + 13.75, 6.5, 6.5),
                3.25,
                col,
                0.62,
            );
        } else {
            self.remote_image_priority(
                m,
                &avatar,
                rect(face.left + 9., face.top + 7., 20., 20.),
                10.,
            )?;
        }
        self.p.text(
            &title,
            rect(face.left + inset, face.top, width - inset - 9., 34.),
            13.,
            Text,
            col,
            0.94,
        )?;
        m.register(r, action);
        circle_button(
            &self.p,
            m,
            Action::Do(Cmd::Refresh),
            rect(right - 34., y + 16., 34., 34.),
            "\u{e72c}",
            col,
            0.62,
            14.5,
            if m.light { 0x000000 } else { 0xffffff },
            m.light,
        )?;
        if !m.online.selected.is_empty() {
            let platform_name = m
                .online
                .plugins
                .iter()
                .find(|p| p.id == m.online.selected && p.enabled)
                .map_or(m.online.selected.as_str(), |p| p.name.as_str());
            let sub = format!("正在浏览 {platform_name} 音源");
            let pill_w = 68.;
            let max_x = (r.left - pill_w - 14.).max(X + 96.);
            let pill_x = (X + 1. + estimate_text_width(&sub, 12.) + 10.).min(max_x);
            let pill = rect(pill_x, y + 45., pill_w, 24.);
            let clear = Action::Do(Cmd::Choose(None));
            let (pill_face, p_hover, p_press) = m.effect(Kind::Glass, clear, pill);
            self.gpu.surface(
                pill_face,
                12.,
                m.light,
                1.,
                Variant::Standalone,
                0.68 * p_hover * (1. - p_press) + 0.95 * p_press,
            )?;
            let (fg, fg_a) = crate::glass::ink(m.light, false);
            self.p.text("返回全部", pill_face, 11., Center, fg, fg_a)?;
            m.register(pill, clear);
        }
        Ok(())
    }

    pub(super) fn welcome(&mut self, m: &mut Model, t: f32) -> Result<f32> {
        let c = ink(m);
        let w = self.w - X - 36.;
        let cx = X + w * 0.5;
        let top = t + 8.;
        let busy = m.media.importing || m.shell.busy;
        if busy {
            let h = 148.;
            let card = rect(X, top, w, h);
            self.p.water(card, 18., m.light, 0.75)?;
            self.p.loading_full(
                m,
                rect(X, top + 24., w, 100.),
                if m.media.importing {
                    "正在导入本地音乐…"
                } else {
                    "正在加载首页推荐…"
                },
                "歌单和歌曲会陆续显示",
            )?;
            return Ok(top + h + 24.);
        }
        let h = if m.light { 186. } else { 189. };
        let card = rect(X, top, w, h);
        self.p.water(card, 18., m.light, 0.75)?;
        let retry =
            !m.online.plugins.is_empty() || (!m.online.ready && !m.online.status.is_empty());
        let (heading, description) = if retry {
            if m.online.selected.is_empty() {
                (
                    "当前处于离线状态",
                    "暂时无法拉取在线音乐平台推荐，请检查网络连接后点击刷新，或直接导入本地无损音频聆听。",
                )
            } else {
                (
                    "当前音源暂时无法拉取推荐",
                    "该音乐声源当前网络请求超时或暂未返回推荐数据，请稍后重试，或切换回全部声源浏览。",
                )
            }
        } else {
            (
                "欢迎使用 Coda-Omni 纯净音乐播放器",
                "本程序默认不含内置商业音乐源。您可以前往「音乐平台与插件中心」按需点击下载所需的音乐平台扩展，或直接导入本地无损音频畅听。",
            )
        };
        self.p.text(
            heading,
            rect(X, top + 28., w, 34.),
            20.,
            CenterBold,
            c,
            0.95,
        )?;
        self.p.text(
            description,
            rect(cx - 270., top + 64., 540., 40.),
            13.,
            Paragraph,
            c,
            0.62,
        )?;
        let (text, cmd, primary_w) = if retry {
            ("重新连接刷新", Cmd::Refresh, 112.)
        } else {
            ("前往下载音乐平台插件", Cmd::Go(Page::Sources), 162.)
        };
        let back_all = retry && !m.online.selected.is_empty();
        let back_w = if back_all { 104. } else { 0. };
        let import_w = 126.;
        let total_w = primary_w + 10. + if back_all { back_w + 10. } else { 0. } + import_w;
        let y = top + if m.light { 122. } else { 123. };
        let mut x = cx - total_w * 0.5;
        primary(&self.p, m, rect(x, y, primary_w, 34.), text, cmd)?;
        x += primary_w + 10.;
        if back_all {
            self.material_button(
                m,
                rect(x, y, back_w, 34.),
                "返回全部声源",
                Cmd::Choose(None),
                Variant::Standalone,
            )?;
            x += back_w + 10.;
        }
        self.material_button(
            m,
            rect(x, y, import_w, 34.),
            "导入本地无损音乐",
            Cmd::Files,
            Variant::Standalone,
        )?;
        Ok(top + h + 24.)
    }
}
