// 原生封面流的透视摄影机、十一张可见槽位、弹簧阻尼滑轨与轻雾镜面台面。
mod controls;
mod cover_sync;
mod deck;
mod flip;
mod materials;
mod motion;
#[cfg(test)]
mod tests;

use crate::{
    model::{Action, Model},
    paint::{
        inside, rect,
        Font::{Center, CenterBold},
        Rect,
    },
    shell::{Cmd, Panel},
    view::{ink, Scene},
};
use controls::page_layout;
#[cfg(test)]
use controls::{control_layout, flip_button_label};
use deck::Item;
use motion::{CardPose, Motion};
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
    resolved_covers: std::collections::HashMap<String, Vec<String>>,
    motion: Motion,
}

impl Flow {
    pub fn recommendation(&self) -> Option<&[usize]> {
        let item = self.items.get(self.active)?;
        (!item.recommend.is_empty()).then_some(item.recommend.as_slice())
    }

    pub fn moving(&self) -> bool {
        self.motion.moving(self.visual, self.active, self.dragging)
    }

    pub fn tick(&mut self, dt: f32) {
        let max_index = self.items.len().saturating_sub(1) as f32;
        self.motion
            .tick(dt, &mut self.visual, self.active, max_index, self.dragging);
    }

    fn record_swap(&mut self, old: usize, next: usize) {
        if old == next {
            return;
        }
        let total = self.items.len();
        if let Some(prev) = self.items.get(old) {
            let meta = prev.meta_line(old, total);
            self.motion
                .text
                .trigger(prev.title.clone(), meta, (next as i32 - old as i32) as f32);
        }
    }

    pub fn change(&mut self, delta: i32) {
        if self.items.is_empty() || delta == 0 {
            return;
        }
        let old = self.active;
        let max = self.items.len().saturating_sub(1);
        let next = old.saturating_add_signed(delta as isize).min(max);
        let at_edge = next == old;
        if !at_edge {
            self.cancel_play();
            self.record_swap(old, next);
        }
        self.dragging = false;
        self.active = next;
        self.motion
            .on_step(delta, next as i32 - old as i32, at_edge);
    }

    pub fn cancel_play(&mut self) {
        self.pending = false;
    }

    pub fn drag(&mut self, dx: f32) {
        if self.items.len() < 2 {
            return;
        }
        if !self.dragging {
            self.dragging = true;
            self.cancel_play();
            self.motion.begin_drag(self.visual);
        }
        let max_index = (self.items.len() - 1) as f32;
        let delta_cards = -dx / (self.width * 0.20).max(96.);
        self.visual = self.motion.drag(delta_cards, max_index);
        let next = self.visual.clamp(0., max_index).round_ties_even() as usize;
        if next != self.active {
            self.record_swap(self.active, next);
            self.active = next;
        }
    }

    pub fn release(&mut self) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        if self.items.is_empty() {
            return;
        }
        let max_index = (self.items.len() - 1) as f32;
        let old = self.active;
        let next = self.motion.release(self.visual, max_index);
        if next != old {
            self.record_swap(old, next);
            self.active = next;
        }
    }

    /// 失焦或捕获丢失时原地取消拖拽，不带入甩动惯性多翻一页。
    pub fn cancel_drag(&mut self) {
        if !self.dragging {
            return;
        }
        self.dragging = false;
        self.motion.suspend();
    }
}

// 将 WPF 右手坐标系中的单位正方形投到 Direct2D 的齐次坐标，x 和 y 都参与透视除法。
const SIZE: f64 = 384.;
const LOCAL: f64 = 2.28 / SIZE;
const SEAM: f64 = 370.;
const REFLECTION: f64 = 0.78 / LOCAL;

fn projection_span(area: Rect) -> f32 {
    (area.right - area.left).min((area.bottom - area.top) * 2.05)
}

fn camera(area: Rect, delta: f32, reflect: bool) -> Matrix4x4 {
    camera_posed(area, delta, reflect, CardPose::default(), 0.)
}

fn camera_posed(area: Rect, delta: f32, reflect: bool, pose: CardPose, vel_tilt: f32) -> Matrix4x4 {
    let distance = delta.abs() as f64;
    let side = delta.signum() as f64;
    let blend = distance.min(1.);
    let extra = (distance - 1.).max(0.);
    let center_weight = 1. - blend;
    let hover = pose.hover as f64;
    let press = pose.press as f64;

    let x = side * (blend * 1.66 + extra * 0.78);
    let hover_z = (0.08 * center_weight + 0.12 * (1. - center_weight)) * hover - 0.08 * press;
    let z = (1. - blend) * 1.18 - blend * (0.52 + extra * 0.24) + hover_z;
    let peek_yaw = side * (1. - center_weight) * 4.5 * hover;
    let dyn_yaw = (vel_tilt as f64) * (0.25 + 0.75 * blend);
    let angle = -side * blend * 53. + peek_yaw + dyn_yaw;
    let (sin, cos) = angle.to_radians().sin_cos();
    let base_scale = (1. - 0.14 * blend - 0.035 * extra).max(0.66);
    let micro_scale =
        1. + (0.016 * center_weight + 0.022 * (1. - center_weight)) * hover - 0.024 * press;
    let scale = base_scale * micro_scale;

    // 横向视角只在高度足够时随窗口增大，给悬停放大和倒影留出纵向余量。
    let span = projection_span(area);
    let focus = span as f64 * 0.5 / (std::f64::consts::PI / 8.).tan();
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

fn remote_cover_id(url: &str) -> usize {
    let mut hash = DefaultHasher::new();
    url.hash(&mut hash);
    hash.finish() as usize | (1usize << (usize::BITS - 1))
}

fn queue(m: &mut Model, s: &Scene, i: usize, priority: bool) -> Option<usize> {
    let urls: Vec<String> = {
        let card = &m.shell.flow.items[i];
        std::iter::once(&card.cover)
            .chain(&card.cover_fallbacks)
            .filter(|u| !u.trim().is_empty())
            .cloned()
            .collect()
    };
    for url in &urls {
        let id = remote_cover_id(url);
        if s.p.albums.pin_if_loaded_for(id, true) {
            return Some(id);
        }
        if s.p.albums.unavailable(id)
            || m.online
                .cover_cooling_down(url, crate::online::CoverSize::Full, priority)
        {
            continue;
        }
        let path = if priority {
            m.online.cover_priority(url)
        } else {
            m.online.cover(url)
        };
        if let Some(path) = path {
            if priority {
                s.p.queue_path_priority(id, &path);
            } else {
                s.p.queue_path(id, &path);
            }
            return Some(id);
        }
        // 原图仍在后台下载时，优先显示已缓存的缩略预览图并在下载完成后无缝升级，避免黑胶占位。
        if s.p.albums.pin_if_loaded(id) {
            return Some(id);
        }
        if let Some(preview) = m.online.cover_preview_ready(url) {
            s.p.queue_path_sized(id, &preview, false);
            return Some(id);
        }
        return Some(id);
    }
    let tracks: Vec<usize> = m.shell.flow.items[i]
        .tracks
        .iter()
        .take(16)
        .copied()
        .collect();
    for id in tracks {
        if s.p.albums.pin_if_loaded(id) {
            return Some(id);
        }
        if s.p.albums.unavailable(id) {
            continue;
        }
        if m.media
            .tracks
            .get(id)
            .is_some_and(|t| !t.path.as_os_str().is_empty())
        {
            s.p.queue_cover(m, id);
            return Some(id);
        }
        if m.demo() {
            return Some(id);
        }
    }
    None
}

impl Scene {
    pub fn coverflow(&mut self, m: &mut Model) -> Result<()> {
        let layout = page_layout(self.w, self.h);
        let area = layout.stage;
        let width = area.right - area.left;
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
                CenterBold,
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
        let flipped = m.shell.panel == Some(Panel::Flip) && !m.shell.leaving;
        let dragging = m.shell.flow.dragging;
        let vel_tilt = m.shell.flow.motion.velocity_tilt();
        let center = visual.clamp(0., (count - 1) as f32).round_ties_even() as usize;

        m.register(
            rect(240., 0., width * 0.34, area.bottom),
            Action::Do(Cmd::Flow(-1)),
        );
        m.register(
            rect(240. + width * 0.66, 0., width * 0.34, area.bottom),
            Action::Do(Cmd::Flow(1)),
        );

        // 先排队焦点附近的图片：中心与紧邻卡片走高优通道，已驻留纹理直接 pin 复用。
        let mut cards = [None; 11];
        for d in [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5] {
            if let Some(i) = center.checked_add_signed(d).filter(|&i| i < count) {
                let id = queue(m, self, i, d.abs() <= 1);
                cards[(d + 5) as usize] = Some((i, id));
            }
        }

        // 先按从远到近计算投影包围盒并识别最前层悬停/按压卡片。
        let order = [0, 10, 1, 9, 2, 8, 3, 7, 4, 6, 5];
        let mut projected = Vec::with_capacity(11);
        let mut hovered_card = None;
        let mut pressed_card = None;
        for slot in order {
            let Some((i, id)) = cards[slot] else {
                continue;
            };
            let rel = i as f32 - visual;
            let pose = m.shell.flow.motion.card_pose(i);
            let t = camera_posed(area, rel, false, pose, vel_tilt);
            let r = bounds(&t, area);
            if r.left >= r.right || r.top >= r.bottom {
                continue;
            }
            if !flipped && !dragging && inside(r, m.cursor.0, m.cursor.1) {
                hovered_card = Some(i);
                let act = Action::Do(Cmd::Flow(i as i32 - active as i32));
                if m.pressed(act) {
                    pressed_card = Some(i);
                }
            }
            projected.push((i, id, rel, pose, t, r));
        }
        m.shell
            .flow
            .motion
            .sync_card_pointer(hovered_card, pressed_card);

        let center_seam_y = project(&camera(area, 0., false), 192., SEAM as f32).1;
        let mirror = rect(0., (SEAM - REFLECTION) as f32, 384., REFLECTION as f32);

        self.p.clip(area);
        let mut materials = self.p.flow.0.borrow_mut();
        materials.begin(&self.p, area, m.light)?;
        for &(i, id, rel, pose, t, r) in &projected {
            let pair = materials.pair(&self.p, id, m.light)?;
            let reflected = camera_posed(area, rel, true, pose, vel_tilt);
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
        self.p.pop();
        materials.finish_mist(&self.p, center_seam_y);
        drop(materials);
        self.p.unclip();

        self.p
            .fade_top(rect(240., 0., width, 64.), m.light, false)?;
        self.draw_flow_meta(m, layout, active, count, c)?;
        self.draw_flow_controls(m, layout.controls, flipped)
    }
}

/// 翻转卡只遮挡唱片，底栏四个按钮仍使用绘制时相同的位置。
pub(crate) fn register_flipped_controls(m: &mut Model, w: f32, h: f32) {
    let c = page_layout(w, h).controls;
    for (r, cmd) in [
        (c.prev, Cmd::Flow(-1)),
        (c.play, Cmd::FlowPlay),
        (c.flip, Cmd::Dismiss),
        (c.next, Cmd::Flow(1)),
    ] {
        m.register(r, Action::Do(cmd));
    }
}
