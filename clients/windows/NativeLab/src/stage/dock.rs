// 播放大屏方案 B3 零背景底置统一控制区：全宽细进度条 + 三栏裸控（零底板、零常驻胶囊）。
use super::{
    controls::{
        has_quality_menu, quality_badge_text, source_display, stage_bare_button, stage_text,
    },
    droplet::StageDroplet,
    layout::StageLayout,
    theme::Theme,
};
use crate::{
    interactions::{scaled, Kind},
    media::PlayMode,
    model::{Action, Model},
    paint::{Font::*, *},
    shell::{Cmd, Panel},
    slider::{self, Style},
    view::time,
    widgets::volume_glyph,
};
use windows::core::Result;

/// 绘制零背景三点「⋯」矢量图标与可选细微状态指示点。
pub(super) fn draw_ellipsis(
    p: &Paint,
    r: Rect,
    col: u32,
    alpha: f32,
    light: bool,
    dot_active: bool,
    halo: bool,
) {
    let cx = (r.left + r.right) * 0.5;
    let cy = (r.top + r.bottom) * 0.5;
    let radius = 1.85;
    let step = 6.0;
    if halo {
        let (h_col, h_a, dy) = if light {
            (0xffffff, (0.34 * alpha).min(0.42), 0.8)
        } else {
            (0x000000, (0.30 * alpha).min(0.36), 1.0)
        };
        for dx in [-step, 0., step] {
            p.fill(
                rect(
                    cx + dx - radius,
                    cy + dy - radius,
                    radius * 2.,
                    radius * 2.,
                ),
                radius,
                h_col,
                h_a,
            );
        }
    }
    for dx in [-step, 0., step] {
        p.fill(
            rect(cx + dx - radius, cy - radius, radius * 2., radius * 2.),
            radius,
            col,
            alpha,
        );
    }
    if dot_active {
        p.fill(rect(r.right - 9.5, r.top + 6.5, 4.5, 4.5), 2.25, 0x5e9eff, 0.9);
    }
}

/// 估算左侧音源/音质裸触发文字宽度，供静息裸文字与按需凝结水珠共用同一锚点。
pub(super) fn quality_trigger_width(
    m: &Model,
    id: usize,
    current: bool,
    remote: bool,
) -> (String, u32, bool, f32) {
    let (source, dot_col) = source_display(m, id, current, remote);
    let can_pick = current && has_quality_menu(m, remote);
    let label = if !current {
        source.to_owned()
    } else if let Some(quality) = quality_badge_text(m, remote) {
        format!("{source} · {quality}")
    } else {
        source.to_owned()
    };
    let text_w: f32 = label
        .chars()
        .map(|c| if c.is_ascii() { 6.6 } else { 11.4 })
        .sum();
    let extra = 26. + if can_pick { 16. } else { 4. };
    (label, dot_col, can_pick, (text_w + extra).max(76.))
}

/// 判断聚合工具箱内是否存在非默认激活态（用于给「⋯」叠加极轻状态微点）。
pub(super) fn tools_has_active_indicator(m: &Model) -> bool {
    let panel_open = matches!(m.shell.panel, Some(Panel::Queue | Panel::Comments))
        && !m.shell.leaving;
    panel_open
        || m.shell.prefs.desktop
        || m.shell.prefs.offset != 0
        || matches!(
            m.media.mode,
            PlayMode::Shuffle | PlayMode::RepeatOne | PlayMode::RepeatAll
        )
}

pub(super) fn render_bottom_progress(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    current: bool,
    dim: f32,
) -> Result<()> {
    let light = theme.light;
    let ink = theme.ink;
    let elapsed_label = time(m.time());
    stage_text(
        p,
        &elapsed_label,
        layout.time_left,
        11.,
        Text,
        theme.muted,
        theme.small * dim,
        light,
    )?;
    if current {
        slider::draw(p, m, layout.progress_bar, Style::StageCanvas, light)?;
    } else {
        let cy = (layout.progress_bar.top + layout.progress_bar.bottom) * 0.5;
        let h = slider::STAGE_REST_TRACK_H;
        p.fill(
            rect(
                layout.progress_bar.left,
                cy - h * 0.5,
                layout.progress_bar.right - layout.progress_bar.left,
                h,
            ),
            h * 0.5,
            ink,
            0.14,
        );
    }
    Ok(())
}

pub(super) fn render_bottom_controls_static(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    id: usize,
    current: bool,
    dim: f32,
) -> Result<()> {
    let light = theme.light;
    let ink = theme.ink;
    let hover_tint = if light { 0x141620 } else { 0xffffff };
    let droplet_active = m.shell.droplet.active_if_visible();
    let dur_label = time(m.duration());
    stage_text(
        p,
        &dur_label,
        layout.duration_rect(&dur_label),
        11.,
        Text,
        theme.muted,
        theme.small * dim,
        light,
    )?;

    // 2. 左侧：音源 + 音质裸文字触发链（无常驻框；点击按需凝结液态玻璃音质水珠）。
    let remote = m.shell.streams.contains_key(&id);
    let (label, dot_col, can_pick, trigger_w) = quality_trigger_width(m, id, current, remote);
    let q_rect = layout.quality_trigger(trigger_w);
    if droplet_active != Some(StageDroplet::Quality) {
        let action = Action::Do(Cmd::StageDroplet(StageDroplet::Quality));
        let (face, hover, press) = if can_pick {
            let (_, h, pr) = m.effect(Kind::Quality, action, q_rect);
            (scaled(q_rect, 1. + 0.03 * h - 0.04 * pr, 0.), h, pr)
        } else {
            (q_rect, 0., 0.)
        };
        if can_pick && (hover > 0.001 || press > 0.001) {
            let feedback = (if light { 0.06 } else { 0.09 }) * hover + 0.05 * press;
            p.fill(face, (face.bottom - face.top) * 0.5, hover_tint, feedback);
        }
        let cy = (face.top + face.bottom) * 0.5;
        p.fill(rect(face.left + 8., cy - 3.25, 6.5, 6.5), 3.25, dot_col, dim);
        let text_left = face.left + 20.;
        let chevron_space = if can_pick { 16. } else { 4. };
        stage_text(
            p,
            &label,
            rect(
                text_left,
                face.top,
                (face.right - text_left - chevron_space).max(1.),
                face.bottom - face.top,
            ),
            11.5,
            Text,
            if hover > 0.25 { ink } else { theme.sub },
            ((theme.secondary + 0.2 * hover).min(1.)) * dim,
            light,
        )?;
        if can_pick {
            stage_text(
                p,
                "\u{e70e}",
                rect(face.right - 16., face.top + 0.5, 11., face.bottom - face.top),
                9.5,
                Icon,
                theme.sub,
                theme.secondary * 0.85 * dim,
                light,
            )?;
            m.register(q_rect, action);
        }
    }

    // 3. 中央：三键核心裸播控（上一首 / 播放·暂停 / 下一首）。
    let cy = layout.controls_y;
    let step = layout.transport_step;
    let play_glyph = if m.playing() { "\u{e769}" } else { "\u{e768}" };
    for (dx, action, glyph, size, hit) in [
        (-step, Action::Step(-1), "\u{e892}", 19.5, 40.),
        (0., Action::Toggle, play_glyph, 27., 48.),
        (step, Action::Step(1), "\u{e893}", 19.5, 40.),
    ] {
        if !current && action != Action::Toggle {
            continue;
        }
        let hit = f32::min(hit, step);
        stage_bare_button(
            p,
            m,
            action,
            rect(layout.transport_cx + dx - hit * 0.5, cy - hit * 0.5, hit, hit),
            glyph,
            ink,
            theme.primary * if droplet_active.is_some() { 0.84 } else { 1.0 },
            size,
            hover_tint,
            ink,
            0.,
            light,
        )?;
    }

    // 4. 右侧：极简裸音量图标 + 极简裸聚合工具「⋯」图标（点击互斥按需凝结液态玻璃水珠）。
    if droplet_active != Some(StageDroplet::Volume) {
        let vol_action = Action::Do(Cmd::StageDroplet(StageDroplet::Volume));
        stage_bare_button(
            p,
            m,
            vol_action,
            layout.volume_trigger,
            volume_glyph(m.media.volume()),
            theme.sub,
            theme.secondary * dim,
            16.,
            hover_tint,
            ink,
            0.,
            light,
        )?;
    }

    if droplet_active != Some(StageDroplet::Tools) {
        let tools_action = Action::Do(Cmd::StageDroplet(StageDroplet::Tools));
        let r = layout.tools_trigger;
        m.register(r, tools_action);
        let (_, hover, press) = m.effect(Kind::Circle, tools_action, r);
        let scale = 1. + 0.09 * hover - 0.09 * press;
        let face = scaled(r, scale, 0.);
        if hover > 0.001 || press > 0.001 {
            let feedback = (if light { 0.06 } else { 0.09 }) * hover + 0.06 * press;
            p.fill(face, (face.bottom - face.top) * 0.5, hover_tint, feedback);
        }
        draw_ellipsis(
            p,
            face,
            if hover > 0.25 { ink } else { theme.sub },
            ((theme.secondary + 0.18 * hover).min(1.)) * dim,
            light,
            tools_has_active_indicator(m),
            true,
        );
    }

    Ok(())
}

pub(super) fn render_bottom_dock(
    p: &Paint,
    m: &mut Model,
    layout: &StageLayout,
    theme: Theme,
    id: usize,
    current: bool,
) -> Result<()> {
    let dim = if m.shell.droplet.active_if_visible().is_some() {
        0.72
    } else {
        1.0
    };
    render_bottom_progress(p, m, layout, theme, current, dim)?;
    render_bottom_controls_static(p, m, layout, theme, id, current, dim)
}
