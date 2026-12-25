// 搜索页的无限唱片墙、悬停信息、按需取图和独立声源范围控制。
mod catalog;
pub(crate) use catalog::valid_album;
mod layout;
mod motion;
#[cfg(test)]
mod tests;

use crate::{
    glass::{self, Variant},
    model::{Action, Model, Page},
    paint::{inside, rect, rgba, Font::*, Paint, Rect},
    shell::{Cmd, Edit, Tween},
    view::{ink, Scene},
    widgets::response,
};
use layout::{Cell, Lattice, TILE};
use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
};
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
            let loading = m.media.importing || (!m.mosaic.library_only && m.shell.busy);
            let mid = self.h * 0.50 - 56.;
            self.p.text(
                if loading {
                    "正在加载专辑墙…"
                } else {
                    "输入歌曲、歌手或专辑名开始检索"
                },
                rect(area.left, mid, self.w - 240., 32.),
                17.,
                Center,
                ink(m),
                0.9,
            )?;
            if !loading {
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
        self.search_controls(m)
    }

    fn tiles(&self, m: &mut Model, area: Rect) -> Result<()> {
        let (dx, dy) = (m.wall.0 - 36., m.wall.1 + 108.);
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
                let item = &w.pool[id];
                let image = if let Some(s) = &item.online {
                    let mut hash = DefaultHasher::new();
                    s.cover.hash(&mut hash);
                    let key = hash.finish() as usize | (1usize << (usize::BITS - 1));
                    if let Some(path) = m.online.cover(&s.cover) {
                        self.p.queue_path(key, &path);
                    }
                    key
                } else {
                    let key = item.local.unwrap();
                    if let Some(t) = m.media.tracks.get(key) {
                        self.p.queue_path(key, &t.path);
                    }
                    key
                };
                let scale = 1. + w.scales.get(&cell).map_or(0., |t| t.v * 0.045);
                self.draw_album(r, image, scale)?;
                m.hotspots.push((hit, Action::WallAlbum(id)));
                w.discover(row, column);
            }
        }
        w.hover = hover;
        Ok(())
    }

    fn draw_album(&self, r: Rect, key: usize, scale: f32) -> Result<()> {
        let (mut width, mut height) = (TILE * scale, TILE * scale);
        if let Some(image) = self.p.albums.bitmap(key, false) {
            let size = unsafe { image.GetSize() };
            let fit = width / size.width.min(size.height).max(1.);
            width = size.width * fit;
            height = size.height * fit;
        }
        // 相邻封套共享像素边界，放大仅发生在磁贴内，旁边的唱片位置不变。
        self.p.clip(r);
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
        if scale <= 1.001 {
            self.p.edge(r, 0., 0xffffff, 20. / 255.);
        }
        self.p.unclip();
        Ok(())
    }

    fn caption(&self, m: &Model) -> Result<()> {
        let alpha = m.mosaic.fade.v;
        let Some(item) = m.mosaic.caption.and_then(|id| m.mosaic.pool.get(id)) else {
            return Ok(());
        };
        if alpha <= 0. {
            return Ok(());
        }
        let estimate = |s: &str, size: f32| {
            s.chars()
                .map(|c| if c.is_ascii() { 0.62 } else { 1. })
                .sum::<f32>()
                * size
        };
        let width = estimate(&item.title, 13.5)
            .max(estimate(&item.artist, 11.5))
            .clamp(48., 320.)
            + 30.;
        let x = 264.;
        let left = (self.w + 240. - 644.) * 0.5;
        let y = (self.h - if x + width + 8. > left { 136. } else { 78. }).max(110.);
        let r = rect(x, y, width, 54.);
        self.p.fill(r, 14., 0x101116, alpha * 220. / 255.);
        self.p.edge(r, 14., 0xffffff, alpha * 40. / 255.);
        self.p.text(
            &item.title,
            rect(x + 14., y + 7., width - 28., 20.),
            13.,
            Bold,
            0xffffff,
            alpha * 252. / 255.,
        )?;
        self.p.text(
            &item.artist,
            rect(x + 14., y + 28., width - 28., 17.),
            11.,
            Text,
            0xffffff,
            alpha * 184. / 255.,
        )
    }

    fn search_controls(&mut self, m: &mut Model) -> Result<()> {
        let area = self.w - 240.;
        let scope_width = 170.;
        self.p.fade_top(rect(240., 0., area, 142.), m.light, true)?;
        let inner = (area - 72.).max(320.);
        let (x, w) = if inner >= 840. {
            let width = (inner - 420.).clamp(380., 520.);
            (240. + (area - width) * 0.5, width)
        } else {
            (276., (inner - 210.).clamp(260., 420.))
        };
        let box_rect = rect(x, 40., w, 40.);
        let input = Action::Do(Cmd::Input(Edit::Search));
        let (col, a) = glass::ink(m.light, false);
        // SearchHub 使用主题输入画刷和分段选择底色，独立浮钮才走玻璃材质。
        self.p.fill(
            box_rect,
            20.,
            if m.light { 0xffffff } else { 0x121318 },
            if m.light { 232. / 255. } else { 216. / 255. },
        );
        if !m.light {
            self.p.edge(box_rect, 20., 0xffffff, 24. / 255.);
        }
        self.p.text(
            "\u{e721}",
            rect(box_rect.left, box_rect.top, 40., 40.),
            14.5,
            Icon,
            col,
            a * 0.72,
        )?;
        self.p.text(
            "搜索歌曲、歌手或专辑",
            rect(box_rect.left + 40., box_rect.top, w - 54., 40.),
            13.5,
            Text,
            col,
            a * 0.68,
        )?;
        m.register(box_rect, input);
        let x = self.w - 36. - scope_width;
        let y = if x < box_rect.right + 8. { 88. } else { 43. };
        let scope = rect(x, y, scope_width, 34.);
        self.p.fill(
            scope,
            17.,
            if m.light { 0xeef0f5 } else { 0x121318 },
            if m.light { 220. / 255. } else { 204. / 255. },
        );
        self.p.edge(scope, 17., col, 0.08);
        for (local, caption) in [(false, "全部声源"), (true, "你的资料库")] {
            let part = rect(x + 3. + if local { 82. } else { 0. }, y + 3., 82., 28.);
            let action = Action::LibraryScope(local);
            let active = m.mosaic.library_only == local;
            self.p.fill(
                part,
                14.,
                0xffffff,
                if active {
                    if m.light {
                        1.
                    } else {
                        46. / 255.
                    }
                } else {
                    0.08 * response(m, part, action)
                },
            );
            self.p.text(
                caption,
                part,
                12.,
                Center,
                col,
                a * if active { 1. } else { 0.74 },
            )?;
            m.register(part, action);
        }
        if m.mosaic.count > 0 {
            let shuffle = rect(
                self.w - 107.,
                self.h - if area < 886. { 121. } else { 59. },
                85.,
                33.,
            );
            self.gpu.surface(
                shuffle,
                16.5,
                m.light,
                1.,
                Variant::Standalone,
                response(m, shuffle, Action::Wall),
            )?;
            self.p.text("↻ 换一批", shuffle, 11.5, Center, col, a)?;
            m.register(shuffle, Action::Wall);
        }
        Ok(())
    }
}
