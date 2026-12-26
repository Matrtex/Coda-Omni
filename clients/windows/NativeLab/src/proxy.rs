// 原生设置页的网络与代理水卡布局、连接测试和应用操作，复用全局按钮反馈与明暗配色。
use crate::{
    glass::Variant,
    model::Model,
    paint::{Font::*, *},
    shell::{Cmd, Edit},
    view::{ink, Scene},
    widgets::{primary, water_card},
};
use windows::core::Result;

const X: f32 = 276.;
const CARD_RADIUS: f32 = 18.;
const PAD_X: f32 = 20.;
const PAD_Y: f32 = 16.;
const ROW_H: f32 = 37.;
const ACTION_H: f32 = 33.;
const CUSTOM_H: f32 = 66.;
const GAP_DIV: f32 = 14.;
const AFTER_DIV: f32 = 15.;
const PROBE_TOP: f32 = 12.;
const PROBE_H: f32 = 34.;
const PROBE_GAP: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ProxyCardLayout {
    pub(crate) card_top: f32,
    pub(crate) card_h: f32,
    pub(crate) mode_y: f32,
    pub(crate) scope_div_y: Option<f32>,
    pub(crate) scope_y: Option<f32>,
    pub(crate) custom_div_y: Option<f32>,
    pub(crate) custom_y: Option<f32>,
    pub(crate) action_div_y: f32,
    pub(crate) action_y: f32,
    pub(crate) probes_y: Option<f32>,
    pub(crate) probe_cols: usize,
    pub(crate) next_top: f32,
}

pub(crate) fn pill_width(text: &str, pad: f32) -> f32 {
    let w: f32 = text
        .chars()
        .map(|ch| if ch.is_ascii() { 7.0 } else { 12.5 })
        .sum();
    (w + pad).ceil().max(54.)
}

pub(crate) fn right_pills<const N: usize>(
    right: f32,
    y: f32,
    h: f32,
    gap: f32,
    widths: [f32; N],
) -> ([Rect; N], f32) {
    let total: f32 = widths.iter().sum::<f32>() + gap * (N.saturating_sub(1) as f32);
    let mut x = right - total;
    let start = x;
    let mut rects = [rect(0., 0., 0., 0.); N];
    for i in 0..N {
        rects[i] = rect(x, y, widths[i], h);
        x += widths[i] + gap;
    }
    (rects, start)
}

pub(crate) fn proxy_card_layout(
    top: f32,
    inner_w: f32,
    show_scope: bool,
    show_custom: bool,
    probe_count: usize,
) -> ProxyCardLayout {
    let card_top = top + 36.;
    let mut cur = card_top + PAD_Y;
    let mode_y = cur;
    cur += ROW_H;

    let (scope_div_y, scope_y) = if show_scope {
        let div = cur + GAP_DIV;
        let row = div + AFTER_DIV;
        cur = row + ROW_H;
        (Some(div), Some(row))
    } else {
        (None, None)
    };
    let (custom_div_y, custom_y) = if show_custom {
        let div = cur + GAP_DIV;
        let row = div + AFTER_DIV;
        cur = row + CUSTOM_H;
        (Some(div), Some(row))
    } else {
        (None, None)
    };

    let action_div_y = cur + GAP_DIV;
    let action_y = action_div_y + AFTER_DIV;
    cur = action_y + ACTION_H;

    let probe_cols = if inner_w >= 640. {
        3
    } else if inner_w >= 380. {
        2
    } else {
        1
    };
    let probes_y = (probe_count > 0).then(|| {
        let start = cur + PROBE_TOP;
        let rows = probe_count.div_ceil(probe_cols);
        cur = start + rows as f32 * PROBE_H + rows.saturating_sub(1) as f32 * PROBE_GAP;
        start
    });
    let card_h = cur + PAD_Y - card_top;
    ProxyCardLayout {
        card_top,
        card_h,
        mode_y,
        scope_div_y,
        scope_y,
        custom_div_y,
        custom_y,
        action_div_y,
        action_y,
        probes_y,
        probe_cols,
        next_top: card_top + card_h + 22.,
    }
}

fn proxy_badge_text(
    mode: &str,
    address: &str,
    loaded: bool,
    ready: bool,
    dirty: bool,
    effective: Option<&str>,
) -> String {
    if !loaded {
        return if ready {
            "等待读取代理"
        } else {
            "跟随系统（待同步）"
        }
        .into();
    }
    match mode {
        "direct" => if dirty {
            "待生效：直连模式"
        } else {
            "直连模式"
        }
        .into(),
        "custom" if dirty => format!("待生效 · {address}"),
        _ if dirty => "待生效 · 跟随系统".into(),
        _ => effective.map_or_else(
            || "未启用代理（直连）".into(),
            |addr| format!("生效代理 · {addr}"),
        ),
    }
}

fn proxy_mode_summary(mode: &str, loaded: bool) -> &'static str {
    if !loaded {
        return "仅更改播放器的网络连接，Windows 系统设置保持不变";
    }
    match mode {
        "custom" => "使用下方手动配置的 HTTP / HTTPS / SOCKS5 代理服务器",
        "direct" => "所有在线音源与更新请求全部直连，忽略系统代理配置",
        _ => "跟随 Windows 系统代理设置，不修改系统全局网络配置",
    }
}

fn proxy_scope_hint(global: bool) -> &'static str {
    if global {
        "全部应用更新、海外音乐插件与国内曲库插件统一经由代理访问"
    } else {
        "应用更新和海外音乐插件使用代理，国内曲库插件直连"
    }
}

fn proxy_status_hint<'a>(ready: bool, message: &'a str, status: &'a str) -> &'a str {
    if ready && !message.is_empty() {
        message
    } else if !ready && !status.is_empty() {
        status
    } else {
        "默认跟随 Windows 系统代理，并仅对应用更新与海外音乐插件启用智能分流"
    }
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
    fn proxy_pill(
        &mut self,
        m: &mut Model,
        r: Rect,
        text: &str,
        cmd: Cmd,
        active: bool,
        disabled: bool,
    ) -> Result<()> {
        if r.bottom <= 0. || r.top >= self.h {
            return Ok(());
        }
        if disabled {
            let c = ink(m);
            self.p.fill(
                r,
                (r.bottom - r.top) * 0.5,
                c,
                if active { 0.14 } else { 0.05 },
            );
            return self.p.text(text, r, 12.5, Center, c, 0.48);
        }
        if active {
            primary(&self.p, m, r, text, cmd)
        } else {
            self.material_button(m, r, text, cmd, Variant::Standalone)
        }
    }

    fn proxy_chip_row<const N: usize>(
        &mut self,
        m: &mut Model,
        row: (f32, f32, f32),
        title: &str,
        desc: &str,
        chips: [(&str, OptionKey, bool); N],
        busy: bool,
    ) -> Result<()> {
        let (ix, ir, y) = row;
        if y + ROW_H <= 0. || y >= self.h {
            return Ok(());
        }
        let widths = chips.map(|(text, _, _)| pill_width(text, 26.));
        let (rects, left_edge) = right_pills(ir, y + (ROW_H - 28.) * 0.5, 28., 8., widths);
        let tw = (left_edge - ix - 16.).max(0.);
        let c = ink(m);
        self.p
            .text(title, rect(ix, y, tw, 19.), 14.5, Bold, c, 0.95)?;
        self.p
            .text(desc, rect(ix, y + 20., tw, 17.), 12., Text, c, 0.62)?;
        for (r, (text, key, selected)) in rects.into_iter().zip(chips) {
            self.proxy_pill(m, r, text, Cmd::Proxy(key), selected, busy)?;
        }
        Ok(())
    }

    pub fn proxy_settings(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        use OptionKey::*;
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;
        let c = ink(m);
        let div_a = if m.light { 0.04 } else { 0.08 };
        let badge_a = if m.light { 0.045 } else { 0.086 };
        let inset_a = if m.light { 0.035 } else { 0.07 };

        let (busy, dirty, global) = (
            m.online.proxy.busy,
            m.online.proxy.dirty,
            m.online.proxy.global(),
        );
        let mode = m.online.proxy.mode().to_owned();
        let address = m.online.proxy.address();
        let (custom, direct, loaded) = (mode == "custom", mode == "direct", !mode.is_empty());
        let probes = m.online.proxy.probes.clone();
        let layout = proxy_card_layout(top, iw, !direct, custom, probes.len());

        if top + 24. > 0. && top < self.h {
            self.p
                .text("网络与代理", rect(X, top, 180., 24.), 18., Bold, c, 0.95)?;
            let badge = proxy_badge_text(
                &mode,
                &address,
                loaded,
                m.online.ready,
                dirty,
                m.online.proxy.effective.as_deref(),
            );
            let bw = pill_width(&badge, 20.).clamp(80., (w - 140.).max(80.));
            let br = rect(X + w - bw, top + 1., bw, 22.);
            self.p.fill(br, 10., c, badge_a);
            self.p.text(&badge, br, 11.5, CenterBold, c, 0.62)?;
        }

        let card = rect(X, layout.card_top, w, layout.card_h);
        if card.bottom <= 0. || card.top >= self.h {
            return Ok(layout.next_top);
        }
        water_card(&self.p, m, card, CARD_RADIUS)?;

        self.proxy_chip_row(
            m,
            (ix, ir, layout.mode_y),
            "代理模式",
            proxy_mode_summary(&mode, loaded),
            [
                ("跟随系统", System, !direct && !custom),
                ("自定义代理", Custom, custom),
                ("直连", Direct, direct),
            ],
            busy,
        )?;

        if let (Some(div_y), Some(y)) = (layout.scope_div_y, layout.scope_y) {
            if div_y + 1. > 0. && div_y < self.h {
                self.p.fill(rect(ix, div_y, iw, 0.7), 0., c, div_a);
            }
            self.proxy_chip_row(
                m,
                (ix, ir, y),
                "代理生效范围",
                proxy_scope_hint(global),
                [
                    ("智能分流（推荐）", Overseas, !global),
                    ("全局代理", Global, global),
                ],
                busy,
            )?;
        }

        if let (Some(div_y), Some(y)) = (layout.custom_div_y, layout.custom_y) {
            if div_y + 1. > 0. && div_y < self.h {
                self.p.fill(rect(ix, div_y, iw, 0.7), 0., c, div_a);
            }
            if y + CUSTOM_H > 0. && y < self.h {
                let panel = rect(ix, y, iw, CUSTOM_H);
                self.p.fill(panel, 14., c, inset_a);
                if !m.light {
                    self.p.edge(panel, 14., 0xffffff, 0.05);
                }
                let bw = pill_width("编辑地址", 26.);
                let btn = rect(ir - 14. - bw, y + (CUSTOM_H - 30.) * 0.5, bw, 30.);
                let tw = (btn.left - (ix + 14.) - 14.).max(0.);
                let addr = if address.is_empty() {
                    "自定义代理服务器：未配置地址".to_owned()
                } else {
                    format!("自定义代理服务器：{address}")
                };
                self.p
                    .text(&addr, rect(ix + 14., y + 12., tw, 20.), 13., Bold, c, 0.92)?;
                self.p.text(
                    "支持 HTTP、HTTPS 和 SOCKS5。请输入主机和端口，请勿填写密码。",
                    rect(ix + 14., y + 35., tw, 19.),
                    12.,
                    Text,
                    c,
                    0.62,
                )?;
                self.proxy_pill(m, btn, "编辑地址", Cmd::Input(Edit::Proxy), false, busy)?;
            }
        }

        if layout.action_div_y + 1. > 0. && layout.action_div_y < self.h {
            self.p
                .fill(rect(ix, layout.action_div_y, iw, 0.7), 0., c, div_a);
        }
        let ay = layout.action_y;
        if ay + ACTION_H > 0. && ay < self.h {
            let reload = if dirty {
                "放弃更改"
            } else {
                "刷新配置"
            };
            let test = if busy {
                "测试中…"
            } else {
                "测试连通性"
            };
            let save = "保存并立即生效";
            let (rects, left_edge) = right_pills(
                ir,
                ay + (ACTION_H - 32.) * 0.5,
                32.,
                8.,
                [
                    pill_width(reload, 26.),
                    pill_width(test, 28.),
                    pill_width(save, 32.),
                ],
            );
            let hint = proxy_status_hint(m.online.ready, &m.online.proxy.message, &m.online.status)
                .to_owned();
            self.p.text(
                &hint,
                rect(ix, ay, (left_edge - ix - 16.).max(0.), ACTION_H),
                12.,
                Text,
                c,
                0.62,
            )?;
            self.proxy_pill(m, rects[0], reload, Cmd::Proxy(Reload), false, busy)?;
            self.proxy_pill(m, rects[1], test, Cmd::Proxy(Test), false, busy)?;
            self.proxy_pill(m, rects[2], save, Cmd::Proxy(Save), true, busy)?;
        }

        if let Some(py) = layout.probes_y {
            let cols = layout.probe_cols;
            let cell_w = (iw - PROBE_GAP * (cols.saturating_sub(1) as f32)) / cols as f32;
            for (idx, (line, ok)) in probes.iter().enumerate() {
                let rx = ix + (idx % cols) as f32 * (cell_w + PROBE_GAP);
                let ry = py + (idx / cols) as f32 * (PROBE_H + PROBE_GAP);
                if ry + PROBE_H <= 0. || ry >= self.h {
                    continue;
                }
                let cell = rect(rx, ry, cell_w, PROBE_H);
                self.p.fill(cell, 11., c, inset_a);
                if !m.light {
                    self.p.edge(cell, 11., 0xffffff, 0.05);
                }
                let dot = if *ok { 0x34b866 } else { 0xfa4656 };
                self.p.fill(
                    rect(rx + 11., ry + (PROBE_H - 7.) * 0.5, 7., 7.),
                    3.5,
                    dot,
                    0.95,
                );
                self.p.text(
                    line,
                    rect(rx + 25., ry, (cell_w - 35.).max(0.), PROBE_H),
                    12.,
                    Text,
                    c,
                    0.82,
                )?;
            }
        }
        Ok(layout.next_top)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proxy_layout_matches_wpf_metrics_and_handles_modes() {
        let base = proxy_card_layout(468., 928., true, false, 0);
        assert_eq!(
            (base.card_top, base.card_h, base.next_top),
            (504., 197., 723.)
        );
        assert_eq!((base.scope_div_y, base.action_div_y), (Some(571.), 637.));

        let direct = proxy_card_layout(468., 928., false, false, 0);
        assert!(direct.scope_y.is_none());
        assert_eq!(direct.card_h, base.card_h - (ROW_H + GAP_DIV + AFTER_DIV));

        let custom = proxy_card_layout(468., 928., true, true, 0);
        assert!(custom.custom_y.is_some());
        assert_eq!(
            custom.card_h,
            base.card_h + (CUSTOM_H + GAP_DIV + AFTER_DIV)
        );

        let three = proxy_card_layout(468., 928., true, false, 3);
        assert_eq!(
            (three.probe_cols, three.card_h),
            (3, base.card_h + PROBE_TOP + PROBE_H)
        );
        let four = proxy_card_layout(468., 928., true, false, 4);
        assert_eq!(
            four.card_h,
            base.card_h + PROBE_TOP + PROBE_H * 2. + PROBE_GAP
        );
    }

    #[test]
    fn right_pills_align_right_without_overlap() {
        let (rects, start) = right_pills(1200., 524., 28., 8., [76., 89., 54.]);
        assert_eq!((rects[0].left, rects[2].right), (start, 1200.));
        for pair in rects.windows(2) {
            assert_eq!(pair[0].right + 8., pair[1].left);
        }
    }

    #[test]
    fn proxy_copy_excludes_legacy_hot_terms() {
        let samples = [
            proxy_badge_text(
                "system",
                "",
                true,
                true,
                false,
                Some("http://127.0.0.1:1080"),
            ),
            proxy_badge_text("custom", "http://127.0.0.1:7890", true, true, false, None),
            proxy_badge_text("direct", "", true, true, true, None),
            proxy_badge_text("", "", false, false, false, None),
            proxy_mode_summary("system", true).into(),
            proxy_mode_summary("custom", true).into(),
            proxy_mode_summary("direct", true).into(),
            proxy_scope_hint(false).into(),
            proxy_scope_hint(true).into(),
            proxy_status_hint(false, "", "").into(),
        ];
        assert_eq!(samples[0], "生效代理 · http://127.0.0.1:1080");
        let banned = [concat!("热", "更新"), concat!("热", "刷新")];
        for text in samples {
            for word in banned {
                assert!(!text.contains(word), "包含禁用词: {text}");
            }
        }
    }
}
