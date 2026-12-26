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

/// 专辑墙顶部专属窗口拖动条高度（与 window_rect::CAPTION_HEIGHT 保持一致，杜绝唱片磁贴透出）。
pub(crate) const TOP_DRAG_H: f32 = 36.0;

/// 判断搜索专辑墙上的指针是否位于任何前景控件/浮层之上（命中则禁止向底层唱片墙透传悬停态）。
pub(crate) fn wall_hover_occluded(m: &Model, scene_w: f32, scene_h: f32, pt: (f32, f32)) -> bool {
    let (x, y) = pt;
    if x < 240. || y < TOP_DRAG_H {
        return true;
    }
    if m.stage.open || m.shell.panel.is_some() || m.wave.is_some() {
        return true;
    }
    if m.shell.area.is_some_and(|r| inside(r, x, y)) {
        return true;
    }
    let pill = hub::search_pill_rect(scene_w);
    if inside(pill, x, y) {
        return true;
    }
    let scope = hub::scope_rect(scene_w, pill);
    if inside(scope, x, y) {
        return true;
    }
    if m.mosaic.hot_strip_contains(x, y) || m.mosaic.suggest.contains(x, y) {
        return true;
    }
    if m.mosaic.count > 0 && inside(hub::shuffle_rect(scene_w, scene_h), x, y) {
        return true;
    }
    let bar = m
        .shell
        .bar
        .unwrap_or_else(|| crate::widgets::bar_rect(scene_w, scene_h));
    if inside(bar, x, y) {
        return true;
    }
    false
}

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
    caption_cell: Option<Cell>,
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
        self.caption_cell = None;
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
        if self.hover.is_none() && self.fade.v <= 0.001 {
            self.caption_cell = None;
            self.caption = None;
        }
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
        let pal = SearchHubPalette::for_theme(m.light);
        let full_area = rect(240., 0., self.w - 240., self.h);
        let grid_area = rect(240., TOP_DRAG_H, self.w - 240., (self.h - TOP_DRAG_H).max(0.));
        if m.mosaic.count > 0 {
            m.register(grid_area, Action::Pan);
            self.p.clip(grid_area);
            self.tiles(m, grid_area)?;
            self.p.unclip();
        } else {
            let loading = m.media.importing || (!m.mosaic.library_only && m.online.loading_wall());
            if loading {
                self.p.loading_full(m, grid_area, "正在加载专辑墙…", "")?;
            } else if m.mosaic.library_only {
                self.draw_library_wall_empty(m, grid_area)?;
            } else {
                let mid = self.h * 0.50 - 56.;
                self.p.text(
                    "输入歌曲、歌手或专辑名开始检索",
                    rect(full_area.left, mid, self.w - 240., 32.),
                    17.,
                    Center,
                    ink(m),
                    0.9,
                )?;
                self.p.text(
                    "支持跨平台聚合搜索与本地资料库即时检索",
                    rect(full_area.left, mid + 36., self.w - 240., 24.),
                    12.5,
                    Center,
                    ink(m),
                    0.57,
                )?;
            }
        }
        // 顶部专属不透明窗口拖动条（0..36 DIP）：彻底隔离唱片磁贴，右上角窗口三键将绘制于其上。
        self.p
            .fill(rect(240., 0., self.w - 240., TOP_DRAG_H), 0., pal.fade_rgb, 1.);
        self.p.fill(
            rect(240., TOP_DRAG_H - 0.8, self.w - 240., 0.8),
            0.,
            ink(m),
            if m.light { 0.04 } else { 0.06 },
        );
        m.request_albums();
        self.search_controls(m, false)
    }

    fn draw_library_wall_empty(&mut self, m: &mut Model, area: Rect) -> Result<()> {
        let c = ink(m);
        let w = area.right - area.left;
        let cx = area.left + w * 0.5;
        let mid = (area.top + area.bottom) * 0.48 - 44.;
        self.p.text(
            "你的资料库还没有曲目或歌单",
            rect(area.left + 24., mid, (w - 48.).max(160.), 30.),
            17.5,
            CenterBold,
            c,
            0.92,
        )?;
        self.p.text(
            "导入本地音乐或登录音乐平台后，收藏、最近播放与云歌单会显示在这里",
            rect(area.left + 24., mid + 34., (w - 48.).max(160.), 22.),
            12.5,
            Center,
            c,
            0.56,
        )?;
        let by = mid + 72.;
        crate::widgets::primary(
            &self.p,
            m,
            rect(cx - 122., by, 116., 34.),
            "导入本地音乐",
            crate::shell::Cmd::Files,
        )?;
        self.material_button(
            m,
            rect(cx + 6., by, 116., 34.),
            "去登录同步",
            crate::shell::Cmd::Go(crate::model::Page::Sources),
            crate::glass::Variant::Standalone,
        )?;
        Ok(())
    }

    fn tiles(&self, m: &mut Model, area: Rect) -> Result<()> {
        let (dx, dy) = (m.wall.0 - 36., m.wall.1 + 108.);
        let pal = SearchHubPalette::for_theme(m.light);
        let occluded = wall_hover_occluded(m, self.w, self.h, m.cursor);
        let w = &mut m.mosaic;
        let first_row = ((area.top - dy) / TILE).floor() as i32;
        let last_row = ((self.h - dy) / TILE).floor() as i32;
        let vis_cols = ((area.right - area.left) / TILE).ceil().max(1.) as usize + 2;
        let vis_rows = ((area.bottom - area.top) / TILE).ceil().max(1.) as usize + 1;
        let vis_cells = vis_cols.saturating_mul(vis_rows);
        if w.count < vis_cells && w.pool.len() > w.count {
            w.count = w.pool.len().min(vis_cells.max(w.count));
        }
        let lattice = Lattice::new_for_viewport(w.seed, w.count, vis_cols, vis_rows);
        if w.assigned.len() > 600 {
            w.assigned.retain(|&(r, c), _| {
                let x = dx + layout::offset(r, w.seed) + c as f32 * TILE;
                r >= first_row - 2
                    && r <= last_row + 2
                    && x >= -TILE * 3.
                    && x <= self.w + TILE * 2.
            });
        }
        let allow_hover = w.glide.hovering && !occluded;
        let mut hover = None;
        let mut caption_draw: Option<(Rect, usize, bool)> = None;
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
                    top: r.top.max(area.top),
                    bottom: r.bottom.min(area.bottom),
                };
                if hit.left >= hit.right || hit.top >= hit.bottom {
                    continue;
                }
                let id = *w.assigned.entry(cell).or_insert_with(|| lattice.at(cell));
                let is_hovered = allow_hover && inside(hit, m.cursor.0, m.cursor.1);
                if is_hovered {
                    hover = Some(cell);
                    w.caption_cell = Some(cell);
                    w.caption = Some(id);
                    w.scales.entry(cell).or_default();
                }
                let image = self.request_tile(&w.pool[id], &mut m.online, &m.media);
                let scale = 1. + w.scales.get(&cell).map_or(0., |t| t.v * 0.045);
                self.draw_album(r, image, scale, pal)?;
                if w.caption_cell == Some(cell) && w.fade.v > 0.001 {
                    caption_draw = Some((r, id, is_hovered));
                }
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
        if let Some((r, id, active)) = caption_draw {
            self.draw_tile_caption(m, r, id, active)?;
        }
        Ok(())
    }

    fn request_tile(
        &self,
        item: &catalog::Album,
        online: &mut crate::online::Online,
        media: &crate::media::Media,
    ) -> usize {
        if let Some(s) = &item.online {
            self.p
                .queue_remote_sized(online, &s.cover, crate::online::CoverSize::Card300)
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

    /// 在悬停磁贴底部就地叠加暗色渐变遮罩与专辑信息，超宽文字停顿后就地平滑滚动，绝不跳出磁贴上方。
    fn draw_tile_caption(&self, m: &mut Model, r: Rect, id: usize, active: bool) -> Result<()> {
        let alpha = m.mosaic.fade.v;
        let Some((title, artist)) = m
            .mosaic
            .pool
            .get(id)
            .map(|item| (item.title.clone(), item.artist.clone()))
        else {
            return Ok(());
        };
        if alpha <= 0.001 {
            return Ok(());
        }
        let scrim = rect(r.left, r.bottom - 68., TILE, 68.);
        self.p.clip(r);
        let stops_data = [
            (0.0, rgba(0x0a0b10, 0.0)),
            (0.38, rgba(0x0a0b10, alpha * 0.62)),
            (1.0, rgba(0x0a0b10, alpha * 0.90)),
        ]
        .map(|(position, color)| D2D1_GRADIENT_STOP { position, color });
        unsafe {
            let rt: &ID2D1RenderTarget = &self.p.dc;
            let stops = rt.CreateGradientStopCollection(
                &stops_data,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush = self.p.dc.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: Vector2 {
                        X: scrim.left,
                        Y: scrim.top,
                    },
                    endPoint: Vector2 {
                        X: scrim.left,
                        Y: scrim.bottom,
                    },
                },
                None,
                &stops,
            )?;
            self.p.dc.FillRectangle(&scrim, &brush);
        }
        let text_w = (TILE - 18.).max(1.);
        let title_r = rect(r.left + 9., r.bottom - 41., text_w, 19.);
        let artist_r = rect(r.left + 9., r.bottom - 22., text_w, 16.);
        let draw_res = self
            .hover_marquee(
                m,
                0x5741_0001 ^ (id as u64),
                active,
                &title,
                title_r,
                12.5,
                Bold,
                0xffffff,
                alpha * 0.98,
            )
            .and_then(|_| {
                self.hover_marquee(
                    m,
                    0x5741_0002 ^ (id as u64),
                    active,
                    &artist,
                    artist_r,
                    10.5,
                    Text,
                    0xffffff,
                    alpha * 0.78,
                )
            });
        self.p.unclip();
        draw_res
    }
}
