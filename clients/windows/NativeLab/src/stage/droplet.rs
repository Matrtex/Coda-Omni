// 播放大屏按需凝结液态玻璃水珠：有界 320ms 黏性形变状态机与统一深浅液态玻璃合成。
use super::{
    dock::{draw_ellipsis, quality_trigger_width},
    droplet_content::{render_quality_droplet, render_tools_droplet, render_volume_droplet},
    layout::StageLayout,
    theme::Theme,
};
use crate::{
    glass::{self, Variant},
    interactions::scaled,
    model::{Action, Model},
    paint::{Font::*, *},
    shell::{Cmd, Tween},
    view::Scene,
    widgets::volume_glyph,
};
use std::f32::consts::PI;
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StageDroplet {
    Quality,
    Volume,
    Tools,
}

#[derive(Default)]
pub struct DropletState {
    pub active: Option<StageDroplet>,
    pub leaving: bool,
    pub progress: Tween,
    pub fade: Tween,
    pub scroll: f32,
    pub scroll_to: f32,
    pub scroll_limit: f32,
}

impl DropletState {
    pub fn open(&mut self, kind: StageDroplet) {
        if self.active != Some(kind) {
            self.active = Some(kind);
            self.progress = Tween::default();
            self.fade = Tween::default();
            self.scroll = 0.;
            self.scroll_to = 0.;
            self.scroll_limit = 0.;
        }
        self.leaving = false;
    }

    pub fn toggle(&mut self, kind: StageDroplet) {
        if self.active == Some(kind) && !self.leaving {
            self.close();
        } else {
            self.open(kind);
        }
    }

    pub fn close(&mut self) {
        if self.active.is_some() {
            self.leaving = true;
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_open(&self) -> bool {
        self.active.is_some() && !self.leaving
    }

    pub fn visible(&self) -> bool {
        self.active.is_some() && (self.progress.v > 0.001 || self.fade.v > 0.001 || !self.leaving)
    }

    pub fn active_if_visible(&self) -> Option<StageDroplet> {
        self.visible().then_some(self.active).flatten()
    }

    pub fn moving(&self) -> bool {
        self.progress.active()
            || self.fade.active()
            || (self.scroll_to - self.scroll).abs() > 0.25
    }

    pub fn tick(&mut self, dt: f32) {
        let shown = self.active.is_some() && !self.leaving;
        // 展开 320ms BackEase（amp=0.22），收起 210ms EaseOut，到达终点即归零唤醒。
        self.progress.spring(shown, dt, 0.32, 0.21, 0.22);
        self.fade.step(shown, dt, 0.18, 0.15);
        let diff = self.scroll_to - self.scroll;
        if diff.abs() > 0.25 {
            self.scroll += diff * (1. - (-16. * dt.max(0.)).exp());
        } else {
            self.scroll = self.scroll_to;
        }
        if self.leaving && self.progress.v <= 0.001 && self.fade.v <= 0.001 {
            self.reset();
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ViscousPose {
    pub orb: Rect,
    pub orb_r: f32,
    pub panel: Rect,
    pub panel_r: f32,
    pub smooth_k: f32,
    pub content_alpha: f32,
}

/// 根据有界动画进度计算触发水珠、上升浮层与解析 `smax` 黏性液颈半径。
pub(super) fn viscous_pose(
    kind: StageDroplet,
    anchor: Rect,
    target: Rect,
    progress: f32,
    fade: f32,
) -> ViscousPose {
    let t = progress.clamp(0., 1.15);
    let tc = progress.clamp(0., 1.);
    let orb_scale = 0.64 + 0.36 * tc;
    let orb = scaled(anchor, orb_scale, 0.);
    let orb_r = ((orb.bottom - orb.top) * 0.5).max(1.);

    let s = (0.38 + 0.62 * t).clamp(0.32, 1.05);
    let pw = (target.right - target.left) * s;
    let ph = (target.bottom - target.top) * s;
    let dy = 34. * (1. - t);
    let bottom = target.bottom + dy;
    let top = bottom - ph;
    let (left, right) = match kind {
        StageDroplet::Quality => (target.left, target.left + pw),
        StageDroplet::Volume => {
            let cx = (target.left + target.right) * 0.5;
            (cx - pw * 0.5, cx + pw * 0.5)
        }
        StageDroplet::Tools => (target.right - pw, target.right),
    };
    let panel = Rect {
        left,
        top,
        right,
        bottom,
    };
    let panel_r = match kind {
        StageDroplet::Volume => 24. * s.min(1.),
        _ => 20. * s.min(1.),
    };
    // 动画中段生成连续液态拉丝，静息展开态 (tc=1) 与关闭态 (tc=0) 平滑收缩归零。
    let smooth_k = if tc <= 0.01 || tc >= 0.99 {
        0.
    } else {
        24. * (PI * tc).sin().powf(0.85)
    };
    let content_alpha = ((fade - 0.15) / 0.85).clamp(0., 1.);
    ViscousPose {
        orb,
        orb_r,
        panel,
        panel_r,
        smooth_k,
        content_alpha,
    }
}

pub(super) fn render_droplet(
    scene: &mut Scene,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    id: usize,
    current: bool,
) -> Result<()> {
    let Some(kind) = m.shell.droplet.active else {
        return Ok(());
    };
    let progress = m.shell.droplet.progress.v;
    let fade = m.shell.droplet.fade.v.clamp(0., 1.);
    if fade <= 0.001 && progress <= 0.001 {
        return Ok(());
    }
    let interactive = !m.shell.droplet.leaving;
    let light = theme.light;
    let remote = m.shell.streams.contains_key(&id);
    let (q_label, dot_col, can_pick, q_width) = quality_trigger_width(m, id, current, remote);
    let q_anchor = layout.quality_trigger(q_width);

    let (anchor, target) = match kind {
        StageDroplet::Quality => {
            let count = if !m.online.quality_options.is_empty() {
                m.online.quality_options.len()
            } else {
                m.online.qualities.len().max(1)
            };
            (q_anchor, StageLayout::quality_popover(scene.w, scene.h, count))
        }
        StageDroplet::Volume => (layout.volume_trigger, layout.volume_droplet(scene.w, scene.h)),
        StageDroplet::Tools => (layout.tools_trigger, layout.tools_droplet(scene.w, scene.h)),
    };
    let pose = viscous_pose(kind, anchor, target, progress, fade);

    // 1. 统一深浅液态玻璃材质通道（Variant::Pill + src/glass.rs + effects.hlsl）：单次局部模糊 + 黏性 SDF 合成。
    scene.gpu.droplet_surface(
        pose.panel,
        pose.panel_r,
        pose.orb,
        pose.orb_r,
        pose.smooth_k,
        light,
        fade,
        Variant::Pill,
        0.16 * (1. - progress.clamp(0., 1.)),
    )?;

    // 2. 点击外部收起水珠；同时保留底部三个触发点以便单次点击直接切换至另一水珠。
    if interactive {
        m.register(rect(0., 0., scene.w, scene.h), Action::Do(Cmd::CloseDroplet));
        if can_pick {
            m.register(q_anchor, Action::Do(Cmd::StageDroplet(StageDroplet::Quality)));
        }
        m.register(
            layout.volume_trigger,
            Action::Do(Cmd::StageDroplet(StageDroplet::Volume)),
        );
        m.register(
            layout.tools_trigger,
            Action::Do(Cmd::StageDroplet(StageDroplet::Tools)),
        );
        m.register(pose.panel, Action::Do(Cmd::Block));
    }

    // 3. 绘制触发点凝结微珠内部前景（使用 glass::ink 对齐统一深浅对比度）。
    let p = &scene.p;
    let (fg, fg_a) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    let orb_a = fade.clamp(0., 1.);
    match kind {
        StageDroplet::Quality => {
            let text_left = pose.orb.left + 11.;
            p.text(
                &q_label,
                rect(
                    text_left,
                    pose.orb.top,
                    (pose.orb.right - text_left - 18.).max(1.),
                    pose.orb.bottom - pose.orb.top,
                ),
                11.,
                Bold,
                fg,
                fg_a * orb_a,
            )?;
            if can_pick {
                p.text(
                    "\u{e70d}",
                    rect(
                        pose.orb.right - 19.,
                        pose.orb.top + 0.5,
                        11.,
                        pose.orb.bottom - pose.orb.top,
                    ),
                    9.5,
                    Icon,
                    sub,
                    sub_a * orb_a,
                )?;
            }
        }
        StageDroplet::Volume => {
            p.text(
                volume_glyph(m.media.volume()),
                pose.orb,
                16.,
                Icon,
                fg,
                fg_a * orb_a,
            )?;
        }
        StageDroplet::Tools => {
            draw_ellipsis(
                p,
                pose.orb,
                fg,
                fg_a * orb_a,
                light,
                false,
            );
        }
    }

    // 4. 在连续圆角裁切层内绘制展开水珠内容。
    if pose.content_alpha <= 0.005 {
        return Ok(());
    }
    p.layer(pose.panel, pose.panel_r, pose.content_alpha)?;
    let mut hovered_tip = None;
    let res = match kind {
        StageDroplet::Quality => {
            match render_quality_droplet(p, m, pose.panel, light, dot_col, interactive) {
                Ok(tip) => {
                    hovered_tip = tip;
                    Ok(())
                }
                Err(e) => Err(e),
            }
        }
        StageDroplet::Volume => render_volume_droplet(p, m, pose.panel, light, interactive),
        StageDroplet::Tools => render_tools_droplet(p, m, pose.panel, light, current, interactive),
    };
    p.pop();
    if res.is_ok() {
        if let Some((anchor, tip)) = hovered_tip {
            crate::panel::draw_disabled_tooltip(p, anchor, &tip, light, scene.w, scene.h)?;
        }
    }
    res
}
