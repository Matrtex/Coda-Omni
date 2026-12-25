// 主页、本地列表、专辑墙和播放胶囊共享同一组绘制与点击区域。
use crate::{
    gpu::Gpu,
    model::{Action, Model},
    paint::{Font::*, *},
    stage,
};
use std::path::Path;
use windows::core::Result;

pub struct Scene {
    pub p: Paint,
    pub gpu: Gpu,
    pub w: f32,
    pub h: f32,
}
pub fn time(seconds: f32) -> String {
    let t = seconds as u32;
    format!("{}:{:02}", t / 60, t % 60)
}
pub fn ink(m: &Model) -> u32 {
    if m.light {
        0x141518
    } else {
        0xffffff
    }
}

pub fn button(
    p: &Paint,
    m: &mut Model,
    action: Action,
    r: Rect,
    glyph: &str,
    color: u32,
    size: f32,
) -> Result<()> {
    m.register(r, action);
    let (face, hover, press) = m.effect(crate::interactions::Kind::Button, action, r);
    if hover > 0. {
        p.fill(face, (face.bottom - face.top) * 0.5, color, hover * 0.11);
    }
    p.text(
        glyph,
        face,
        size * (1. + 0.035 * hover - 0.075 * press),
        Icon,
        color,
        0.92 + 0.08 * hover,
    )
}

impl Scene {
    pub fn frame(&mut self, m: &mut Model, capture: Option<&Path>) -> Result<()> {
        m.shell.micro.begin();
        self.p.local_theme = (!m.demo()).then_some(m.light);
        self.p.albums.begin(m.media.revision);
        if m.page != crate::model::Page::Flow {
            self.p.flow.clear();
        }
        if let Some(url) = m.shell.covers.get(&m.display_index()) {
            if let Some(path) = m.online.cover(url) {
                self.p.queue_path(m.display_index(), &path);
            }
        }
        self.p.queue_cover(m, m.display_index());
        self.gpu.begin();
        let f = m.stage.frame;
        m.hotspots.clear();
        self.p.matrix(transform(1., 0., 0.));
        self.p.clear(if m.light { 0xfafafb } else { 0x0b0b0d }, 1.);
        if f.opacity < 1. || f.scale < 1. || f.y.abs() > 0.001 {
            self.home(m)?;
            if !matches!(m.page, crate::model::Page::Wall | crate::model::Page::Flow)
                && m.scroll > 0.
            {
                self.p.scroll_fade(
                    rect(240., 0., (self.w - 240.).max(0.), 56.),
                    m.light,
                    (m.scroll / 28.).clamp(0., 1.),
                )?;
            }
            if !m.stage.open {
                if let Some(bounds) = self.overlay_bounds(m) {
                    self.gpu.capture_backdrop(bounds)?;
                }
            }
            if f.bar_opacity > 0.001 {
                self.bar(m)?;
            }
        }
        if m.stage.open {
            m.hotspots.clear();
        }
        if f.opacity > 0. {
            let bookmark = m.hotspots.len();
            stage::render(self, m)?;
            // 正在退场的图层不再吞掉下层点击；入场/拖动时按实际显示坐标命中。
            if !m.stage.open {
                m.hotspots.truncate(bookmark);
            } else {
                let x = self.w * (1. - f.scale) * 0.5;
                let y = self.h * (1. - f.scale) * 0.5 + f.y;
                for (r, _) in &mut m.hotspots {
                    r.left = r.left * f.scale + x;
                    r.right = r.right * f.scale + x;
                    r.top = r.top * f.scale + y;
                    r.bottom = r.bottom * f.scale + y;
                }
            }
        }
        // 舞台上浮层跟随封面的感知亮度，退出时仍沿用用户原先选择的主题。
        let theme = m.light;
        if m.stage.open {
            m.light = self.p.albums.stage_light(m.display_index());
        }
        let overlays = self.titlebar(m).and_then(|_| self.overlays(m));
        m.light = theme;
        overlays?;
        if !m.stage.open
            && m.shell.panel.is_none()
            && m.shell.edit.is_none()
            && inside(rect(152., 18., 74., 25.), m.cursor.0, m.cursor.1)
            && m.online.update_count() > 0
        {
            let detail = m.online.update_details();
            let height = 20. * (detail.lines().count().clamp(1, 6) as f32) + 14.;
            let tip = rect(142., 48., 320., height);
            self.p
                .fill(tip, 10., if theme { 0xffffff } else { 0x222328 }, 0.98);
            self.p.wrapped(
                detail,
                rect(154., 55., 296., height - 14.),
                12.,
                ink(m),
                0.95,
            )?;
        }
        self.gpu.clear_backdrop();
        for (r, a) in m.hotspots.iter().rev() {
            if let Action::Select(i)
            | Action::Do(crate::shell::Cmd::Play(i) | crate::shell::Cmd::QueuePlay(i)) = a
            {
                if r.bottom > 0. && r.top < self.h && r.left < self.w && r.right > r.left {
                    if let Some(url) = m.shell.covers.get(i) {
                        if let Some(path) = m.online.cover(url) {
                            self.p.queue_path(*i, &path);
                        }
                    } else {
                        self.p.queue_cover(m, *i);
                    }
                }
            }
        }
        if let Some(active) = m.shell.focus {
            if let Some((r, _)) = m.hotspots.iter().find(|(_, a)| *a == active) {
                self.p.edge(*r, 7., ink(m), 0.68);
            }
        }
        self.gpu.set_theme(m.light);
        self.gpu.finish(m.wave, capture, !m.stage.open)
    }
}
