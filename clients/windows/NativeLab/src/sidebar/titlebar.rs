// 浏览页和播放舞台共用的窗口控制点、悬停玻璃按钮与浏览工具。
use super::icon_tone;
use crate::{
    glass::Variant,
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    poster::color_math::lerp_rgb,
    shell::Cmd,
    view::{ink, Scene},
};
use windows::core::Result;

#[derive(Clone, Copy)]
struct CaptionLight {
    command: Cmd,
    light: u32,
    dark: u32,
    expanded: u32,
    hovered: u32,
}

// 静息点随背景明暗调整，展开后用不透明色面保证图标在各类封面上都可读。
const LIGHTS: [CaptionLight; 3] = [
    CaptionLight {
        command: Cmd::Minimize,
        light: 0xb47b21,
        dark: 0xe2b563,
        expanded: 0xedba68,
        hovered: 0xffc13d,
    },
    CaptionLight {
        command: Cmd::Maximize,
        light: 0x31936d,
        dark: 0x61c49c,
        expanded: 0x66cca0,
        hovered: 0x37e197,
    },
    CaptionLight {
        command: Cmd::Close,
        light: 0xd65f5b,
        dark: 0xdf746f,
        expanded: 0xe87772,
        hovered: 0xff6963,
    },
];
const GLYPH_INK: u32 = 0x19191c;
const DOT_OPACITY: f32 = 0.94;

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

        // 静息点沿用展开进度淡出。细描边分隔同色封面，无需采样背景或增加动画。
        let dot_alpha = (1. - k * 2.2).clamp(0., 1.);
        if dot_alpha > 0.001 {
            let dot_scale = 1. - 0.45 * k.min(1.);
            let d = 7. * dot_scale;
            let cy = 25. - shift;
            for (i, lamp) in LIGHTS.iter().enumerate() {
                let cx = right - 40.5 + i as f32 * 12.;
                let area = rect(cx - d * 0.5, cy - d * 0.5, d, d);
                let tint = if light { lamp.light } else { lamp.dark };
                self.p.fill(area, d * 0.5, tint, DOT_OPACITY * dot_alpha);
                self.p.edge(area, d * 0.5, GLYPH_INK, 0.42 * dot_alpha);
            }
        }
        if k < 0.001 {
            return Ok(());
        }

        // 悬停展开时，浏览页额外显示设置和主题，播放舞台只保留三枚窗口键。
        self.gpu
            .surface(layout.pill, 16., light, k, Variant::Pill, 0.)?;
        if k > 0.2 {
            let row_alpha = ((k - 0.15) / 0.85).clamp(0., 1.);
            let row_scale = 0.88 + 0.12 * k.clamp(0., 1.);
            let slide_x = 10. * (1. - k.clamp(0., 1.));
            self.p.layer(layout.pill, 16., row_alpha)?;
            let mut button = |slot: Rect, action: Action| {
                m.register(slot, action);
                let (lift, hover, _) = m.effect(Kind::Caption, action, slot);
                let s = row_scale * (lift.right - lift.left) / (slot.right - slot.left).max(1.);
                (scaled(slot, s, 0.), s, hover)
            };

            if layout.show_utility {
                let mut utility = |slot, action, glyph: &str, tint| {
                    let (face, s, hover) = button(slot, action);
                    let (col, alpha) = if light { (0, 0.055) } else { (0xffffff, 0.09) };
                    self.p.fill(face, 8., col, alpha * hover);
                    self.p.text(glyph, face, 14.5 * s, Icon, tint, 1.)
                };
                utility(
                    rect(right - 163. + slide_x, 11. - shift, 28., 28.),
                    Action::Do(Cmd::Go(Page::Settings)),
                    "\u{e713}",
                    icon_tone(light, settings_active),
                )?;
                utility(
                    rect(right - 133. + slide_x, 11. - shift, 28., 28.),
                    Action::Theme,
                    if light { "\u{e708}" } else { "\u{e706}" },
                    if light { 0x343844 } else { 0xe4e8f2 },
                )?;
                if let Some(div) = layout.divider {
                    self.p.fill(div, 0.5, c, if light { 0.08 } else { 0.14 });
                }
            }
            let slots = caption_slots(self.w, maximized, k);
            let controls = [
                (slots.min, "\u{e921}", 12.),
                (
                    slots.max,
                    if maximized { "\u{e923}" } else { "\u{e922}" },
                    12.,
                ),
                (slots.close, "\u{e8bb}", 11.5),
            ];
            for ((slot, glyph, size), lamp) in controls.into_iter().zip(LIGHTS) {
                let (face, s, hover) = button(slot, Action::Do(lamp.command));
                let r = 9.5 * s;
                let x = (slot.left + slot.right) * 0.5;
                let y = (slot.top + slot.bottom) * 0.5;
                let disc = rect(x - r, y - r, 2. * r, 2. * r);
                let tint = lerp_rgb(lamp.expanded, lamp.hovered, hover);
                self.p.fill(disc, r, tint, 1.);
                self.p.edge(disc, r, GLYPH_INK, 0.25);
                self.p.text(glyph, face, size * s, Icon, GLYPH_INK, 1.)?;
            }
            self.p.pop();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poster::color_math::{
        compute_contrast_ratio, compute_relative_luminance, rgb_u32_to_hsl,
    };

    #[test]
    fn caption_lights_keep_hue_and_increase_brightness_and_saturation_on_hover() {
        for (lamp, (command, hue)) in LIGHTS.into_iter().zip([
            (Cmd::Minimize, 30.0..=45.0),
            (Cmd::Maximize, 145.0..=165.0),
            (Cmd::Close, 0.0..=8.0),
        ]) {
            assert_eq!(lamp.command, command);
            let [h, saturation, _] = rgb_u32_to_hsl(lamp.hovered);
            assert!(hue.contains(&h));
            for tint in [lamp.light, lamp.dark, lamp.expanded] {
                let [h, s, _] = rgb_u32_to_hsl(tint);
                assert!(hue.contains(&h) && s < saturation);
                assert!(
                    compute_relative_luminance(tint) < compute_relative_luminance(lamp.hovered)
                );
            }
            for (background, tint) in [(0xfafafa, lamp.light), (0x141518, lamp.dark)] {
                let dot = lerp_rgb(background, tint, DOT_OPACITY);
                assert!(compute_contrast_ratio(background, dot) >= 3.);
            }
            for tint in [lamp.expanded, lamp.hovered] {
                assert!(compute_contrast_ratio(GLYPH_INK, tint) >= 4.5);
            }
        }
    }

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
