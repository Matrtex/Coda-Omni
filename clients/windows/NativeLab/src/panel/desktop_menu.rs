// 播放栏「词」按钮右键弹出的紧凑桌面歌词菜单：切换经典居中/左侧鱼眼、字号档位与总开关。

use super::dialogs::track_menu_rect;
use crate::{
    glass::{self, Variant},
    interactions::{scaled, Kind},
    model::{Action, Model},
    paint::{Font::*, *},
    shell::{Cmd, DesktopLyricsPreset, DesktopLyricsStyle, DESKTOP_FONT_SCALE_PRESETS},
    view::Scene,
};
use windows::core::Result;

const MENU_W: f32 = 192.;
const MENU_PAD: f32 = 6.;
const ROW_H: f32 = 32.;
const DIV_H: f32 = 9.;
const SCALE_ROW_H: f32 = 34.;

pub(super) fn desktop_lyrics_menu_dimensions() -> (f32, f32) {
    let rows = 3 + DesktopLyricsPreset::ALL.len();
    (MENU_W, MENU_PAD * 2. + ROW_H * rows as f32 + SCALE_ROW_H + DIV_H * 3.)
}

pub(super) fn desktop_lyrics_menu_bounds(scene_w: f32, scene_h: f32, m: &Model) -> Rect {
    let (mw, mh) = desktop_lyrics_menu_dimensions();
    track_menu_rect(scene_w, scene_h, m.shell.track_menu_anchor, mw, mh)
}

pub(super) fn nearest_scale_preset(scale: f32) -> u16 {
    let pct = (scale * 100.0).round() as i32;
    DESKTOP_FONT_SCALE_PRESETS
        .iter()
        .min_by_key(|&&(_, p)| (p as i32 - pct).abs())
        .map_or(100, |&(_, p)| p)
}

pub(super) fn render_desktop_lyrics_menu(scene: &mut Scene, m: &mut Model) -> Result<()> {
    let base = desktop_lyrics_menu_bounds(scene.w, scene.h, m);
    let k = m.shell.fade.v;
    let interactive = !m.shell.leaving;
    m.shell.track_menu_rect = interactive.then_some(base);
    if interactive {
        m.register(base, Action::Do(Cmd::Block));
    }
    if k <= 0.001 {
        return Ok(());
    }
    let slide = m.shell.slide.v.clamp(0., 1.);
    let flip_up = m
        .shell
        .track_menu_anchor
        .is_some_and(|(_, ay)| base.bottom <= ay + 1.);
    let dy = if flip_up { 4. } else { -4. } * (1. - slide);
    let r = scaled(base, 0.97 + 0.03 * slide, dy);
    let light = m.light;
    let (fg, fg_a) = glass::ink(light, false);
    let (sub, sub_a) = glass::ink(light, true);
    scene.gpu.surface(r, 14., light, k, Variant::Panel, 0.)?;
    let p = &scene.p;
    p.layer(r, 14., k)?;

    let mut y = r.top + MENU_PAD;
    let row_x = r.left + MENU_PAD;
    let row_w = (r.right - r.left - MENU_PAD * 2.).max(1.);
    let active_style = m.shell.prefs.desktop_style;
    let hover_a = if light { 0.065 } else { 0.095 };

    // 1. 样式切换（经典居中 / 左侧鱼眼）
    for (style, label) in [
        (DesktopLyricsStyle::Classic, "经典居中"),
        (DesktopLyricsStyle::LeftFisheye, "左侧鱼眼"),
    ] {
        let row = rect(row_x, y, row_w, ROW_H);
        let action = Action::Do(Cmd::DesktopStyle(style));
        let (_, hover, press) = m.effect(Kind::Row, action, row);
        let face = scaled(row, 1. - 0.012 * press, 0.);
        let selected = active_style == style;
        if selected || hover > 0.001 || press > 0.001 {
            let base_a = if selected {
                if light { 0.08 } else { 0.12 }
            } else {
                0.
            };
            p.fill(face, 8., fg, base_a + hover_a * hover + 0.05 * press);
        }
        p.text(
            label,
            rect(face.left + 12., face.top, (face.right - face.left - 38.).max(1.), ROW_H),
            12.5,
            if selected { Bold } else { Text },
            fg,
            fg_a,
        )?;
        if selected {
            crate::glyphs::draw_checkmark(
                &p.dc,
                rect(face.right - 22., face.top + 10.5, 11., 10.),
                rgba(0xfa2d48, 0.96),
            )?;
        }
        if interactive {
            m.register(row, action);
        }
        y += ROW_H;
    }

    // 分隔线 1
    p.fill(
        rect(r.left + 12., y + 4., (r.right - r.left - 24.).max(1.), 0.7),
        0.,
        fg,
        if light { 0.09 } else { 0.12 },
    );
    y += DIV_H;

    // 2. 与设置页共用主题色
    let pair = m.shell.prefs.lyric_pair();
    for preset in DesktopLyricsPreset::ALL {
        let row = rect(row_x, y, row_w, ROW_H);
        let action = Action::Do(Cmd::DesktopColorPreset(preset));
        let (_, hover, press) = m.effect(Kind::Row, action, row);
        let face = scaled(row, 1. - 0.012 * press, 0.);
        let selected = pair == [preset; 2];
        if selected || hover > 0.001 || press > 0.001 {
            let base_a = if selected {
                if light { 0.08 } else { 0.12 }
            } else {
                0.
            };
            p.fill(face, 8., fg, base_a + hover_a * hover + 0.05 * press);
        }
        if !selected && pair.contains(&preset) {
            p.text(if pair[0] == preset {"深底"} else {"浅底"}, rect(face.right-41., face.top, 37., ROW_H), 11., Center, 0xfa2d48, 1.)?;
        }
        let dot = rect(face.left + 12., face.top + (ROW_H - 9.) * 0.5, 9., 9.);
        p.fill(dot, 4.5, preset.tones(m).high, 0.98);
        p.edge(dot, 4.5, fg, if light { 0.24 } else { 0.30 });
        p.text(
            preset.label(),
            rect(
                face.left + 28.,
                face.top,
                (face.right - face.left - 54.).max(1.),
                ROW_H,
            ),
            12.5,
            if selected { Bold } else { Text },
            fg,
            fg_a,
        )?;
        if selected {
            crate::glyphs::draw_checkmark(
                &p.dc,
                rect(face.right - 22., face.top + 10.5, 11., 10.),
                rgba(0xfa2d48, 0.96),
            )?;
        }
        if interactive {
            m.register(row, action);
        }
        y += ROW_H;
    }

    // 分隔线 2
    p.fill(
        rect(r.left + 12., y + 4., (r.right - r.left - 24.).max(1.), 0.7),
        0.,
        fg,
        if light { 0.09 } else { 0.12 },
    );
    y += DIV_H;

    // 3. 字号快捷三档（小 / 中 / 大）
    let scale_top = y;
    p.text(
        "字号",
        rect(row_x + 12., scale_top, 34., SCALE_ROW_H),
        12.,
        Text,
        sub,
        sub_a,
    )?;
    let nearest = nearest_scale_preset(m.shell.prefs.desktop_font_scale);
    let chip_w = 38.;
    let chip_h = 24.;
    let chip_gap = 4.;
    let chips_x = row_x + row_w - (chip_w * 3. + chip_gap * 2.) - 6.;
    let chip_y = scale_top + (SCALE_ROW_H - chip_h) * 0.5;
    for (idx, &(text, pct)) in DESKTOP_FONT_SCALE_PRESETS.iter().enumerate() {
        let chip = rect(chips_x + idx as f32 * (chip_w + chip_gap), chip_y, chip_w, chip_h);
        let action = Action::Do(Cmd::DesktopFontScale(pct));
        let (_, hover, press) = m.effect(Kind::Button, action, chip);
        let face = scaled(chip, 1. - 0.02 * press, 0.);
        let active = nearest == pct;
        let fill_col = if active { 0xfa2d48 } else { fg };
        let fill_a = if active {
            (if light { 0.14 } else { 0.24 }) + 0.05 * hover
        } else {
            (if light { 0.05 } else { 0.08 }) + hover_a * hover + 0.05 * press
        };
        p.fill(face, 7., fill_col, fill_a);
        p.text(
            text,
            face,
            11.5,
            if active { CenterBold } else { Center },
            if active { 0xfa2d48 } else { fg },
            if active { 1. } else { fg_a },
        )?;
        if interactive {
            m.register(chip, action);
        }
    }
    y += SCALE_ROW_H;

    // 分隔线 2
    p.fill(
        rect(r.left + 12., y + 4., (r.right - r.left - 24.).max(1.), 0.7),
        0.,
        fg,
        if light { 0.09 } else { 0.12 },
    );
    y += DIV_H;

    // 3. 桌面歌词总开关
    let toggle_row = rect(row_x, y, row_w, ROW_H);
    let toggle_act = Action::Do(Cmd::Desktop);
    let (_, hover, press) = m.effect(Kind::Row, toggle_act, toggle_row);
    let face = scaled(toggle_row, 1. - 0.012 * press, 0.);
    if hover > 0.001 || press > 0.001 {
        p.fill(face, 8., fg, hover_a * hover + 0.05 * press);
    }
    let on = m.shell.prefs.desktop;
    p.text(
        if on { "关闭桌面歌词" } else { "开启桌面歌词" },
        rect(face.left + 12., face.top, (face.right - face.left - 24.).max(1.), ROW_H),
        12.5,
        Text,
        fg,
        fg_a,
    )?;
    if interactive {
        m.register(toggle_row, toggle_act);
    }

    p.pop();
    Ok(())
}
