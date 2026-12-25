// 原生封面流的透视摄影机、十一张可见槽位、选择惯性与镜面台面。
mod deck;
mod flip;
mod materials;
#[cfg(test)]
mod tests;

use crate::{
    glass::{self, Variant},
    model::{Action, Model},
    paint::{
        rect,
        Font::{Center, Icon},
        Rect,
    },
    shell::{Cmd, Panel},
    view::{ink, Scene},
    widgets::response,
};
use deck::Item;
use std::hash::{DefaultHasher, Hash, Hasher};
use windows::{core::Result, Win32::Graphics::Direct2D::D2D1_INTERPOLATION_MODE_ANISOTROPIC};
use windows_numerics::Matrix4x4;

// 设备资源随 Paint 先于交换链释放，保留在模型中会阻止同一 HWND 重建交换链。
#[derive(Default)]
pub(crate) struct Materials(std::cell::RefCell<materials::Materials>);
impl Materials {
    pub(crate) fn clear(&mut self) {
        *self.0.get_mut() = Default::default();
    }
}

#[derive(Default)]
pub struct Flow {
    pub items: Vec<Item>,
    active: usize,
    visual: f32,
    dragging: bool,
    width: f32,
    stamp: u64,
    loaded: Option<String>,
    bound: Option<usize>,
    pending: bool,
}

impl Flow {
    pub fn recommendation(&self) -> Option<&[usize]> {
        let item = self.items.get(self.active)?;
        (!item.recommend.is_empty()).then_some(item.recommend.as_slice())
    }
    pub fn moving(&self) -> bool {
        !self.dragging && self.visual != self.active as f32
    }
    pub fn tick(&mut self, dt: f32) {
        if !self.moving() {
            return;
        }
        let diff = self.active as f32 - self.visual;
        if diff.abs() < 0.002 {
            self.visual = self.active as f32;
        } else {
            self.visual += diff * (1. - (-12.5 * dt.clamp(0.004, 0.05)).exp());
        }
    }
    pub fn change(&mut self, delta: i32) {
        let next = self
            .active
            .saturating_add_signed(delta as isize)
            .min(self.items.len().saturating_sub(1));
        if self.active != next {
            self.cancel_play();
        }
        self.dragging = false;
        self.active = next;
    }
    pub fn cancel_play(&mut self) {
        self.pending = false;
    }
    pub fn drag(&mut self, dx: f32) {
        if self.items.len() < 2 {
            return;
        }
        self.dragging = true;
        self.cancel_play();
        self.visual = (self.visual - dx / (self.width * 0.20).max(96.))
            .clamp(0., (self.items.len() - 1) as f32);
        self.active = self.visual.round_ties_even() as usize;
    }
    pub fn release(&mut self) {
        self.dragging = false;
    }
}

// 将 WPF 右手坐标系中的单位正方形投到 Direct2D 的齐次坐标，x 和 y 都参与透视除法。
const SIZE: f64 = 384.;
const LOCAL: f64 = 2.28 / SIZE;
const SEAM: f64 = 370.;
const REFLECTION: f64 = 0.78 / LOCAL;

fn camera(area: Rect, delta: f32, reflect: bool) -> Matrix4x4 {
    let distance = delta.abs() as f64;
    let side = delta.signum() as f64;
    let blend = distance.min(1.);
    let extra = (distance - 1.).max(0.);
    let x = side * (blend * 1.66 + extra * 0.78);
    let z = (1. - blend) * 1.18 - blend * (0.52 + extra * 0.24);
    let (sin, cos) = (-side * blend * 53.).to_radians().sin_cos();
    let scale = (1. - 0.14 * blend - 0.035 * extra).max(0.66);
    let focus = (area.right - area.left) as f64 * 0.5 / (std::f64::consts::PI / 8.).tan();
    let cx = (area.left + area.right) as f64 * 0.5;
    let cy = (area.top + area.bottom) as f64 * 0.5;
    let pitch = 0.072f64.atan();
    let (s, c) = pitch.sin_cos();
    let project = |u: f64, v: f64| {
        let dx = (u - SIZE * 0.5) * LOCAL * scale;
        let dz = if reflect { -0.002 * scale } else { 0. };
        let px = x + dx * cos + dz * sin;
        let py = -1.06 - 0.32 + (SEAM - v) * LOCAL * scale * if reflect { -1. } else { 1. };
        let pz = 8.75 - z + dx * sin - dz * cos;
        let w = pz * c - py * s;
        [cx * w + focus * px, cy * w - focus * (py * c + pz * s), w]
    };
    let base = project(0., 0.);
    let a = project(1., 0.);
    let b = project(0., 1.);
    let dx = |i: usize| (a[i] - base[i]) as f32;
    let dy = |i: usize| (b[i] - base[i]) as f32;
    Matrix4x4 {
        M11: dx(0),
        M12: dx(1),
        M14: dx(2),
        M21: dy(0),
        M22: dy(1),
        M24: dy(2),
        M33: 1.,
        M41: base[0] as f32,
        M42: base[1] as f32,
        M44: base[2] as f32,
        ..Default::default()
    }
}

fn project(t: &Matrix4x4, x: f32, y: f32) -> (f32, f32) {
    let w = x * t.M14 + y * t.M24 + t.M44;
    (
        (x * t.M11 + y * t.M21 + t.M41) / w,
        (x * t.M12 + y * t.M22 + t.M42) / w,
    )
}

fn bounds(t: &Matrix4x4, area: Rect) -> Rect {
    let mut r = Rect {
        left: area.right,
        right: area.left,
        top: area.bottom,
        bottom: area.top,
    };
    for x in [14., 370.] {
        for y in [14., 370.] {
            let (u, v) = project(t, x, y);
            r.left = r.left.min(u);
            r.right = r.right.max(u);
            r.top = r.top.min(v);
            r.bottom = r.bottom.max(v);
        }
    }
    Rect {
        left: r.left.max(area.left),
        right: r.right.min(area.right),
        top: r.top.max(area.top),
        bottom: r.bottom.min(area.bottom),
    }
}

fn queue(m: &mut Model, s: &Scene, i: usize) -> Option<usize> {
    let card = &m.shell.flow.items[i];
    if !card.cover.is_empty() {
        let mut hash = DefaultHasher::new();
        card.cover.hash(&mut hash);
        let id = hash.finish() as usize | (1usize << (usize::BITS - 1));
        if let Some(path) = m.online.cover(&card.cover) {
            s.p.queue_path(id, &path);
        }
        Some(id)
    } else {
        let id = card.tracks.first().copied()?;
        s.p.queue_cover(m, id);
        Some(id)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ControlLayout {
    pub(super) prev: Rect,
    pub(super) play: Rect,
    pub(super) flip: Rect,
    pub(super) next: Rect,
}

pub(super) fn control_layout(cx: f32, y: f32) -> ControlLayout {
    ControlLayout {
        prev: rect(cx - 159., y, 34., 34.),
        play: rect(cx - 115., y, 114., 34.),
        flip: rect(cx + 9., y, 106., 34.),
        next: rect(cx + 125., y, 34., 34.),
    }
}

pub(super) fn flip_button_label(flipped: bool) -> &'static str {
    if flipped {
        "返回封面"
    } else {
        "翻转曲目"
    }
}

impl Scene {
    pub fn coverflow(&mut self, m: &mut Model) -> Result<()> {
        let width = self.w - 240.;
        let area = rect(240., 0., width, (self.h - 192.).max(128.));
        let cx = 240. + width * 0.5;
        let c = ink(m);
        let count = m.shell.flow.items.len();
        if count == 0 {
            let loading = m.shell.busy || m.media.importing;
            if loading {
                return self.p.loading_full(
                    m,
                    area,
                    "正在加载 3D 唱片封面流…",
                    "封面与歌单就绪后自动呈现",
                );
            }
            self.p.text(
                "暂无可浏览的唱片与歌单",
                rect(260., area.bottom * 0.5, width - 40., 32.),
                20.,
                Center,
                c,
                0.93,
            )?;
            return self.p.text(
                "登录平台或导入本地无损音频后即可使用 3D 封面流",
                rect(260., area.bottom * 0.5 + 36., width - 40., 22.),
                12.5,
                Center,
                c,
                0.58,
            );
        }
        m.shell.flow.width = width;
        let active = m.shell.flow.active;
        let visual = m.shell.flow.visual;
        let center = visual.round_ties_even() as usize;
        m.register(
            rect(240., 0., width * 0.34, area.bottom),
            Action::Do(Cmd::Flow(-1)),
        );
        m.register(
            rect(240. + width * 0.66, 0., width * 0.34, area.bottom),
            Action::Do(Cmd::Flow(1)),
        );
        // 先排队焦点附近的图片，后台取图时只创建一次中性占位材质。
        let mut cards = [None; 11];
        for d in [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5] {
            if let Some(i) = center.checked_add_signed(d).filter(|&i| i < count) {
                let id = queue(m, self, i);
                cards[(d + 5) as usize] = Some((i, id));
            }
        }
        self.p.clip(area);
        let mut materials = self.p.flow.0.borrow_mut();
        materials.begin(&self.p, area, m.light)?;
        for slot in [0, 10, 1, 9, 2, 8, 3, 7, 4, 6, 5] {
            let Some((i, id)) = cards[slot] else {
                continue;
            };
            let rel = i as f32 - visual;
            let t = camera(area, rel, false);
            let r = bounds(&t, area);
            if r.left >= r.right || r.top >= r.bottom {
                continue;
            }
            let pair = materials.pair(&self.p, id, m.light)?;
            let reflected = camera(area, rel, true);
            let mirror = rect(0., (SEAM - REFLECTION) as f32, 384., REFLECTION as f32);
            unsafe {
                self.p.dc.DrawBitmap(
                    &pair.reflection,
                    Some(&mirror),
                    1.,
                    D2D1_INTERPOLATION_MODE_ANISOTROPIC,
                    Some(&mirror),
                    Some(&reflected),
                );
                self.p.dc.DrawBitmap(
                    &pair.cover,
                    None,
                    1.,
                    D2D1_INTERPOLATION_MODE_ANISOTROPIC,
                    None,
                    Some(&t),
                );
            }
            m.register(r, Action::Do(Cmd::Flow(i as i32 - active as i32)));
        }
        drop(materials);
        self.p.pop();
        self.p.unclip();
        self.p
            .fade_top(rect(240., 0., width, 64.), m.light, false)?;
        let card = &m.shell.flow.items[active];
        let text_width = (width - 40.).min(520.);
        let y = self.h - 201.;
        self.p.text(
            &card.title,
            rect(cx - text_width * 0.5, y, text_width, 32.),
            20.,
            Center,
            c,
            0.96,
        )?;
        self.p.text(
            &format!("{} · {} / {}", card.subtitle, active + 1, count),
            rect(cx - text_width * 0.5, y + 34., text_width, 19.),
            12.5,
            Center,
            c,
            0.58,
        )?;
        let y = self.h - 139.;
        let controls = control_layout(cx, y);
        let (glass_fg, glass_a) = glass::ink(m.light, false);
        let flipped = m.shell.panel == Some(Panel::Flip) && !m.shell.leaving;

        let draw_nav =
            |this: &mut Self, m: &mut Model, r: Rect, glyph: &str, cmd: Cmd| -> Result<()> {
                let act = Action::Do(cmd);
                let (face, hover, press) = m.effect(crate::interactions::Kind::Glass, act, r);
                this.gpu.surface(
                    face,
                    17.,
                    m.light,
                    1.,
                    Variant::Standalone,
                    (0.45 * hover + 0.55 * press).min(1.),
                )?;
                this.p.text(
                    glyph,
                    face,
                    14. * (1. + 0.032 * hover - 0.067 * press),
                    Icon,
                    glass_fg,
                    glass_a,
                )?;
                m.register(r, act);
                Ok(())
            };

        draw_nav(self, m, controls.prev, "\u{e76b}", Cmd::Flow(-1))?;

        let play = controls.play;
        let play_action = Action::Do(Cmd::FlowPlay);
        self.p
            .fill(play, 17., c, 0.96 - response(m, play, play_action) * 0.18);
        let play_fg = if m.light { 0xffffff } else { 0x141518 };
        self.p.text(
            "\u{e768}",
            rect(play.left + 19., play.top, 14., 34.),
            12.,
            Icon,
            play_fg,
            1.,
        )?;
        self.p.text(
            "播放全部",
            rect(play.left + 35., play.top, play.right - play.left - 44., 34.),
            13.,
            Center,
            play_fg,
            1.,
        )?;
        m.register(play, play_action);

        let flip_cmd = if flipped { Cmd::Dismiss } else { Cmd::Flow(0) };
        let flip_act = Action::Do(flip_cmd);
        let (flip_face, hover, press) =
            m.effect(crate::interactions::Kind::Glass, flip_act, controls.flip);
        self.gpu.surface(
            flip_face,
            17.,
            m.light,
            1.,
            Variant::Standalone,
            (0.45 * hover + 0.55 * press).min(1.),
        )?;
        if flipped {
            self.p.text(
                flip_button_label(true),
                flip_face,
                13.,
                Center,
                glass_fg,
                glass_a,
            )?;
        } else {
            self.p.text(
                "\u{e72c}",
                rect(flip_face.left + 14., flip_face.top, 14., 34.),
                11.5,
                Icon,
                glass_fg,
                glass_a,
            )?;
            self.p.text(
                flip_button_label(false),
                rect(
                    flip_face.left + 30.,
                    flip_face.top,
                    flip_face.right - flip_face.left - 38.,
                    34.,
                ),
                13.,
                Center,
                glass_fg,
                glass_a,
            )?;
        }
        m.register(controls.flip, flip_act);

        draw_nav(self, m, controls.next, "\u{e76c}", Cmd::Flow(1))
    }
}
