// 原生设置页的代理草稿、连接测试和应用操作，复用全局按钮反馈与明暗配色。
use crate::{
    model::Model,
    paint::{Font::*, *},
    shell::{Cmd, Edit},
    view::{ink, Scene},
    widgets::label,
};
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionKey {
    System,
    Direct,
    Custom,
    Overseas,
    Global,
    Reload,
    Save,
    Test,
}

impl Model {
    pub fn proxy_command(&mut self, key: OptionKey) {
        use OptionKey::*;
        match key {
            System => self.online.proxy.change(Some("system"), None),
            Direct => self.online.proxy.change(Some("direct"), None),
            Custom => self.online.proxy.change(Some("custom"), None),
            Overseas => self.online.proxy.change(None, Some(false)),
            Global => self.online.proxy.change(None, Some(true)),
            Reload => self.online.reset_proxy(),
            Save => self.online.apply_proxy(false),
            Test => self.online.apply_proxy(true),
        }
    }
}

impl Scene {
    pub fn proxy_settings(&self, m: &mut Model, mut top: f32) -> Result<f32> {
        use OptionKey::*;
        let x = 276.;
        let w = self.w - x - 36.;
        let p = &self.p;
        let c = ink(m);
        let busy = m.online.proxy.busy;
        let dirty = m.online.proxy.dirty;
        let global = m.online.proxy.global();
        let custom = m.online.proxy.mode() == "custom";
        let direct = m.online.proxy.mode() == "direct";
        let loaded = !m.online.proxy.mode().is_empty();
        let chip = |m: &mut Model, r: Rect, name: &str, cmd: Cmd, selected: bool| {
            if selected {
                p.fill(r, 16., 0xfa2d48, if m.light { 0.16 } else { 0.26 });
            }
            if busy {
                p.text(name, r, 12.5, Center, c, 0.48)
            } else {
                label(p, m, r, name, cmd)
            }
        };
        p.text("网络代理", rect(x, top, w - 108., 32.), 19., Bold, c, 0.93)?;
        chip(
            m,
            rect(x + w - 102., top, 102., 32.),
            if dirty {
                "放弃更改"
            } else {
                "刷新配置"
            },
            Cmd::Proxy(Reload),
            false,
        )?;
        top += 40.;
        p.text(
            "仅更改播放器的网络连接，Windows 系统设置保持不变。",
            rect(x, top, w, 26.),
            12.,
            Text,
            c,
            0.62,
        )?;
        top += 36.;
        if loaded {
            let step = ((w - 78.) / 3.).min(120.);
            p.text("连接方式", rect(x, top, 76., 32.), 13., Text, c, 0.85)?;
            for (i, (text, key, selected)) in [
                ("跟随系统", System, !direct && !custom),
                ("直接连接", Direct, direct),
                ("自定义", Custom, custom),
            ]
            .into_iter()
            .enumerate()
            {
                chip(
                    m,
                    rect(x + 78. + step * i as f32, top, step - 8., 32.),
                    text,
                    Cmd::Proxy(key),
                    selected,
                )?;
            }
            top += 45.;
            if custom {
                p.text(
                    &m.online.proxy.address(),
                    rect(x, top, w - 125., 32.),
                    13.,
                    Text,
                    c,
                    0.92,
                )?;
                chip(
                    m,
                    rect(x + w - 102., top, 102., 32.),
                    "编辑地址",
                    Cmd::Input(Edit::Proxy),
                    false,
                )?;
                top += 37.;
                p.text(
                    "支持 HTTP、HTTPS 和 SOCKS5。请输入主机和端口，请勿填写密码。",
                    rect(x, top, w, 25.),
                    12.,
                    Text,
                    c,
                    0.63,
                )?;
                top += 35.;
            }
            if !direct {
                p.text("代理范围", rect(x, top, 76., 32.), 13., Text, c, 0.85)?;
                for (i, (text, key, selected)) in [
                    ("智能分流", Overseas, !global),
                    ("全局代理", Global, global),
                ]
                .into_iter()
                .enumerate()
                {
                    chip(
                        m,
                        rect(x + 78. + step * i as f32, top, step - 8., 32.),
                        text,
                        Cmd::Proxy(key),
                        selected,
                    )?;
                }
                top += 45.;
            }
            chip(
                m,
                rect(x, top, 112., 32.),
                "测试连接",
                Cmd::Proxy(Test),
                false,
            )?;
            chip(
                m,
                rect(x + 121., top, 112., 32.),
                "应用配置",
                Cmd::Proxy(Save),
                dirty,
            )?;
            top += 42.;
        }
        let msg = if m.online.ready {
            &m.online.proxy.message
        } else {
            &m.online.status
        };
        p.text(msg, rect(x, top, w, 28.), 12.5, Text, c, 0.74)?;
        top += 30.;
        for (line, ok) in &m.online.proxy.probes {
            let color = if *ok { 0x34b866 } else { 0xfa4656 };
            p.fill(rect(x + 2., top + 10., 8., 8.), 4., color, 0.95);
            p.text(line, rect(x + 20., top, w - 20., 28.), 12.5, Text, c, 0.78)?;
            top += 29.;
        }
        Ok(top + 16.)
    }
}
