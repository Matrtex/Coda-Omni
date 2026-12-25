// 右上角悬停展开液态玻璃控制簇：静息三微点、浏览态设置与主题工具、舞台态精简三键与关闭红底。
use super::icon_tone;
use crate::{
    glass::Variant,
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::Cmd,
    view::{ink, Scene},
};
use windows::core::Result;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CaptionSlots {
    pub min: Rect,
    pub max: Rect,
    pub close: Rect,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TitlebarLayout {
    pub(super) hot: Rect,
    pub(super) pill: Rect,
    pub(super) show_utility: bool,
    pub(super) divider: Option<Rect>,
}

/// 统一计算右上角 `[−][□][×]` 可见绘制区与点击热点区（恢复/最大化、浏览/舞台完全同源）。
pub(crate) fn caption_slots(w: f32, maximized: bool, k: f32) -> CaptionSlots {
    let right = w - 10.;
    let shift = if maximized { 3. } else { 0. };
    // BackEase 过冲时 k 可能略大于 1.0，钳制到 1.0 防止按钮命中区反向漂移。
    let slide_x = 10. * (1. - k.clamp(0., 1.));
    let y = 11. - shift;
    CaptionSlots {
        min: rect(right - 95. + slide_x, y, 30., 28.),
        max: rect(right - 65. + slide_x, y, 30., 28.),
        close: rect(right - 35. + slide_x, y, 30., 28.),
    }
}

pub(super) fn titlebar_layout(w: f32, stage_open: bool, k: f32) -> TitlebarLayout {
    let right = w - 10.;
    let show_utility = !stage_open;
    let full_width = if show_utility { 169. } else { 100. };
    let hot_w = full_width + 16.;
    let hot = rect(right - hot_w, 0., hot_w + 10., 49.);
    let kc = k.clamp(0., 1.06);
    let pw = full_width * (0.44 + 0.56 * kc);
    let ph = 32. * (0.92 + 0.08 * kc);
    let pill = rect(right - pw, 9. + (32. - ph) * 0.5, pw, ph);
    let divider =
        show_utility.then(|| rect(right - 101. + 10. * (1. - k.clamp(0., 1.)), 19., 1., 12.));
    TitlebarLayout {
        hot,
        pill,
        show_utility,
        divider,
    }
}

impl Scene {
    pub fn titlebar(&mut self, m: &mut Model) -> Result<()> {
        let k = m.shell.chrome.v;
        let light = m.light;
        let c = ink(m);
        let stage_open = m.stage.open;
        let settings_active = m.page == Page::Settings;
        let mut layout = titlebar_layout(self.w, stage_open, k);
        let maximized = m.shell.maximized;
        let shift = if maximized { 3. } else { 0. };
        layout.pill.top -= shift;
        layout.pill.bottom -= shift;
        if let Some(divider) = &mut layout.divider {
            divider.top -= shift;
            divider.bottom -= shift;
        }
        let right = self.w - 10.;
        m.shell.area = Some(layout.hot);
        m.register(layout.hot, Action::Do(Cmd::Block));

        // 1. 静息三微点：悬停时先快速缩至 0.55x 并淡出（对齐 TopBarWindowControls IdleDotsPanel）。
        let dot_alpha = (1. - k * 2.2).clamp(0., 1.) * if light { 0.28 } else { 0.34 };
        if dot_alpha > 0.001 {
            let dot_color = if light { 0x161822 } else { 0xffffff };
            let dot_scale = 1. - 0.45 * k.min(1.);
            let d = 5. * dot_scale;
            let cy = 25. - shift;
            for i in 0..3 {
                let cx = right - 40.5 + i as f32 * 12.;
                self.p.fill(
                    rect(cx - d * 0.5, cy - d * 0.5, d, d),
                    d * 0.5,
                    dot_color,
                    dot_alpha,
                );
            }
        }
        if k < 0.001 {
            return Ok(());
        }

        // 2. 悬停展开态：浏览态含设置/主题与分隔线，进入播放舞台仅保留三枚窗口键。
        self.gpu
            .surface(layout.pill, 16., light, k, Variant::Pill, 0.)?;
        if k > 0.2 {
            let row_alpha = ((k - 0.15) / 0.85).clamp(0., 1.);
            let row_scale = 0.88 + 0.12 * k.clamp(0., 1.);
            let slide_x = 10. * (1. - k.clamp(0., 1.));
            self.p.layer(layout.pill, 16., row_alpha)?;
            let caption_ink = if stage_open {
                if light {
                    0x141620
                } else {
                    0xffffff
                }
            } else {
                c
            };
            let caption_alpha = if stage_open { 216. / 255. } else { 0.78 };
            let hover_tint = if light { 0x000000 } else { 0xffffff };
            let hover_alpha = if light { 0.055 } else { 0.09 };

            let mut draw_caption = |slot: Rect,
                                    action: Action,
                                    glyph: &str,
                                    size: f32,
                                    tint: u32,
                                    alpha: f32,
                                    is_close: bool|
             -> Result<()> {
                m.register(slot, action);
                let (lift, hover, _) = m.effect(Kind::Caption, action, slot);
                let s = row_scale * (lift.right - lift.left) / (slot.right - slot.left).max(1.);
                let face = scaled(slot, s, 0.);
                if hover > 0.001 {
                    if is_close {
                        self.p.fill(face, 8., 0xfa2d48, 0.90 * hover);
                    } else {
                        self.p.fill(face, 8., hover_tint, hover_alpha * hover);
                    }
                }
                let final_tint = if is_close && hover > 0.35 {
                    0xffffff
                } else {
                    tint
                };
                let final_alpha = if is_close && hover > 0.35 {
                    1.
                } else {
                    (alpha + (1. - alpha) * hover).min(1.)
                };
                self.p
                    .text(glyph, face, size * s, Icon, final_tint, final_alpha)
            };

            if layout.show_utility {
                draw_caption(
                    rect(right - 163. + slide_x, 11. - shift, 28., 28.),
                    Action::Do(Cmd::Go(Page::Settings)),
                    "\u{e713}",
                    14.5,
                    icon_tone(light, settings_active),
                    1.,
                    false,
                )?;
                draw_caption(
                    rect(right - 133. + slide_x, 11. - shift, 28., 28.),
                    Action::Theme,
                    if light { "\u{e708}" } else { "\u{e706}" },
                    14.5,
                    if light { 0x343844 } else { 0xe4e8f2 },
                    1.,
                    false,
                )?;
                if let Some(div) = layout.divider {
                    self.p.fill(div, 0.5, c, if light { 0.08 } else { 0.14 });
                }
            }
            let slots = caption_slots(self.w, maximized, k);
            for (slot, glyph, action, size, is_close) in [
                (slots.min, "\u{e921}", Action::Do(Cmd::Minimize), 12., false),
                (
                    slots.max,
                    if maximized { "\u{e923}" } else { "\u{e922}" },
                    Action::Do(Cmd::Maximize),
                    12.,
                    false,
                ),
                (slots.close, "\u{e8bb}", Action::Do(Cmd::Close), 11.5, true),
            ] {
                draw_caption(
                    slot,
                    action,
                    glyph,
                    size,
                    caption_ink,
                    caption_alpha,
                    is_close,
                )?;
            }
            self.p.pop();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titlebar_hides_utilities_and_narrows_hotzone_on_stage() {
        let browse = titlebar_layout(1300., false, 1.);
        let stage = titlebar_layout(1300., true, 1.);
        assert!(browse.show_utility && browse.divider.is_some());
        assert!(!stage.show_utility && stage.divider.is_none());
        assert_eq!(browse.pill.right - browse.pill.left, 169.);
        assert_eq!(stage.pill.right - stage.pill.left, 100.);
        assert!(stage.hot.left > browse.hot.left);
        assert_eq!(browse.pill.right, 1290.);
        assert_eq!(stage.pill.right, 1290.);
    }

    #[test]
    fn caption_slots_align_inside_pill_and_clear_resize_grips_for_all_states() {
        for maximized in [false, true] {
            for stage_open in [false, true] {
                let layout = titlebar_layout(1300., stage_open, 1.);
                let shift = if maximized { 3. } else { 0. };
                let pill = Rect {
                    top: layout.pill.top - shift,
                    bottom: layout.pill.bottom - shift,
                    ..layout.pill
                };
                let slots = caption_slots(1300., maximized, 1.);
                assert_eq!(slots.min.right, slots.max.left);
                assert_eq!(slots.max.right, slots.close.left);
                for slot in [slots.min, slots.max, slots.close] {
                    assert!(slot.left >= pill.left && slot.right <= pill.right);
                    assert!(slot.top >= pill.top && slot.bottom <= pill.bottom);
                    if !maximized {
                        assert!(slot.top > crate::window_rect::RESIZE_GRIP);
                        assert!(slot.right < 1300. - crate::window_rect::RESIZE_GRIP);
                    }
                }
                assert_eq!(caption_slots(1300., maximized, 1.07), slots);
            }
        }
    }
}
