// 共用玻璃按钮、悬浮播放条、音量微气泡和歌曲操作，统一按下反馈与前景对比度。
use crate::{
    glass::{self, Variant},
    interactions::{scaled, Kind},
    media::PlayMode,
    model::{Action, Model},
    paint::{Font::*, *},
    shell::{Cmd, Panel},
    slider::{self, Style},
    view::{button, ink, time, Scene},
};
use windows::core::Result;

pub fn response(m: &Model, r: Rect, a: Action) -> f32 {
    if m.pressed(a) {
        1.
    } else if inside(r, m.cursor.0, m.cursor.1) {
        0.45
    } else {
        0.
    }
}

/// 按音量四档返回动态图标码位：静音/0%、低(1–33%)、中(34–66%)、高(67–100%)。
pub fn volume_glyph(vol: f32) -> &'static str {
    let pct = if vol.is_finite() {
        (vol.clamp(0., 1.) * 100.).round() as u32
    } else {
        0
    };
    match pct {
        0 => "\u{e74f}",
        1..=33 => "\u{e992}",
        34..=66 => "\u{e993}",
        _ => "\u{e995}",
    }
}

/// 供托盘等直接按矢量键绘制的组件复用的四档动态音量图标键名。
pub fn volume_icon_key(vol: f32) -> &'static str {
    match volume_glyph(vol) {
        "\u{e74f}" => "volumeMute",
        "\u{e992}" => "volumeLow",
        "\u{e993}" => "volumeMid",
        _ => "volumeHigh",
    }
}

pub fn water_card(p: &Paint, m: &Model, r: Rect, radius: f32) -> Result<()> {
    p.water(r, radius, m.light, 0.7)
}

pub fn primary(p: &Paint, m: &mut Model, r: Rect, text: &str, cmd: Cmd) -> Result<()> {
    let action = Action::Do(cmd);
    let (face, hover, pressed) = m.effect(Kind::Button, action, r);
    let (bg, fg) = if m.light {
        (0x0d0d10, 0xffffff)
    } else {
        (0xf4f5f8, 0x0e0f12)
    };
    p.fill(
        face,
        (face.bottom - face.top) * 0.5,
        bg,
        1. - 0.08 * hover - 0.1 * pressed,
    );
    p.text(
        text,
        face,
        (if r.bottom - r.top < 30. { 12. } else { 13. }) * (face.right - face.left)
            / (r.right - r.left).max(1.),
        CenterBold,
        fg,
        1.,
    )?;
    m.register(r, action);
    Ok(())
}

pub fn label(p: &Paint, m: &mut Model, r: Rect, s: &str, c: Cmd) -> Result<()> {
    let a = Action::Do(c);
    let col = ink(m);
    let (face, k, pressed) = m.effect(Kind::Button, a, r);
    p.fill(
        face,
        (face.bottom - face.top) * 0.5,
        col,
        0.055 + k * 0.06 + pressed * 0.08,
    );
    p.text(
        s,
        face,
        12.5 * (face.right - face.left) / (r.right - r.left).max(1.),
        Center,
        col,
        0.91,
    )?;
    m.register(r, a);
    Ok(())
}

pub fn icon(p: &Paint, m: &mut Model, r: Rect, glyph: &str, c: Cmd) -> Result<()> {
    button(p, m, Action::Do(c), r, glyph, ink(m), 14.)
}

/// 对应原版 IconCircleButtonStyle：悬停 1.11x 微弹，按下 0.90x 回缩，透明圆底轻柔提亮。
#[allow(clippy::too_many_arguments)]
pub fn circle_button(
    p: &Paint,
    m: &mut Model,
    action: Action,
    r: Rect,
    glyph: &str,
    color: u32,
    alpha: f32,
    size: f32,
    hover_tint: u32,
    light: bool,
) -> Result<()> {
    m.register(r, action);
    let (face, hover, _) = m.effect(Kind::Circle, action, r);
    let scale = (face.right - face.left) / (r.right - r.left).max(1.);
    if hover > 0.001 {
        let hover_alpha = if light { 0.055 } else { 0.085 } * hover * alpha;
        p.fill(
            face,
            (face.bottom - face.top) * 0.5,
            hover_tint,
            hover_alpha,
        );
    }
    p.text(glyph, face, size * scale, Icon, color, alpha)
}

#[derive(Clone, Copy, Debug)]
struct BarLayout {
    bar: Rect,
    left: [Rect; 4],
    mid: f32,
    end: f32,
    right: [Rect; 3],
}

fn mode_button_style(light: bool, active: bool) -> (u32, f32, f32) {
    let (col, primary_a) = glass::ink(light, false);
    // 底部胶囊播放模式键仅以清晰图标对比度区分，不铺常驻实心圆形底纹，悬停由 circle_button 提供反馈。
    if active {
        (col, primary_a, 0.)
    } else {
        (col, if light { 0.80 } else { 0.76 }, 0.)
    }
}

/// 返回底部悬浮迷你播放条的屏幕坐标区域，供专辑墙悬停遮挡检测复用。
pub(crate) fn bar_rect(w: f32, h: f32) -> Rect {
    bar_layout(w, h, 0., 0.).bar
}

fn bar_layout(w: f32, h: f32, bar_y: f32, lift: f32) -> BarLayout {
    let workspace = w - 240.;
    let base_w = (workspace * 0.618)
        .round()
        .clamp(540., 720.)
        .min((workspace - 48.).max(420.));
    let width = base_w * (1. + 0.006 * lift);
    let height = 52. * (1. + 0.006 * lift);
    let x = 240. + (workspace - width) * 0.5;
    let y = h - 68. + bar_y - 1.2 * lift;
    let bar = rect(x, y, width, height);
    let cy = y + height * 0.5;
    // 左侧 4 键播控：[播放模式] [上一首] [播放/暂停] [下一首]，模式键置于上一首左侧。
    let left = [
        rect(x + 12., cy - 13., 26., 26.),
        rect(x + 40., cy - 14., 28., 28.),
        rect(x + 70., cy - 16., 32., 32.),
        rect(x + 104., cy - 14., 28., 28.),
    ];
    let mid = x + 146.;
    let end = bar.right - 110.;
    let right = [
        rect(bar.right - 100., cy - 14., 28., 28.),
        rect(bar.right - 70., cy - 14., 28., 28.),
        rect(bar.right - 40., cy - 14., 28., 28.),
    ];
    BarLayout {
        bar,
        left,
        mid,
        end,
        right,
    }
}

fn bar_subtitle(m: &Model, selected: usize) -> Option<String> {
    let t = m.media.tracks.get(selected)?;
    let preview = m.online.current_preview && m.shell.streams.contains_key(&selected);
    if !preview && (t.artist.is_empty() || t.album.is_empty()) {
        return None;
    }
    Some([if preview { "试听" } else { "" }, &t.artist, &t.album]
        .into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · "))
}

impl Scene {
    pub fn material_button(
        &mut self,
        m: &mut Model,
        r: Rect,
        s: &str,
        c: Cmd,
        variant: Variant,
    ) -> Result<()> {
        let a = Action::Do(c);
        let (face, hover, press) = m.effect(Kind::Glass, a, r);
        self.gpu.surface(
            face,
            16.,
            m.light,
            1.,
            variant,
            0.68 * hover * (1. - press) + 0.95 * press,
        )?;
        let (col, alpha) = glass::ink(m.light, false);
        self.p.text(
            s,
            face,
            13. * (face.right - face.left) / (r.right - r.left).max(1.),
            Center,
            col,
            alpha,
        )?;
        m.register(r, a);
        Ok(())
    }

    /// 绘制调节音量时浮现于指定中心点正上方的极简数值微气泡（供播放舞台滚轮音量复用）。
    pub fn volume_hud_centered(
        &mut self,
        volume: f32,
        light: bool,
        center_x: f32,
        anchor_top: f32,
        hud_ttl: f32,
        opacity: f32,
    ) -> Result<()> {
        if hud_ttl <= 0. || opacity <= 0.001 {
            return Ok(());
        }
        let text = format!("{:.0}%", volume * 100.);
        let w = (text.len() as f32 * 6.5 + 16.).max(36.);
        let right = (center_x + w * 0.5).clamp(w + 12., (self.w - 12.).max(w + 12.));
        self.volume_hud(volume, light, right, anchor_top, hud_ttl, opacity)
    }

    /// 绘制调节音量时浮现于右侧上方的极简数值微气泡（对齐 FloatingPlayerBarView VolumeHudPill）。
    pub fn volume_hud(
        &mut self,
        volume: f32,
        light: bool,
        right: f32,
        anchor_top: f32,
        hud_ttl: f32,
        opacity: f32,
    ) -> Result<()> {
        if hud_ttl <= 0. || opacity <= 0.001 {
            return Ok(());
        }
        let a = (hud_ttl / 0.2).min(1.) * opacity * 0.96;
        let text = format!("{:.0}%", volume * 100.);
        let w = (text.len() as f32 * 6.5 + 16.).max(36.);
        let dy = 4. * (1. - (hud_ttl / 0.14).min(1.));
        let hud = rect(right - w, anchor_top - 29. + dy, w, 20.);
        let (col, alpha) = glass::ink(light, false);
        self.p.layer(hud, 0., a)?;
        let result = self
            .p
            .volume_bubble(hud, light)
            .and_then(|_| self.p.text(&text, hud, 10., CenterBold, col, alpha));
        self.p.pop();
        result?;
        Ok(())
    }

    pub fn bar(&mut self, m: &mut Model) -> Result<()> {
        let _ = self.bar_static(m, true)?;
        Ok(())
    }

    pub fn bar_static(&mut self, m: &mut Model, draw_slider: bool) -> Result<Rect> {
        let f = m.stage.frame;
        let layout = bar_layout(self.w, self.h, f.bar_y, m.shell.lift.v);
        let r = layout.bar;
        let y = r.top;
        m.shell.bar = Some(r);
        m.register(r, Action::Stage);
        self.gpu.surface(
            r,
            26.,
            m.light,
            f.bar_opacity,
            Variant::Pill,
            0.45 * m.shell.glow.v,
        )?;
        let p = &self.p;
        let light = m.light;
        let (col, a) = glass::ink(light, false);
        let (sub, b) = glass::ink(light, true);
        let tertiary_alpha = if light { 0.40 } else { 0.36 };
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        if f.bar_opacity < 1. {
            p.layer(r, 0., f.bar_opacity)?;
        }

        // 左侧 4 键播控：[播放模式] [上一首] [播放/暂停] [下一首]，保持深浅双主题清晰对比度。
        let mode_active = m.media.mode != PlayMode::Sequence;
        let (mode_col, mode_alpha, mode_bg_alpha) = mode_button_style(light, mode_active);
        let mode_glyph = crate::stage::play_mode_glyph(m.media.mode);
        let play_glyph = if m.playing() { "\u{e769}" } else { "\u{e768}" };
        let left_buttons = [
            (
                Action::Do(Cmd::Mode),
                mode_glyph,
                mode_col,
                mode_alpha,
                14.5,
                mode_bg_alpha,
            ),
            (Action::Step(-1), "\u{e892}", col, a, 17., 0.),
            (Action::Toggle, play_glyph, col, a, 20.5, 0.),
            (Action::Step(1), "\u{e893}", col, a, 17., 0.),
        ];
        for (slot, (action, glyph, tint, alpha, size, active_bg)) in
            layout.left.into_iter().zip(left_buttons)
        {
            if active_bg > 0.001 {
                p.fill(slot, (slot.bottom - slot.top) * 0.5, col, active_bg);
            }
            circle_button(
                p, m, action, slot, glyph, tint, alpha, size, hover_tint, light,
            )?;
        }

        // 中央封面 + 双行信息 + 红心 + 底部独立磨砂进度交互带。
        let mid = layout.mid;
        let end = layout.end;
        let selected = m.display_index();
        let frost = if f.bar_opacity >= 1. {
            m.shell.scrub.v
        } else {
            0.
        };
        let area = rect(mid, y + 3., end - mid, 35.);
        p.frost_info(area, light, frost, || {
            let cover = rect(mid, y + 4.5, 32., 32.);
            let artwork = |bounds: Rect| {
                if selected == usize::MAX
                    || (p.local_theme.is_some() && p.albums.bitmap(selected, false).is_none())
                {
                    let (tint, bg, alpha) = if light {
                        (0x1a1b1f, 0, 9.)
                    } else {
                        (0xffffff, 0xffffff, 18.)
                    };
                    p.fill(bounds, 7.5, bg, alpha / 255.);
                    p.text("\u{e8d6}", bounds, 13., Icon, tint, tertiary_alpha)
                } else {
                    p.image(selected, bounds, 7.5, false, 1.)
                }
            };
            let (_, raw_hover, _) = m.effect(Kind::Cover, Action::Stage, cover);
            let hover = if frost > 0.01 { 0. } else { raw_hover };
            if hover > 0.001 {
                p.layer(cover, 7.5, 1.)?;
                artwork(scaled(cover, 1. + 0.045 * hover, 0.))?;
                p.fill(cover, 7.5, 0x0a0c12, 90. / 255. * hover);
                p.text(
                    "\u{e740}",
                    cover,
                    14.5 * (0.76 + 0.24 * hover),
                    Icon,
                    0xffffff,
                    250. / 255. * hover,
                )?;
                p.pop();
            } else {
                artwork(cover)?;
            }
            let (title, artist) = if selected == usize::MAX {
                ("选一首音乐开始聆听", "全平台通用音乐")
            } else {
                m.info(selected)
            };
            let sub_line = bar_subtitle(m, selected);
            let text_w = (end - mid - 69.).max(1.);
            p.text(
                title,
                rect(mid + 41., y + 4., text_w, 18.),
                13.,
                Bold,
                col,
                a,
            )?;
            p.text(
                sub_line.as_deref().unwrap_or(artist),
                rect(mid + 41., y + 21.5, text_w, 15.),
                11.,
                Text,
                sub,
                b,
            )?;
            if selected == usize::MAX {
                p.text(
                    "\u{eb52}",
                    rect(end - 22., y + 10., 22., 22.),
                    13.,
                    Icon,
                    col,
                    0.42,
                )?;
            } else {
                let liked = m.favorite_checked(selected);
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Favorite(selected)),
                    rect(end - 22., y + 10., 22., 22.),
                    if liked { "\u{eb52}" } else { "\u{eb51}" },
                    if liked { 0xfa2d48 } else { sub },
                    if liked { 1. } else { tertiary_alpha },
                    13.,
                    hover_tint,
                    light,
                )?;
            }
            Ok(())
        })?;

        let zone = rect(mid, y + 37.5, end - mid, 13.5);
        // 整个交互带保持可命中；拖动开始后沿用按下时的轨道范围。
        m.register(zone, Action::Seek);
        let inset = 37. * frost;
        let slider_rect = rect(mid + inset, y + 37.5, end - mid - 2. * inset, 13.5);
        if draw_slider {
            if frost > 0. {
                p.text(
                    &time(m.time()),
                    rect(mid, y + 37.5, 32., 13.5),
                    10.,
                    Center,
                    col,
                    frost * a,
                )?;
                p.text(
                    &time(m.duration()),
                    rect(end - 32., y + 37.5, 32., 13.5),
                    10.,
                    Center,
                    col,
                    frost * a,
                )?;
            }
            slider::draw(p, m, slider_rect, Style::Slim, light)?;
        }

        // 右侧三图标：[播放队列] [「词」桌面歌词] [音量]，音量胶囊展开时平滑淡出。
        let volume_open = m.shell.panel == Some(Panel::Volume);
        let tools_alpha = if volume_open {
            (1. - m.shell.fade.v).clamp(0., 1.)
        } else {
            1.
        };
        if tools_alpha > 0.01 {
            let desktop_on = m.shell.prefs.desktop;
            let [queue_slot, lyrics_slot, vol_slot] = layout.right;
            let queue_act = Action::Do(Cmd::Pop(Panel::Queue));
            let lyrics_act = Action::Do(Cmd::Desktop);
            let vol_act = Action::Do(Cmd::Pop(Panel::Volume));
            let lyrics_col = if desktop_on { 0xfa2d48 } else { col };
            if volume_open {
                p.text("\u{e8fd}", queue_slot, 15.5, Icon, col, a * tools_alpha)?;
                p.text("词", lyrics_slot, 13.5, CenterBold, lyrics_col, a * tools_alpha)?;
                p.text(volume_glyph(m.media.volume()), vol_slot, 16.5, Icon, col, a * tools_alpha)?;
            } else {
                circle_button(p, m, queue_act, queue_slot, "\u{e8fd}", col, a * tools_alpha, 15.5, hover_tint, light)?;
                // 迷你播放条右侧桌面歌词「词」按钮：激活态提供清晰红调高亮与柔和底纹。
                m.register(lyrics_slot, lyrics_act);
                let (face, hover, _) = m.effect(Kind::Circle, lyrics_act, lyrics_slot);
                let scale = (face.right - face.left) / (lyrics_slot.right - lyrics_slot.left).max(1.);
                let bg_a = if desktop_on {
                    (if light { 0.12 } else { 0.20 }) + 0.06 * hover
                } else {
                    (if light { 0.055 } else { 0.085 }) * hover
                };
                if bg_a > 0.001 {
                    p.fill(face, (face.bottom - face.top) * 0.5, if desktop_on { 0xfa2d48 } else { hover_tint }, bg_a * tools_alpha);
                }
                p.text("词", face, 13.5 * scale, CenterBold, lyrics_col, (if desktop_on { 1. } else { a }) * tools_alpha)?;
                circle_button(p, m, vol_act, vol_slot, volume_glyph(m.media.volume()), col, a * tools_alpha, 16.5, hover_tint, light)?;
            }
        }
        if f.bar_opacity < 1. {
            p.pop();
        }
        // 未展开音量药丸时滚轮调节音量，同样在音量图标上方浮现极简百分比微气泡。
        if !volume_open && f.bar_opacity >= 0.99 && m.shell.micro.hud > 0. {
            self.volume_hud(
                m.media.volume(),
                light,
                r.right - 12.,
                y + 10.,
                m.shell.micro.hud,
                f.bar_opacity,
            )?;
        }
        Ok(slider_rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floating_bar_controls_match_golden_width_and_never_overlap() {
        for (w, expected_w) in [(900., 540.), (1300., 655.), (1920., 720.)] {
            let l = bar_layout(w, 840., 0., 0.);
            assert_eq!(l.bar.right - l.bar.left, expected_w);
            for pair in l.left.windows(2) {
                assert!(pair[0].right <= pair[1].left, "左侧播控重叠: {pair:?}");
            }
            assert!(l.left[3].right < l.mid);
            assert!(l.end < l.right[0].left);
            for pair in l.right.windows(2) {
                assert!(pair[0].right <= pair[1].left, "右侧图标重叠: {pair:?}");
            }
            assert!(l.right[2].right <= l.bar.right - 11.9);
        }
    }

    #[test]
    fn mode_button_sits_left_of_prev_with_crisp_contrast_in_both_themes() {
        let l = bar_layout(1300., 840., 0., 0.);
        // 顺序：[Mode] [Prev] [Play/Pause] [Next]
        assert_eq!(l.left[0].right - l.left[0].left, 26.);
        assert_eq!(l.left[1].right - l.left[1].left, 28.);
        assert_eq!(l.left[2].right - l.left[2].left, 32.);
        assert_eq!(l.left[3].right - l.left[3].left, 28.);
        assert!(l.left[0].right < l.left[1].left);
        assert!(l.left[3].right < l.mid);
        for light in [true, false] {
            let (seq_col, seq_a, seq_bg) = mode_button_style(light, false);
            let (act_col, act_a, act_bg) = mode_button_style(light, true);
            assert_eq!(seq_col, act_col);
            assert!(seq_a >= 0.70, "顺序模式图标不得发灰过淡");
            assert_eq!(seq_bg, 0.);
            assert_eq!(act_bg, 0., "非顺序模式不应叠加常驻实心圆底");
            assert!(act_a > seq_a, "激活模式图标需保持更清晰对比度");
        }
    }

    #[test]
    fn volume_glyph_follows_mute_low_mid_high_thresholds() {
        assert_eq!(volume_glyph(0.), "\u{e74f}");
        assert_eq!(volume_glyph(0.004), "\u{e74f}");
        assert_eq!(volume_glyph(0.01), "\u{e992}");
        assert_eq!(volume_glyph(0.33), "\u{e992}");
        assert_eq!(volume_glyph(0.34), "\u{e993}");
        assert_eq!(volume_glyph(0.66), "\u{e993}");
        assert_eq!(volume_glyph(0.67), "\u{e995}");
        assert_eq!(volume_glyph(1.0), "\u{e995}");
        assert_eq!(volume_icon_key(0.5), "volumeMid");
        let b = bar_rect(1300., 840.);
        assert_eq!(b.right - b.left, 655.);
    }
}
