// 登录弹窗 V2 分层按钮绘制：仅主提交按钮使用克制实色圆角，重发/切渠道用轻文字链，脱敏目标用微边框胶囊。
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::signin::window) enum ButtonTier {
    Primary,
    Secondary,
    Link,
    Chip(bool),
}

/// 主确认按钮纯中性黑白色板（彻底去除蓝色色偏）：浅色纯黑配白字，深色纯白配黑字。
pub(in crate::signin::window) fn primary_button_colors(
    light: bool,
    hover: bool,
    selected: bool,
) -> (u32, u32) {
    if light {
        let bg = if selected {
            0x050505
        } else if hover {
            0x262626
        } else {
            0x111111
        };
        (bg, 0xffffff)
    } else {
        let bg = if selected {
            0xd9d9d9
        } else if hover {
            0xffffff
        } else {
            0xf2f2f2
        };
        (bg, 0x111111)
    }
}

impl Canvas {
    pub(super) unsafe fn button(
        &self,
        label: &str,
        area: Rect,
        primary: bool,
        hover: bool,
        state: u32,
    ) -> WinResult<()> {
        let tier = if primary {
            ButtonTier::Primary
        } else {
            ButtonTier::Secondary
        };
        self.button_v2(label, area, tier, hover, state)
    }

    pub(super) unsafe fn button_v2(
        &self,
        label: &str,
        area: Rect,
        tier: ButtonTier,
        hover: bool,
        state: u32,
    ) -> WinResult<()> {
        let (w, h) = (area.right, area.bottom);
        let fg = self.fg;
        let selected = state & ODS_SELECTED.0 != 0;
        let focus = state & ODS_FOCUS.0 != 0;
        let disabled = state & ODS_DISABLED.0 != 0;
        let r = rect(1., 1., w - 2., h - 2.);
        match tier {
            ButtonTier::Primary => {
                let (fill, ink) = primary_button_colors(self.light, hover, selected);
                let alpha = if disabled { 0.42 } else { 1. };
                self.shape(r, 12., fill, alpha, 0.)?;
                if focus {
                    self.shape(rect(3.5, 3.5, w - 7., h - 7.), 10., ink, 0.55, 1.25)?;
                }
                self.label(
                    label,
                    area,
                    13.5,
                    BOLD,
                    (ink, if disabled { 0.65 } else { 1. }),
                    CENTER,
                    false,
                )
            }
            ButtonTier::Secondary => {
                let alpha = if selected {
                    0.13
                } else if hover {
                    0.085
                } else {
                    0.045
                };
                self.shape(r, 11., fg, alpha, 0.)?;
                let edge_a = if disabled {
                    0.07
                } else if hover {
                    0.18
                } else if self.light {
                    0.12
                } else {
                    0.15
                };
                self.shape(r, 11., fg, edge_a, 1.)?;
                if focus {
                    self.shape(rect(3.5, 3.5, w - 7., h - 7.), 9., fg, 0.48, 1.2)?;
                }
                self.label(
                    label,
                    area,
                    13.,
                    REGULAR,
                    (fg, if disabled { 0.46 } else { 0.90 }),
                    CENTER,
                    false,
                )
            }
            ButtonTier::Link => {
                if !disabled && (hover || selected) {
                    self.shape(r, 8., fg, if selected { 0.11 } else { 0.06 }, 0.)?;
                }
                if focus {
                    self.shape(rect(2., 2., w - 4., h - 4.), 7., fg, 0.42, 1.)?;
                }
                let ink_a = if disabled {
                    0.38
                } else if hover {
                    0.96
                } else {
                    0.76
                };
                self.label(
                    label,
                    rect(4., 0., (w - 8.).max(1.), h),
                    12.,
                    if hover && !disabled { BOLD } else { REGULAR },
                    (fg, ink_a),
                    CENTER,
                    false,
                )
            }
            ButtonTier::Chip(active) => {
                let fill_a = if active {
                    if hover { 0.15 } else { 0.11 }
                } else if selected {
                    0.12
                } else if hover {
                    0.075
                } else {
                    0.035
                };
                let edge_a = if active {
                    0.42
                } else if hover {
                    0.20
                } else {
                    0.12
                };
                self.shape(r, 9., fg, fill_a, 0.)?;
                self.shape(r, 9., fg, edge_a, if active { 1.2 } else { 1. })?;
                if focus {
                    self.shape(rect(3., 3., w - 6., h - 6.), 7.5, fg, 0.45, 1.)?;
                }
                self.label(
                    label,
                    rect(8., 0., (w - 16.).max(1.), h),
                    12.,
                    if active { BOLD } else { REGULAR },
                    (fg, if disabled { 0.42 } else if active { 0.96 } else { 0.78 }),
                    CENTER,
                    false,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::primary_button_colors;

    #[test]
    fn primary_button_palette_is_pure_neutral_without_blue_cast() {
        for light in [true, false] {
            for (hover, selected) in [(false, false), (true, false), (false, true)] {
                let (bg, ink) = primary_button_colors(light, hover, selected);
                for color in [bg, ink] {
                    let (r, g, b) = ((color >> 16) & 0xff, (color >> 8) & 0xff, color & 0xff);
                    assert_eq!(r, g, "颜色含色偏: {color:#08x}");
                    assert_eq!(g, b, "颜色含色偏: {color:#08x}");
                }
            }
        }
        assert_eq!(primary_button_colors(true, false, false), (0x111111, 0xffffff));
        assert_eq!(primary_button_colors(false, false, false), (0xf2f2f2, 0x111111));
    }
}
