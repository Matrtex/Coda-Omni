// 托盘液态玻璃弹层的卡片、曲目封面、播控条、滑杆、菜单项与焦点框绘制。

mod card;
use super::{
    canvas::{palette, pt, Canvas, Palette, ACCENT_ROSE},
    layout::{mode_icon, BoxF, Control, Layout, MenuState, CARD_RADIUS, WIN_WIDTH},
};
use crate::{
    covers::Pixels,
    glass,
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
    pub size: SIZE,
    pub layout: Layout,
}

impl Renderer {
    pub fn new(dpi: u32, layout: Layout) -> Result<Self> {
        let canvas = Canvas::new(dpi, WIN_WIDTH, layout.win_height)?;
        let size = canvas.size;
        Ok(Self {
            canvas,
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
            Control::PlayPause => 16.0,
            Control::Header => 12.0,
            _ => 10.0,
        };
        let inset = BoxF::new(b.left + 1.0, b.top + 1.0, b.width() - 2.0, b.height() - 2.0);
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
            BoxF::new(text_x, cy - 17.0, text_w, 18.0),
            13.0,
            true,
            pal.text_primary.0,
            pal.text_primary.1,
            false,
        )?;
        c.draw_text(
            &state.subtitle,
            BoxF::new(text_x, cy + 1.0, text_w, 16.0),
            11.0,
            false,
            pal.text_secondary.0,
            pal.text_secondary.1,
            false,
        )?;

        if state.can_fav && state.hover == Some(Control::Favorite) {
            unsafe {
                t.FillGeometry(
                    &self.canvas.shape(l.favorite, 15.0)?,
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
        c.draw_icon("liked", l.favorite, 14.5, hc, ha)?;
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
                &self.canvas.shape(l.transport_strip, 12.0)?,
                &c.solid(pal.input_bg.0, pal.input_bg.1)?,
                None,
            );
            for (ctrl, icon, size) in [(Control::Prev, "prev", 13.0), (Control::Next, "next", 13.0)]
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
                &self.canvas.shape(l.play_pause, 16.0)?,
                &c.solid(pal.cta_bg.0, pal.cta_bg.1 * cta_a)?,
                None,
            );
            c.draw_icon(
                if state.playing { "pause" } else { "play" },
                l.play_pause,
                13.5,
                pal.cta_fg.0,
                pal.cta_fg.1,
            )?;
            self.draw_focus(state, Control::PlayPause, pal)?;

            let mid_y = (l.transport_strip.top + l.transport_strip.bottom) * 0.5;
            t.DrawLine(
                pt(l.transport_divider_x, mid_y - 8.0),
                pt(l.transport_divider_x, mid_y + 8.0),
                &c.solid(pal.divider.0, pal.divider.1)?,
                1.0,
                None,
            );
            if state.hover == Some(Control::Mute) {
                t.FillGeometry(
                    &self.canvas.shape(l.mute, 13.0)?,
                    &c.solid(pal.hover.0, pal.hover.1)?,
                    None,
                );
            }
            let vol_icon = if state.volume <= 0.001 {
                "volumeMute"
            } else if state.volume < 0.5 {
                "volumeLow"
            } else {
                "volumeHigh"
            };
            c.draw_icon(
                vol_icon,
                l.mute,
                14.0,
                pal.text_secondary.0,
                pal.text_secondary.1,
            )?;
            self.draw_focus(state, Control::Mute, pal)?;

            // 行内连续液态音量滑杆。
            let s = l.volume_slider;
            let active = state.dragging_volume || state.hover == Some(Control::VolumeSlider);
            let track_h = if state.dragging_volume {
                5.4
            } else if active {
                4.8
            } else {
                4.0
            };
            let cy = (s.top + s.bottom) * 0.5;
            let track = BoxF::new(s.left, cy - track_h * 0.5, s.width(), track_h);
            let rail = if state.light {
                (0x141620, 0.14)
            } else {
                (0xffffff, 0.21)
            };
            t.FillGeometry(
                &self.canvas.shape(track, track_h * 0.5)?,
                &c.solid(rail.0, rail.1)?,
                None,
            );
            let v = state.volume.clamp(0.0, 1.0);
            let bead_w = if state.dragging_volume {
                16.0
            } else if active {
                13.0
            } else {
                11.0
            };
            let bead_h = if state.dragging_volume {
                13.0
            } else if active {
                12.0
            } else {
                11.0
            };
            let cx = s.left + bead_w * 0.5 + (s.width() - bead_w).max(0.0) * v;
            if v > 0.001 {
                let fill_w = (cx - s.left).clamp(0.0, s.width());
                t.FillGeometry(
                    &self.canvas.shape(
                        BoxF::new(s.left, cy - track_h * 0.5, fill_w, track_h),
                        track_h * 0.5,
                    )?,
                    &c.solid(pal.text_primary.0, pal.text_primary.1)?,
                    None,
                );
            }
            let bead = BoxF::new(cx - bead_w * 0.5, cy - bead_h * 0.5, bead_w, bead_h);
            let shadow = BoxF::new(
                bead.left - 1.0,
                bead.top + 1.2,
                bead.width() + 2.0,
                bead.height() + 2.0,
            );
            t.FillGeometry(
                &self.canvas.shape(shadow, bead_h * 0.5 + 1.0)?,
                &c.solid(0x000000, if state.light { 0.14 } else { 0.34 })?,
                None,
            );
            let stops = if state.light {
                [(0.0_f32, 0xffffffff_u32), (1.0, 0xf2e9eff8)]
            } else {
                [(0.0_f32, 0xf4ffffff_u32), (1.0, 0xd8d8e8f8)]
            };
            t.FillGeometry(
                &self.canvas.shape(bead, bead_h * 0.5)?,
                &c.gradient(
                    pt(bead.left, bead.top),
                    pt(bead.left, bead.bottom),
                    &stops,
                    1.0,
                )?,
                None,
            );
            t.DrawGeometry(
                &self.canvas.shape(bead, bead_h * 0.5)?,
                &c.solid(
                    if state.light { 0x141620 } else { 0xffffff },
                    if state.light { 0.14 } else { 0.55 },
                )?,
                0.75,
                None,
            );
            self.draw_focus(state, Control::VolumeSlider, pal)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_row(
        &self,
        state: &MenuState,
        pal: &Palette,
        ctrl: Control,
        icon: &str,
        label: &str,
        pill: Option<(&str, bool)>,
        bold: bool,
        danger: bool,
    ) -> Result<()> {
        let b = self.layout.rect_of(ctrl);
        let c = &self.canvas;
        let t = &c.target;
        unsafe {
            if state.hover == Some(ctrl) {
                let (rgb, base_a) = if danger {
                    (ACCENT_ROSE, 0.11)
                } else {
                    pal.hover
                };
                let a = if state.pressed == Some(ctrl) {
                    base_a * 1.4
                } else {
                    base_a
                };
                t.FillGeometry(&self.canvas.shape(b, 10.0)?, &c.solid(rgb, a)?, None);
            }
            let (icon_rgb, icon_a) = if danger {
                (ACCENT_ROSE, 1.0)
            } else {
                pal.text_secondary
            };
            let (text_rgb, text_a) = if danger {
                (ACCENT_ROSE, 1.0)
            } else {
                pal.text_primary
            };
            c.draw_icon(
                icon,
                BoxF::new(b.left + 10.0, b.top, 15.0, b.height()),
                14.5,
                icon_rgb,
                icon_a,
            )?;
            let mut text_right = b.right - 10.0;
            if let Some((pill_text, active)) = pill {
                let pw = c.measure_width(pill_text, 11.0) + 16.0;
                let pb = BoxF::new(
                    b.right - 10.0 - pw,
                    b.top + (b.height() - 20.0) * 0.5,
                    pw,
                    20.0,
                );
                let (bg_rgb, bg_a, fg_rgb, fg_a) = if active {
                    (ACCENT_ROSE, 0.16, ACCENT_ROSE, 1.0)
                } else {
                    (
                        pal.badge_bg.0,
                        pal.badge_bg.1,
                        pal.text_secondary.0,
                        pal.text_secondary.1,
                    )
                };
                t.FillGeometry(&self.canvas.shape(pb, 7.0)?, &c.solid(bg_rgb, bg_a)?, None);
                c.draw_text(pill_text, pb, 11.0, false, fg_rgb, fg_a, true)?;
                text_right = pb.left - 8.0;
            }
            let tb = BoxF::new(
                b.left + 35.0,
                b.top,
                (text_right - (b.left + 35.0)).max(1.0),
                b.height(),
            );
            c.draw_text(label, tb, 12.8, bold, text_rgb, text_a, false)?;
            self.draw_focus(state, ctrl, pal)?;
        }
        Ok(())
    }

    pub fn present(&self, hwnd: HWND, pos: POINT, state: &MenuState) -> Result<()> {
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
                self.draw_card_surface(state.light)?;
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
                    Some((state.mode.label(), false)),
                    false,
                    false,
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Lyrics,
                    "desktopLyrics",
                    "桌面歌词",
                    Some((
                        if state.lyrics_on {
                            "已开启"
                        } else {
                            "已关闭"
                        },
                        state.lyrics_on,
                    )),
                    false,
                    false,
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::LyricsLock,
                    "lock",
                    "锁定桌面歌词",
                    Some((
                        if state.lyrics_locked {
                            "已锁定"
                        } else {
                            "未锁定"
                        },
                        state.lyrics_locked,
                    )),
                    false,
                    false,
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Restore,
                    "windowApp",
                    &restore_label,
                    None,
                    true,
                    false,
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
                    Some((if state.light { "浅色" } else { "深色" }, false)),
                    false,
                    false,
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Settings,
                    "settings",
                    "设置与检查更新",
                    None,
                    false,
                    false,
                )?;
                self.draw_row(
                    state,
                    &pal,
                    Control::Exit,
                    "power",
                    &exit_label,
                    None,
                    true,
                    true,
                )?;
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

#[test]
#[ignore = "在隐藏的分层窗口上渲染托盘卡片和交互态"]
fn hidden_tray_renders_continuous_card_and_controls() -> Result<()> {
    use windows::{core::w, Win32::UI::WindowsAndMessaging::*};
    let renderer = Renderer::new(144, Layout::build())?;
    let mut state = MenuState::from_model(&crate::model::Model::new(), false);
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOOLWINDOW,
            w!("STATIC"),
            w!("TrayTest"),
            WS_POPUP,
            0,
            0,
            renderer.size.cx,
            renderer.size.cy,
            None,
            None,
            None,
            None,
        )?;
        for light in [false, true] {
            state.light = light;
            state.focus_visible = true;
            state.focus = Some(Control::Header);
            state.hover = Some(Control::PlayPause);
            for opacity in [0.45, 1.] {
                state.anim_opacity = opacity;
                renderer.present(hwnd, POINT::default(), &state)?;
                assert!(!IsWindowVisible(hwnd).as_bool());
            }
        }
        DestroyWindow(hwnd)?;
    }
    Ok(())
}
