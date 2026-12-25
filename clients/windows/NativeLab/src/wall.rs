// 搜索页的无限唱片墙、悬停信息、按需取图和独立声源范围控制。
mod catalog;
mod hot;
pub(crate) mod suggest;
pub(crate) use catalog::valid_album;
pub mod hub;
use hub::SearchHubPalette;
#[cfg(test)]
use hub::{
    clear_button_rect, hot_edge_fade, scope_rect, search_input_rect, search_pill_rect,
    should_show_hot_words, EdgeFade,
};
mod layout;
mod motion;
#[cfg(test)]
mod tests;

use crate::{
    model::{Action, Model},
    paint::{inside, rect, rgba, Font::*, Paint, Rect},
    shell::Tween,
    view::{ink, Scene},
};
use layout::{Cell, Lattice, TILE};
use std::collections::{HashMap, HashSet};
use windows::{
    core::Result,
    Win32::Graphics::Direct2D::{Common::D2D1_GRADIENT_STOP, *},
};
use windows_numerics::Vector2;

impl Paint {
    pub(crate) fn fade_top(&self, area: Rect, light: bool, wall: bool) -> Result<()> {
        let color = if light { 0xfafafb } else { 0x0b0b0d };
        let stop = |position, alpha: u8| D2D1_GRADIENT_STOP {
            position,
            color: rgba(color, alpha as f32 / 255.),
        };
        unsafe {
            let rt: &ID2D1RenderTarget = &self.dc;
            let stops = if wall {
                rt.CreateGradientStopCollection(
                    &[stop(0., 238), stop(0.56, 188), stop(1., 0)],
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?
            } else {
                rt.CreateGradientStopCollection(
                    &[stop(0., 255), stop(0.54, 246), stop(0.78, 170), stop(1., 0)],
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?
            };
            let brush = self.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: area.left,
                        Y: area.top,
                    },
                    endPoint: Vector2 {
                        X: area.left,
                        Y: area.bottom,
                    },
                },
                None,
                &stops,
            )?;
            if !wall {
                brush.SetOpacity(0.88);
            }
            self.dc.FillRectangle(&area, &brush);
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct Mosaic {
    pub library_only: bool,
    pub glide: motion::Glide,
    pub(crate) draft_empty: Option<bool>,
    pub(crate) search_blurred: bool,
    hot_press: Option<hot::Press>,
    pub(crate) reveal: hot::Reveal,
    pub(crate) hot_offset: f32,
    pub(crate) hot_max: f32,
    pub(crate) hot_strip: Option<Rect>,
    pub(crate) hot_rects: Vec<(usize, Rect)>,
    pub(crate) clear_rect: Option<Rect>,
    pub(crate) suggest: suggest::SuggestState,
    pool: Vec<catalog::Album>,
    stamp: Option<u64>,
    seed: u32,
    count: usize,
    assigned: HashMap<Cell, usize>,
    regions: HashSet<Cell>,
    explored: usize,
    more: bool,
    force: bool,
    last_probe: Option<std::time::Instant>,
    cursor: usize,
    source: Option<String>,
    hover: Option<Cell>,
    caption: Option<usize>,
    fade: Tween,
    scales: HashMap<Cell, Tween>,
}

impl Mosaic {
    fn reset(&mut self) {
        self.count = 0;
        self.assigned.clear();
        self.regions.clear();
        self.explored = 0;
        self.more = false;
        self.hover = None;
        self.caption = None;
        self.fade = Tween::default();
        self.scales.clear();
    }
    pub fn populated(&self) -> bool {
        self.count > 0
    }
    /// 唱片墙磁贴悬停放大或角标显隐过渡期间保持高刷，纯静置漂移则降至 60 Hz。
    pub fn hover_animating(&self) -> bool {
        self.fade.active() || self.scales.values().any(|t| t.active())
    }
    pub fn shuffle(&mut self) {
        self.reset();
        self.glide = Default::default();
        self.seed = self.seed.wrapping_add(1);
        self.stamp = None;
        self.force = !self.library_only;
    }
    pub fn tick(&mut self, dt: f32, p: &mut (f32, f32), v: &mut (f32, f32), inside: bool) {
        if self.count == 0 {
            return;
        }
        self.glide.advance(dt, p, v, inside);
        if !self.glide.hovering {
            self.hover = None;
        }
        self.fade.step(self.hover.is_some(), dt, 0.16, 0.14);
        self.scales.retain(|key, t| {
            let active = Some(*key) == self.hover;
            t.step(active, dt, 0.22, 0.18);
            active || t.v > 0.
        });
    }
    fn discover(&mut self, r: i32, c: i32) {
        if self.count >= 240 || self.library_only && self.count >= self.pool.len() {
            return;
        }
        if self.regions.len() > 1024 {
            self.regions.retain(|&(a, b)| {
                a.abs_diff(r.div_euclid(4)) < 8 && b.abs_diff(c.div_euclid(4)) < 8
            });
        }
        if self.regions.insert((r.div_euclid(4), c.div_euclid(4))) {
            self.explored += 1;
            if self.explored >= 3 {
                self.explored = 0;
                self.count = (self.count + 18).min(self.pool.len());
                self.more = self.count >= self.pool.len() && !self.library_only;
            }
        }
    }
}

impl Scene {
    pub fn wall(&mut self, m: &mut Model) -> Result<()> {
        m.prepare_wall();
        let area = rect(240., 0., self.w - 240., self.h);
        if m.mosaic.count > 0 {
            m.register(area, Action::Pan);
            self.p.clip(area);
            self.tiles(m, area)?;
            self.p.unclip();
            self.caption(m)?;
        } else {
            let loading = m.media.importing || (!m.mosaic.library_only && m.online.loading_wall());
            if loading {
                self.p.loading_full(m, area, "正在加载专辑墙…", "")?;
            } else {
                let mid = self.h * 0.50 - 56.;
                self.p.text(
                    "输入歌曲、歌手或专辑名开始检索",
                    rect(area.left, mid, self.w - 240., 32.),
                    17.,
                    Center,
                    ink(m),
                    0.9,
                )?;
                self.p.text(
                    "支持跨平台聚合搜索与本地资料库即时检索",
                    rect(area.left, mid + 36., self.w - 240., 24.),
                    12.5,
                    Center,
                    ink(m),
                    0.57,
                )?;
            }
        }
        m.request_albums();
        self.search_controls(m, false)
    }

    fn tiles(&self, m: &mut Model, area: Rect) -> Result<()> {
        let (dx, dy) = (m.wall.0 - 36., m.wall.1 + 108.);
        let pal = SearchHubPalette::for_theme(m.light);
        let w = &mut m.mosaic;
        let first_row = (-dy / TILE).floor() as i32;
        let last_row = ((self.h - dy) / TILE).floor() as i32;
        let lattice = Lattice::new(w.seed, w.count);
        if w.assigned.len() > 600 {
            w.assigned.retain(|&(r, c), _| {
                let x = dx + layout::offset(r, w.seed) + c as f32 * TILE;
                r >= first_row - 2
                    && r <= last_row + 2
                    && x >= -TILE * 3.
                    && x <= self.w + TILE * 2.
            });
        }
        let allow_hover =
            w.glide.hovering && m.wave.is_none() && !m.stage.open && m.shell.panel.is_none();
        let mut hover = None;
        for row in first_row..=last_row {
            let x0 = area.left + dx + layout::offset(row, w.seed);
            let y = dy + row as f32 * TILE;
            let first = ((area.left - x0) / TILE).floor() as i32;
            let last = ((area.right - x0) / TILE).floor() as i32;
            for column in first..=last {
                let x = x0 + column as f32 * TILE;
                let cell = (row, column);
                let r = rect(x, y, TILE, TILE);
                let hit = Rect {
                    left: r.left.max(area.left),
                    right: r.right.min(area.right),
                    top: r.top.max(0.),
                    bottom: r.bottom.min(self.h),
                };
                if hit.left >= hit.right || hit.top >= hit.bottom {
                    continue;
                }
                let id = *w.assigned.entry(cell).or_insert_with(|| lattice.at(cell));
                if allow_hover && inside(hit, m.cursor.0, m.cursor.1) {
                    hover = Some(cell);
                    w.caption = Some(id);
                    w.scales.entry(cell).or_default();
                }
                let image = self.request_tile(&w.pool[id], &mut m.online, &m.media);
                let scale = 1. + w.scales.get(&cell).map_or(0., |t| t.v * 0.045);
                self.draw_album(r, image, scale, pal)?;
                m.hotspots.push((hit, Action::WallAlbum(id)));
                w.discover(row, column);
            }
        }
        // 先投递屏内资源，再预取正式版相同的 260 DIP 边带。边带不绘制、不注册点击。
        let margin = 260.;
        let first = ((-dy - margin) / TILE).floor() as i32;
        let last = ((self.h - dy + margin) / TILE).floor() as i32;
        for row in first..=last {
            let x0 = dx + layout::offset(row, w.seed);
            let left = ((-margin - x0) / TILE).floor() as i32;
            let right = ((area.right - area.left + margin - x0) / TILE).floor() as i32;
            for column in left..=right {
                let x = x0 + column as f32 * TILE;
                if row >= first_row
                    && row <= last_row
                    && x + TILE > 0.
                    && x < area.right - area.left
                {
                    continue;
                }
                let cell = (row, column);
                let id = *w.assigned.entry(cell).or_insert_with(|| lattice.at(cell));
                self.request_tile(&w.pool[id], &mut m.online, &m.media);
            }
        }
        w.hover = hover;
        Ok(())
    }

    fn request_tile(
        &self,
        item: &catalog::Album,
        online: &mut crate::online::Online,
        media: &crate::media::Media,
    ) -> usize {
        if let Some(s) = &item.online {
            self.p.queue_remote(online, &s.cover)
        } else {
            let key = item.local.expect("本地唱片必须保留曲目编号");
            if let Some(t) = media.tracks.get(key) {
                self.p.queue_path(key, &t.path);
            }
            key
        }
    }
    fn draw_album(&self, r: Rect, key: usize, scale: f32, pal: SearchHubPalette) -> Result<()> {
        let bitmap = self.p.albums.bitmap(key, false);
        let (mut width, mut height) = (TILE * scale, TILE * scale);
        if let Some(image) = bitmap {
            let size = unsafe { image.GetSize() };
            let fit = width / size.width.min(size.height).max(1.);
            width = size.width * fit;
            height = size.height * fit;
        }
        // 相邻封套共享像素边界，放大仅发生在磁贴内，旁边的唱片位置不变。
        self.p.clip(r);
        if bitmap.is_some() || self.p.local_theme.is_none() {
            self.p.image(
                key,
                rect(
                    r.left + (TILE - width) * 0.5,
                    r.top + (TILE - height) * 0.5,
                    width,
                    height,
                ),
                0.,
                false,
                1.,
            )?;
        } else {
            // 封面未就绪前以明暗同步的中性哑光底板占位，避免整墙音符图标闪动。
            self.p.fill(r, 0., pal.tile_matte, 1.);
        }
        if scale <= 1.001 {
            self.p.edge(r, 0., pal.tile_seam.0, pal.tile_seam.1);
        }
        self.p.unclip();
        Ok(())
    }

    fn caption(&self, m: &mut Model) -> Result<()> {
        let alpha = m.mosaic.fade.v;
        let Some((id, title, artist)) = m.mosaic.caption.and_then(|id| {
            m.mosaic
                .pool
                .get(id)
                .map(|item| (id, item.title.clone(), item.artist.clone()))
        }) else {
            return Ok(());
        };
        if alpha <= 0. {
            return Ok(());
        }
        let width = self
            .p
            .measure_width(&title, 13., Bold)
            .max(self.p.measure_width(&artist, 11., Text))
            .clamp(48., 320.)
            + 30.;
        let x = 264.;
        let left = (self.w + 240. - 644.) * 0.5;
        let y = (self.h - if x + width + 8. > left { 136. } else { 78. }).max(110.);
        let r = rect(x, y, width, 54.);
        self.p.fill(r, 14., 0x101116, alpha * 220. / 255.);
        self.p.edge(r, 14., 0xffffff, alpha * 40. / 255.);
        let active = m.mosaic.hover.is_some();
        self.hover_marquee(
            m,
            0x5741_0001 ^ (id as u64),
            active,
            &title,
            rect(x + 14., y + 7., width - 28., 20.),
            13.,
            Bold,
            0xffffff,
            alpha * 252. / 255.,
        )?;
        self.p.text(
            &artist,
            rect(x + 14., y + 28., width - 28., 17.),
            11.,
            Text,
            0xffffff,
            alpha * 184. / 255.,
        )
    }
}
