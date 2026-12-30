// 高级选项内单独管理洛雪脚本，不混入可登录、检索与排序的普通平台。
use super::*;

impl Scene {
    pub(super) fn lx_group(&mut self, m: &mut Model, top: f32, w: f32) -> Result<f32> {
        let c = ink(m);
        let indices: Vec<_> = m
            .online
            .plugins
            .iter()
            .enumerate()
            .filter_map(|(i, p)| p.lx.then_some(i))
            .collect();
        let narrow = w < 550.;
        let head = if narrow { 109. } else { 70. };
        let status = &m.online.lx_status;
        let height = head + if status.is_empty() { 0. } else { 26. } + indices.len() as f32 * 56.;
        self.p
            .fill(rect(X, top, w, height), 16., index::paper(m), 1.);
        let width = if narrow { w - 32. } else { w - 260. };
        self.p.text(
            "洛雪自定义音源 · LX",
            rect(X + 16., top + 11., width, 21.),
            13.,
            Bold,
            c,
            0.96,
        )?;
        self.p.text(
            "为匹配的插件曲目补充播放地址 · 仅导入可信脚本（≤ 2 MB）",
            rect(X + 16., top + 34., width, 19.),
            11.5,
            Text,
            c,
            0.64,
        )?;
        if !status.is_empty() {
            self.p.text(
                status,
                rect(X + 16., top + head - 5., w - 32., 20.),
                12.,
                Text,
                c,
                0.86,
            )?;
        }
        let js_w = self.index_action_width("本地 JS 导入");
        let url_w = self.index_action_width("URL 导入");
        let y = top + if narrow { 63. } else { 20. };
        let (js_x, url_x) = if narrow {
            (X + 16., X + 16. + js_w + 8.)
        } else {
            let ux = X + w - 20. - url_w;
            (ux - 8. - js_w, ux)
        };
        self.index_action(
            m,
            rect(js_x, y, js_w, 30.),
            "本地 JS 导入",
            Cmd::LxFile,
            false,
            false,
        )?;
        self.index_action(
            m,
            rect(url_x, y, url_w, 30.),
            "URL 导入",
            Cmd::Input(Edit::LxUrl),
            false,
            false,
        )?;
        let mut y = top + height - indices.len() as f32 * 56.;
        for i in indices {
            let p = &m.online.plugins[i];
            let enabled = p.enabled;
            self.p.fill(rect(X + 16., y, w - 32., 0.6), 0., c, 0.08);
            self.p.text(
                &format!("{}  {}", p.name, p.version_badge()),
                rect(X + 16., y + 7., w - 184., 20.),
                14.,
                Semi,
                c,
                1.,
            )?;
            self.p.text(
                &p.description,
                rect(X + 16., y + 28., w - 184., 19.),
                11.5,
                Text,
                c,
                0.65,
            )?;
            self.index_action(
                m,
                rect(X + w - 154., y + 14., 64., 28.),
                if enabled { "停用" } else { "启用" },
                Cmd::Enable(i),
                false,
                false,
            )?;
            self.index_action(
                m,
                rect(X + w - 78., y + 14., 64., 28.),
                "删除",
                Cmd::Pop(Panel::RemovePlugin(i)),
                false,
                false,
            )?;
            y += 56.;
        }
        Ok(top + height)
    }
}
