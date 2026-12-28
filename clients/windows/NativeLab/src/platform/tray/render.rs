// 托盘液态玻璃弹层的卡片、曲目封面、播控条、滑杆、菜单项与焦点框绘制。

mod card;
use super::{
    canvas::{palette, pt, Canvas, Palette, ACCENT_ROSE},
    layout::{mode_icon, BoxF, Control, Layout, MenuState, CARD_RADIUS, WIN_WIDTH},
};
use crate::{
    covers::Pixels,
    paint::{rgba, transform},
};
use windows::{
    core::Result,
    Win32::{
        Foundation::{HWND, POINT, SIZE},
        Graphics::Direct2D::{Common::*, *},
    },
};
use windows_numerics::Matrix3x2;

pub(super) struct Renderer {
    canvas: Canvas,
    dpi: u32,
    panel: Option<(bool, ID2D1Bitmap)>,
    pub size: SIZE,
    pub layout: Layout,
}

impl Renderer {
    pub fn new(dpi: u32, layout: Layout) -> Result<Self> {
        let canvas = Canvas::new(dpi, WIN_WIDTH, layout.win_height)?;
        let size = canvas.size;
        Ok(Self {
            canvas,
            dpi,
            panel: None,
            size,
            layout,
        })
    }

    pub fn set_cover(&mut self, id: Option<usize>, pixels: Option<&Pixels>) {
        self.canvas.set_cover(id, pixels);
    }

    pub fn cover_id(&self) -> Option<usize> {
        self.canvas.cover_id
    }

    fn draw_focus(&self, state: &MenuState, control: Control, pal: &Palette) -> Result<()> {
        if !state.focus_visible || state.focus != Some(control) {
            return Ok(());
        }
        let b = self.layout.rect_of(control);
        let r = match control {
            Control::Favorite | Control::Mute | Control::Prev | Control::Next => b.height() * 0.5,
            Control::PlayPause => b.height() * 0.5 + 2.5,
            Control::Header => 12.0,
            _ => 10.0,
        };
        // 播放键和滑杆的实心前景与焦点环同色，向外留出间隙。
        let d = match control {
            Control::PlayPause => -2.5,
            Control::VolumeSlider => -3.0,
            _ => 1.0,
        };
        let inset = BoxF::new(
            b.left + d,
            b.top + d,
            b.width() - 2.0 * d,
            b.height() - 2.0 * d,
        );
        unsafe {
            self.canvas.target.DrawGeometry(
                &self.canvas.shape(inset, r)?,
                &self.canvas.solid(pal.focus_ring.0, pal.focus_ring.1)?,
                1.5,
                None,
            );
        }
        Ok(())
    }

    fn draw_header(&self, state: &MenuState, pal: &Palette) -> Result<()> {
        let l = &self.layout;
        let c = &self.canvas;
        let t = &c.target;
        unsafe {
            if state.hover == Some(Control::Header) {
                let a = if state.pressed == Some(Control::Header) {
                    pal.hover.1 * 1.4
                } else {
                    pal.hover.1
                };
                t.FillGeometry(
                    &self.canvas.shape(l.header, 12.0)?,
                    &c.solid(pal.hover.0, a)?,
                    None,
                );
            }
            t.FillGeometry(
                &self.canvas.shape(l.cover, 9.0)?,
                &c.solid(pal.input_bg.0, pal.input_bg.1)?,
                None,
            );
            if let Some(bmp) = &c.cover_bmp {
                let (bw, bh) = c.cover_size;
                let brush = t.CreateBitmapBrush(bmp, None, None)?;
                brush.SetInterpolationMode(D2D1_BITMAP_INTERPOLATION_MODE_LINEAR);
                let side = l.cover.width();
                let scale = (side / bw.max(1) as f32).max(side / bh.max(1) as f32);
                let tx = l.cover.left + (side - bw as f32 * scale) * 0.5;
                let ty = l.cover.top + (side - bh as f32 * scale) * 0.5;
                brush.SetTransform(&transform(scale, tx, ty));
                t.FillGeometry(&self.canvas.shape(l.cover, 9.0)?, &brush, None);
            } else {
                c.draw_icon(
                    "musicNote",
                    l.cover,
                    16.0,
                    pal.text_tertiary.0,
                    pal.text_tertiary.1,
                )?;
            }
        }
        let text_x = l.cover.right + 10.0;
        let text_w = (l.favorite.left - 6.0 - text_x).max(1.0);
        let cy = (l.header.top + l.header.bottom) * 0.5;
        c.draw_text(
            &state.title,
            BoxF::new(text_x, cy - 19.0, text_w, 20.0),
            14.0,
            true,
            pal.text_primary.0,
            pal.text_primary.1,
            false,
        )?;
        c.draw_text(
            &state.subtitle,
            BoxF::new(text_x, cy + 1.0, text_w, 18.0),
            12.0,
            false,
            pal.text_secondary.0,
            pal.text_secondary.1,
            false,
        )?;

        if state.can_fav && state.hover == Some(Control::Favorite) {
            unsafe {
                t.FillGeometry(
                    &self.canvas.shape(l.favorite, 16.0)?,
                    &c.solid(pal.hover.0, pal.hover.1)?,
                    None,
                );
            }
        }
        let (hc, ha) = if state.liked {
            (ACCENT_ROSE, 1.0)
        } else if state.can_fav {
            pal.text_tertiary
        } else {
            (pal.text_tertiary.0, pal.text_tertiary.1 * 0.5)
        };
        c.draw_icon("liked", l.favorite, 18.0, hc, ha)?;
        self.draw_focus(state, Control::Header, pal)?;
        self.draw_focus(state, Control::Favorite, pal)?;
        Ok(())
    }

    fn draw_transport(&self, state: &MenuState, pal: &Palette) -> Result<()> {
        let l = &self.layout;
        let c = &self.canvas;
        let t = &c.target;
        unsafe {
            t.FillGeometry(
                &self.canvas.shape(l.transport_strip, 14.0)?,
                &c.solid(pal.input_bg.0, pal.input_bg.1)?,
                None,
            );
            for (ctrl, icon, size) in [(Control::Prev, "prev", 17.0), (Control::Next, "next", 17.0)]
            {
                let b = l.rect_of(ctrl);
                if state.hover == Some(ctrl) {
                    let a = if state.pressed == Some(ctrl) {
                        pal.hover.1 * 1.5
                    } else {
                        pal.hover.1
                    };
                    t.FillGeometry(
                        &self.canvas.shape(b, b.height() * 0.5)?,
                        &c.solid(pal.hover.0, a)?,
                        None,
                    );
                }
                c.draw_icon(icon, b, size, pal.text_primary.0, pal.text_primary.1)?;
                self.draw_focus(state, ctrl, pal)?;
            }
            let cta_a = if state.pressed == Some(Control::PlayPause) {
                0.78
            } else if state.hover == Some(Control::PlayPause) {
                0.88
            } else {
                1.0
            };
            t.FillGeometry(
                &self
                    .canvas
                    .shape(l.play_pause, l.play_pause.height() * 0.5)?,
                &c.solid(pal.cta_bg.0, pal.cta_bg.1 * cta_a)?,
                None,
            );
            c.draw_icon(
                if state.playing { "pause" } else { "play" },
                l.play_pause,
                18.0,
                pal.cta_fg.0,
                pal.cta_fg.1,
            )?;
            self.draw_focus(state, Control::PlayPause, pal)?;

            let mid_y = (l.transport_strip.top + l.transport_strip.bottom) * 0.5;
            t.DrawLine(
                pt(l.transport_divider_x, mid_y - 11.0),
                pt(l.transport_divider_x, mid_y + 11.0),
                &c.solid(pal.divider.0, pal.divider.1)?,
                1.0,
                None,
            );
            if state.hover == Some(Control::Mute) {
                t.FillGeometry(
                    &self.canvas.shape(l.mute, 15.0)?,
                    &c.solid(pal.hover.0, pal.hover.1)?,
                    None,
                );
            }
            let vol_icon = crate::widgets::volume_icon_key(state.volume);
            c.draw_icon(
                vol_icon,
                l.mute,
                17.0,
                pal.text_secondary.0,
                pal.text_secondary.1,
            )?;
            self.draw_focus(state, Control::Mute, pal)?;

            crate::slider::draw_volume(
                l.volume_slider.rect(),
                state.light,
                state.volume,
                state.hover == Some(Control::VolumeSlider),
                state.dragging_volume,
                |r, radius, color, alpha| c.fill(r, radius, color, alpha),
            )?;
            self.draw_focus(state, Control::VolumeSlider, pal)?;
        }
        Ok(())
    }

    fn draw_row(
        &self,
        state: &MenuState,
        pal: &Palette,
        ctrl: Control,
        icon: &str,
        label: &str,
        status: Option<&str>,
    ) -> Result<()> {
        let b = self.layout.rect_of(ctrl);
        let c = &self.canvas;
        let hovered = state.hover == Some(ctrl);
        if hovered {
            let a = pal.hover.1
                * if state.pressed == Some(ctrl) {
                    1.4
                } else {
                    1.0
                };
            unsafe {
                c.target
                    .FillGeometry(&c.shape(b, 10.0)?, &c.solid(pal.hover.0, a)?, None);
            }
        }
        let icon_ink = if ctrl == Control::Exit && (hovered || state.pressed == Some(ctrl)) {
            (ACCENT_ROSE, 1.0)
        } else {
            pal.text_secondary
        };
        c.draw_icon(
            icon,
            BoxF::new(b.left + 10.0, b.top, 18.0, b.height()),
            17.0,
            icon_ink.0,
            icon_ink.1,
        )?;
        let mut right = b.right - 12.0;
        if let Some(value) = status {
            let column = BoxF::new(right - 72.0, b.top, 72.0, b.height());
            c.draw_text(
                value,
                column,
                12.0,
                false,
                pal.text_secondary.0,
                pal.text_secondary.1,
                true,
            )?;
            right = column.left - 8.0;
        }
        let left = b.left + 40.0;
        c.draw_text(
            label,
            BoxF::new(left, b.top, right - left, b.height()),
            13.0,
            false,
            pal.text_primary.0,
            pal.text_primary.1,
            false,
        )?;
        self.draw_focus(state, ctrl, pal)
    }

    pub fn present(&mut self, hwnd: HWND, pos: POINT, state: &MenuState) -> Result<()> {
        self.prepare_panel(state.light)?;
        let pal = palette(state.light);
        let c = &self.canvas;
        let t = &c.target;
        let card = self.layout.card;
        let pivot = pt(card.left + card.width() * 0.85, card.bottom);
        let scale = state.anim_scale.clamp(0.5, 1.2);
        let mat = Matrix3x2 {
            M11: scale,
            M22: scale,
            M31: pivot.X * (1.0 - scale),
            M32: pivot.Y * (1.0 - scale) + state.anim_offset_y,
            ..Default::default()
        };
        let restore_label = format!("显示 {} 主窗口", env!("APP_PRODUCT"));
        let exit_label = format!("退出 {}", env!("APP_PRODUCT"));
        unsafe {
            t.BeginDraw();
            t.SetTransform(&Matrix3x2::identity());
            t.Clear(Some(&rgba(0, 0.0)));
            let fade = state.anim_opacity < 0.999;
            if fade {
                let layer = t.CreateLayer(None)?;
                let params = D2D1_LAYER_PARAMETERS {
                    contentBounds: D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: WIN_WIDTH,
                        bottom: self.layout.win_height,
                    },
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: state.anim_opacity.clamp(0.0, 1.0),
                    layerOptions: D2D1_LAYER_OPTIONS_NONE,
                    ..Default::default()
                };
                t.PushLayer(&params, &layer);
            }
            t.SetTransform(&mat);
            let draw = (|| -> Result<()> {
                let (_, panel) = self.panel.as_ref().expect("托盘面板已就绪");
                t.DrawBitmap(panel, None, 1., D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                self.draw_header(state, &pal)?;
                self.draw_transport(state, &pal)?;
                for y in self.layout.dividers {
                    t.DrawLine(
                        pt(card.left + 16.0, y),
                        pt(card.right - 16.0, y),
                        &c.solid(pal.divider.0, pal.divider.1)?,
                        0.8,
                        None,
                    );
                }
                self.draw_row(
                    state,
                    &pal,
                    Control::Mode,
                    mode_icon(state.mode),
                    "播放模式",
                    Some(state.mode.label()),
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Lyrics,
                    "desktopLyrics",
                    "桌面歌词",
                    Some(if state.lyrics_on {
                        match state.lyrics_style {
                            crate::shell::DesktopLyricsStyle::Classic => "已开启",
                            crate::shell::DesktopLyricsStyle::LeftFisheye => "左侧鱼眼",
                        }
                    } else {
                        "已关闭"
                    }),
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::LyricsLock,
                    "lock",
                    "锁定桌面歌词",
                    Some(if state.lyrics_locked {
                        "已锁定"
                    } else {
                        "未锁定"
                    }),
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Restore,
                    "windowApp",
                    &restore_label,
                    None,
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Theme,
                    if state.light {
                        "themeDark"
                    } else {
                        "themeLight"
                    },
                    if state.light {
                        "切换深色外观"
                    } else {
                        "切换浅色外观"
                    },
                    Some(if state.light { "浅色" } else { "深色" }),
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Settings,
                    "settings",
                    "设置与检查更新",
                    None,
                )?;
                self.draw_row(state, &pal, Control::Exit, "power", &exit_label, None)?;
                Ok(())
            })();
            t.SetTransform(&Matrix3x2::identity());
            if fade {
                t.PopLayer();
            }
            let end_res = t.EndDraw(None, None);
            draw?;
            end_res?;
            c.commit(hwnd, pos)
        }
    }
}

#[cfg(test)]
mod tests;
