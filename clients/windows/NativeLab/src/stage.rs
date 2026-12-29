// 双栏播放舞台的切歌混合、顶部抓手、左右栏调度、零背景底控与按需液态玻璃水珠。
mod controls;
mod dock;
pub mod droplet;
mod droplet_content;
mod inline;
mod inline_comments;
mod layer_cache;
pub mod layout;
mod lyrics;
#[cfg(test)]
mod tests;
mod theme;
pub(crate) use theme::bright_surface;

pub(crate) use controls::{localized_quality_label, play_mode_glyph, playing_quality, quality_badge_text};
#[cfg(test)]
pub(crate) use controls::comment_badge_text as comment_badge_text_for_test;
#[cfg(test)]
pub(crate) use dock::quality_trigger_width as quality_trigger_width_for_test;
pub(crate) use inline::inline_panel;
pub(crate) use layer_cache::StageLayerCache;
pub use lyrics::LyricsState;

use crate::{
    interactions::Kind,
    model::{Action, Model},
    paint::*,
    view::Scene,
    widgets::circle_button,
};
use layout::StageLayout;
use theme::Theme;
use windows::core::Result;

pub fn render(scene: &mut Scene, m: &mut Model) -> Result<()> {
    let (w, h, p) = (scene.w, scene.h, &scene.p);
    let f = m.stage.frame;
    let base = transform(
        f.scale,
        w * (1. - f.scale) * 0.5,
        h * (1. - f.scale) * 0.5 + f.y,
    );
    p.matrix(base);
    let area = rect(0., 0., w, h);
    let layered = f.radius > 0. || f.opacity < 1.;
    if layered {
        p.layer(area, f.radius, f.opacity)?;
    }
    let id = m.display_index();
    let current = id != usize::MAX;
    let theme = Theme::new(p.albums.stage_luminance(id));
    let light = theme.light;
    let hover_tint = if light { 0x141620 } else { 0xffffff };
    p.stage_palette(light)?;
    let layout = StageLayout::compute(w, h);

    // 稳态仅歌词与底控动效期间复用静态舞台离屏层，底控按钮与音量微气泡实时叠绘零击穿。
    if layer_cache::eligible(m, p, layered, &scene.stage_cache) && scene.overlay_bounds(m).is_none() {
        layer_cache::render_cached_static(scene, m, &layout, theme, id, current)?;
        lyrics::render_right_column(&scene.p, m, &layout, theme, base, current, h)?;
        dock::render_bottom_dock(&scene.p, m, &layout, theme, id, current)?;
        scene.p.matrix(transform(1., 0., 0.));
        render_stage_volume_hud(scene, m, &layout, light)?;
        if m.shell.droplet.visible() {
            droplet::render_droplet(scene, m, &layout, theme, id, current)?;
        }
        return Ok(());
    }

    if layered {
        p.fill(area, 0., 0x12131a, 1.);
    } else {
        p.clear(0x12131a, 1.);
    }
    if m.demo() {
        if m.crossfade < 1. {
            history(p, m, area, 0., true)?;
        }
        p.image(id, area, 0., true, m.crossfade)?;
    } else if current {
        p.albums.render_backdrop(&p.dc, area);
    }
    // WPF 弹层的取景源是 StageBokehCacheHost，在柔光和颗粒之前截取。
    if !layered && m.stage.open {
        if let Some(bounds) = scene.overlay_bounds(m) {
            scene.gpu.capture_backdrop(bounds)?;
        }
    }
    theme.scrim(p, area)?;

    // 顶部收起抓手（悬停宽 1.18x、高 1.12x 弹性伸展）与左上角 34×34 下拉收起键。
    let handle = rect(w * 0.5 - 42., 6., 84., 26.);
    m.register(handle, Action::Grab);
    let (_, hover, _) = m.effect(Kind::Grab, Action::Grab, handle);
    let span = 44. * (1. + 0.18 * hover);
    let grip = 4.5 * (1. + 0.12 * hover);
    p.fill(
        rect((w - span) / 2., 19. - grip / 2., span, grip),
        grip / 2.,
        if light { 0x141620 } else { 0xffffff },
        if light {
            (56. + 46. * hover) / 255.
        } else {
            (72. + 64. * hover) / 255.
        },
    );
    circle_button(
        p,
        m,
        Action::Stage,
        rect(18., 14., 34., 34.),
        "\u{e70d}",
        theme.sub,
        theme.secondary,
        16.,
        hover_tint,
        light,
    )?;

    controls::render_left_column(p, m, &layout, theme, id, current)?;
    if let Some(panel) = inline_panel(m) {
        let fade = m.shell.fade.v.clamp(0., 1.);
        let slide = m.shell.slide.v.clamp(0., 1.);
        if m.shell.leaving {
            let lyrics_alpha = (1. - fade).clamp(0., 1.);
            lyrics::render_right_column_ex(
                p,
                m,
                &layout,
                theme,
                base,
                current,
                h,
                lyrics_alpha,
                fade < 0.5,
            )?;
            inline::render_right_panel(
                p,
                m,
                &layout,
                theme,
                panel,
                current,
                h,
                fade,
                8. * (1. - slide),
                false,
            )?;
        } else {
            inline::render_right_panel(
                p,
                m,
                &layout,
                theme,
                panel,
                current,
                h,
                fade,
                12. * (1. - slide),
                true,
            )?;
        }
    } else {
        lyrics::render_right_column(p, m, &layout, theme, base, current, h)?;
    }
    dock::render_bottom_dock(p, m, &layout, theme, id, current)?;

    if layered {
        p.pop();
    }
    p.matrix(transform(1., 0., 0.));
    if m.stage.open && !layered && (f.scale - 1.0).abs() < 0.001 && f.y.abs() < 0.5 {
        render_stage_volume_hud(scene, m, &layout, light)?;
    }
    // 按需凝结液态玻璃水珠在图层与剪裁栈完全平衡后渲染，静息态零 GPU 表面与零模糊开销。
    if m.stage.open
        && !layered
        && (f.scale - 1.0).abs() < 0.001
        && f.y.abs() < 0.5
        && m.shell.droplet.visible()
    {
        droplet::render_droplet(scene, m, &layout, theme, id, current)?;
    }
    Ok(())
}

/// 舞台滚轮调节音量时在右下角音量图标正上方浮现与底栏一致的极简百分比微气泡。
fn render_stage_volume_hud(
    scene: &mut Scene,
    m: &Model,
    layout: &StageLayout,
    light: bool,
) -> Result<()> {
    if m.shell.droplet.active_if_visible() == Some(droplet::StageDroplet::Volume)
        || m.shell.micro.hud <= 0.
    {
        return Ok(());
    }
    let vcx = (layout.volume_trigger.left + layout.volume_trigger.right) * 0.5;
    scene.volume_hud_centered(
        m.media.volume(),
        light,
        vcx,
        layout.volume_trigger.top + 8.,
        m.shell.micro.hud,
        1.0,
    )
}

// 保留切歌打断时的混合权重，从上一帧而非上一首原图开始新过渡。
pub(super) fn history(p: &Paint, m: &Model, r: Rect, radius: f32, background: bool) -> Result<()> {
    if m.shell.micro.blend.is_empty() {
        return p.image(m.previous, r, radius, background, 1.);
    }
    let mut total = 0.;
    for &(i, w) in &m.shell.micro.blend {
        total += w;
        p.image(i, r, radius, background, w / total.max(0.001))?;
    }
    Ok(())
}
