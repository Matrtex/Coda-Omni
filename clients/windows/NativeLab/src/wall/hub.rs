// 搜索工作区明暗主题色板、响应式胶囊布局、焦点边框与热搜横向羽化条。
use super::Mosaic;
use crate::{
    model::{Action, Model, Page},
    pages::badges::estimate_text_width,
    paint::{inside, rect, rgba, Font::*, Paint, Rect},
    shell::{Cmd, Edit},
    widgets::response,
};
use std::mem::ManuallyDrop;
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchHubPalette {
    pub fade_rgb: u32,
    pub input_bg: (u32, f32),
    pub input_edge: Option<(u32, f32)>,
    pub focus_ring: (u32, f32),
    pub focus_thickness: f32,
    pub scope_bg: (u32, f32),
    pub scope_edge: (u32, f32),
    pub scope_selected: (u32, f32),
    pub tile_matte: u32,
    pub tile_seam: (u32, f32),
    pub chip_bg: (u32, f32),
    pub chip_edge: (u32, f32),
    pub text_primary: (u32, f32),
    pub text_secondary: (u32, f32),
    pub text_tertiary: (u32, f32),
}

impl SearchHubPalette {
    /// 与正式端 CodaTheme.xaml / CodaThemeLight.xaml 的 SearchHub* 资源逐项对齐。
    pub const fn for_theme(light: bool) -> Self {
        if light {
            Self {
                fade_rgb: 0xfafafb,
                input_bg: (0xffffff, 232. / 255.),
                input_edge: None,
                focus_ring: (0x0a84ff, 216. / 255.),
                focus_thickness: 1.65,
                scope_bg: (0xeef0f5, 220. / 255.),
                scope_edge: (0x000000, 10. / 255.),
                scope_selected: (0xffffff, 1.),
                tile_matte: 0xefeff2,
                tile_seam: (0x000000, 14. / 255.),
                chip_bg: (0xffffff, 246. / 255.),
                chip_edge: (0x000000, 14. / 255.),
                text_primary: (0x141518, 242. / 255.),
                text_secondary: (0x1a1b1f, 158. / 255.),
                text_tertiary: (0x1a1b1f, 102. / 255.),
            }
        } else {
            Self {
                fade_rgb: 0x0b0b0d,
                input_bg: (0x121318, 216. / 255.),
                input_edge: Some((0xffffff, 24. / 255.)),
                focus_ring: (0x2f7cf6, 204. / 255.),
                focus_thickness: 1.65,
                scope_bg: (0x121318, 204. / 255.),
                scope_edge: (0xffffff, 20. / 255.),
                scope_selected: (0xffffff, 46. / 255.),
                tile_matte: 0x1a1b20,
                tile_seam: (0xffffff, 20. / 255.),
                chip_bg: (0x1c1e24, 224. / 255.),
                chip_edge: (0xffffff, 36. / 255.),
                text_primary: (0xffffff, 247. / 255.),
                text_secondary: (0xffffff, 158. / 255.),
                text_tertiary: (0xffffff, 92. / 255.),
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeFade {
    None,
    Right,
    Both,
    Left,
}

/// 仅当搜索框获焦、输入为空、处于全声源浏览态且存在热搜词时才展开热搜条（PR #40）。
pub fn should_show_hot_words(
    focused: bool,
    input_empty: bool,
    library_only: bool,
    showing_results: bool,
    hot_word_count: usize,
) -> bool {
    focused && input_empty && !library_only && !showing_results && hot_word_count > 0
}

/// 按横向滚动位置选择热搜条边缘羽化方向（PR #37）。
pub fn hot_edge_fade(offset: f32, max_offset: f32) -> EdgeFade {
    if max_offset <= 1. {
        return EdgeFade::None;
    }
    match (offset > 1.5, offset < max_offset - 1.5) {
        (false, true) => EdgeFade::Right,
        (true, true) => EdgeFade::Both,
        (true, false) => EdgeFade::Left,
        _ => EdgeFade::None,
    }
}

/// 计算搜索工作区胶囊外框，供界面渲染与原生输入框定位共享。
pub fn search_pill_rect(scene_w: f32) -> Rect {
    let area = (scene_w - 240.).max(320.);
    let inner = (area - 72.).max(320.);
    let (x, w) = if inner >= 840. {
        let width = (inner - 420.).clamp(380., 520.);
        (240. + (area - width) * 0.5, width)
    } else {
        (276., (inner - 210.).clamp(260., 420.))
    };
    rect(x, 40., w, 40.)
}

/// 计算胶囊内部原生文本输入框的精确客户区坐标，供平台层直接对齐挂接。
pub fn search_input_rect(scene_w: f32) -> Rect {
    let pill = search_pill_rect(scene_w);
    rect(
        pill.left + 40.,
        pill.top + 4.,
        (pill.right - pill.left - 76.).max(120.),
        32.,
    )
}

/// 搜索胶囊右侧清空按钮（24×24 圆钮，右边距 8px）。
pub fn clear_button_rect(pill: Rect) -> Rect {
    rect(pill.right - 32., pill.top + 8., 24., 24.)
}

/// 右上角「全部声源 / 你的资料库」分段切换条位置，窄窗自动下移避免碰撞。
pub fn scope_rect(scene_w: f32, pill: Rect) -> Rect {
    let scope_width = 170.;
    let x = (scene_w - 36. - scope_width).max(276.);
    let y = if x < pill.right + 8. { 88. } else { 43. };
    rect(x, y, scope_width, 34.)
}

/// 专辑墙右下角「换一批」胶囊位置，窄屏自动避让底部居中播放胶囊。
pub fn shuffle_rect(scene_w: f32, scene_h: f32) -> Rect {
    let area = scene_w - 240.;
    rect(
        scene_w - 110.,
        scene_h - if area < 886. { 121. } else { 59. },
        88.,
        33.,
    )
}

impl Mosaic {
    pub fn set_draft_empty(&mut self, empty: Option<bool>) {
        self.draft_empty = empty;
    }

    pub fn is_input_empty(&self, query: &str) -> bool {
        self.draft_empty.unwrap_or_else(|| query.trim().is_empty())
    }

    pub fn hot_word_at(&self, x: f32, y: f32) -> Option<usize> {
        let strip = self.hot_strip?;
        if !inside(strip, x, y) {
            return None;
        }
        self.hot_rects
            .iter()
            .find(|(_, r)| inside(*r, x, y))
            .map(|(i, _)| *i)
    }

    pub fn hot_strip_contains(&self, x: f32, y: f32) -> bool {
        self.hot_strip.is_some_and(|r| inside(r, x, y))
    }

    pub fn clear_button_hit(&self, x: f32, y: f32) -> bool {
        self.clear_rect.is_some_and(|r| inside(r, x, y))
    }

    pub fn scroll_hot_words(&mut self, delta_px: f32) {
        if self.hot_max <= 1. {
            self.hot_offset = 0.;
            return;
        }
        self.hot_offset = (self.hot_offset + delta_px).clamp(0., self.hot_max);
    }
}

impl Model {
    /// 清空搜索关键词与结果并回归专辑墙浏览态，避免空搜索倾倒全部本地曲库。
    pub fn clear_search_hub(&mut self) {
        self.shell.fetch = None;
        self.shell.saved_search = None;
        self.shell.query.clear();
        self.shell.local_search = None;
        self.shell.selection.clear();
        self.shell.carousels = Default::default();
        self.mosaic.draft_empty = None;
        self.mosaic.hot_offset = 0.;
        self.mosaic.suggest.clear();
        self.online.search("");
        if self.page != Page::Wall {
            self.navigate(Page::Wall);
        }
    }

    /// 选中第 index 个热搜词并发起搜索，供热搜胶囊点击或原生输入框联动调用。
    pub fn apply_hot_word(&mut self, index: usize) -> bool {
        let Some(word) = self.online.hot_words.get(index).cloned() else {
            return false;
        };
        if word.trim().is_empty() {
            return false;
        }
        self.mosaic.draft_empty = None;
        self.submit(Edit::Search, &word);
        true
    }
}

/// 与原生 EDIT 叠放时使用不透明底色，避免在文字区四周露出矩形接缝。
pub(crate) fn draw_input_pill(
    p: &Paint,
    r: Rect,
    pal: &SearchHubPalette,
    focus: f32,
    opaque: bool,
) -> Result<()> {
    let alpha = if opaque { 1. } else { pal.input_bg.1 + (1. - pal.input_bg.1) * focus };
    p.fill(r, 20., pal.input_bg.0, alpha);
    if let Some((col, a)) = pal.input_edge.filter(|_| focus < 1.) {
        draw_stroke_rounded(p, r, 20., col, a * (1. - focus), 0.9)?;
    }
    if focus > 0. {
        draw_stroke_rounded(p, r, 20., pal.focus_ring.0, pal.focus_ring.1 * focus, pal.focus_thickness)?;
    }
    Ok(())
}

pub(super) fn draw_stroke_rounded(
    p: &Paint,
    r: Rect,
    radius: f32,
    col: u32,
    alpha: f32,
    thickness: f32,
) -> Result<()> {
    unsafe {
        let brush = p.dc.CreateSolidColorBrush(&rgba(col, alpha), None)?;
        p.dc.DrawGeometry(&p.squircle(r, radius)?, &brush, thickness, None);
    }
    Ok(())
}

pub(crate) fn push_horizontal_fade(p: &Paint, bounds: Rect, mode: EdgeFade) -> Result<bool> {
    if mode == EdgeFade::None {
        return Ok(false);
    }
    let stop = |position, a: u8| D2D1_GRADIENT_STOP {
        position,
        color: rgba(0, a as f32 / 255.),
    };
    let mut stops = Vec::with_capacity(4);
    if matches!(mode, EdgeFade::Left | EdgeFade::Both) {
        stops.push(stop(0., 0));
        stops.push(stop(0.055, 255));
    } else {
        stops.push(stop(0., 255));
    }
    if matches!(mode, EdgeFade::Right | EdgeFade::Both) {
        stops.push(stop(0.925, 255));
        stops.push(stop(1., 0));
    } else {
        stops.push(stop(1., 255));
    }
    unsafe {
        let rt: &ID2D1RenderTarget = &p.dc;
        let coll =
            rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = p.dc.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: bounds.left,
                    Y: bounds.top,
                },
                endPoint: Vector2 {
                    X: bounds.right,
                    Y: bounds.top,
                },
            },
            None,
            &coll,
        )?;
        let mut layer = D2D1_LAYER_PARAMETERS1 {
            contentBounds: bounds,
            opacity: 1.,
            opacityBrush: ManuallyDrop::new(Some(brush.cast()?)),
            maskTransform: Matrix3x2::identity(),
            ..Default::default()
        };
        p.dc.PushLayer(&layer, None);
        ManuallyDrop::drop(&mut layer.opacityBrush);
    }
    Ok(true)
}

impl crate::view::Scene {
    /// 绘制顶层悬浮搜索栏、焦点环、清空按钮、作用域切换与聚焦空态热搜条。
    pub(crate) fn search_controls(&mut self, m: &mut Model, showing_results: bool) -> Result<()> {
        let area = self.w - 240.;
        let pal = SearchHubPalette::for_theme(m.light);
        let fade_top_y = if showing_results { 0. } else { super::TOP_DRAG_H };
        self.p
            .fade_top(rect(240., fade_top_y, area, 142. - fade_top_y), m.light, true)?;
        if showing_results {
            // 阻止结果态顶部雾幕背后的滚动行穿透响应点击。
            m.register(rect(240., 0., area, 92.), Action::Do(Cmd::Block));
        }

        let box_rect = search_pill_rect(self.w);
        let focused = m.shell.edit == Some(Edit::Search);
        let input_empty = m.mosaic.is_input_empty(&m.shell.query);
        let show_clear = if focused {
            !input_empty
        } else {
            showing_results || !m.shell.query.trim().is_empty()
        };
        let clear_rect = clear_button_rect(box_rect);
        m.mosaic.clear_rect = show_clear.then_some(clear_rect);

        let focus = m.mosaic.reveal.focus;
        draw_input_pill(&self.p, box_rect, &pal, focus, false)?;
        self.p.text(
            "\u{e721}",
            rect(box_rect.left, box_rect.top, 40., 40.),
            14.5,
            Icon,
            pal.text_tertiary.0,
            pal.text_tertiary.1,
        )?;
        let text_w = (box_rect.right - box_rect.left - if show_clear { 76. } else { 54. }).max(60.);
        let (display, ink_col, ink_a) = if !input_empty {
            (
                m.shell.query.as_str(),
                pal.text_primary.0,
                pal.text_primary.1,
            )
        } else {
            (
                "搜索歌曲、歌手、专辑、歌单…",
                pal.text_tertiary.0,
                pal.text_tertiary.1,
            )
        };
        self.p.text(
            if focused && !input_empty { "" } else { display },
            rect(box_rect.left + 40., box_rect.top, text_w, 40.),
            13.5,
            Text,
            ink_col,
            ink_a,
        )?;
        m.register(box_rect, Action::Do(Cmd::Input(Edit::Search)));
        if show_clear {
            let hovered = inside(clear_rect, m.cursor.0, m.cursor.1);
            if hovered {
                self.p.fill(
                    clear_rect,
                    12.,
                    pal.text_primary.0,
                    if m.light { 0.08 } else { 0.14 },
                );
            }
            self.p.text(
                "\u{e711}",
                clear_rect,
                10.,
                Icon,
                pal.text_secondary.0,
                pal.text_secondary.1,
            )?;
            m.register(clear_rect, Action::Do(Cmd::Go(Page::Wall)));
        }

        let scope = scope_rect(self.w, box_rect);
        self.p.fill(scope, 17., pal.scope_bg.0, pal.scope_bg.1);
        self.p.edge(scope, 17., pal.scope_edge.0, pal.scope_edge.1);
        for (local, caption) in [(false, "全部声源"), (true, "你的资料库")] {
            let part = rect(
                scope.left + 3. + if local { 82. } else { 0. },
                scope.top + 3.,
                82.,
                28.,
            );
            let action = Action::LibraryScope(local);
            let active = m.mosaic.library_only == local;
            let hit = part;
            let (part, h, d) = m.effect(crate::interactions::Kind::Button, action, hit);
            let (bg_col, bg_a) = if active {
                pal.scope_selected
            } else {
                (pal.text_primary.0, 0.08 * h + 0.12 * d)
            };
            if bg_a > 0. {
                self.p.fill(part, 14., bg_col, bg_a);
            }
            let (fg_col, fg_a) = if active {
                pal.text_primary
            } else {
                pal.text_secondary
            };
            self.p.text(caption, part, 12., Center, fg_col, fg_a)?;
            m.register(hit, action);
        }

        if !showing_results && m.mosaic.count > 0 {
            let shuffle = shuffle_rect(self.w, self.h);
            self.gpu.surface(
                shuffle,
                16.5,
                m.light,
                1.,
                crate::glass::Variant::Standalone,
                response(m, shuffle, Action::Wall),
            )?;
            let (fg, fa) = crate::glass::ink(m.light, false);
            self.p.text(
                "\u{e72c}",
                rect(shuffle.left + 11., shuffle.top, 14., 33.),
                11.5,
                Icon,
                fg,
                fa,
            )?;
            self.p.text(
                "换一批",
                rect(
                    shuffle.left + 26.,
                    shuffle.top,
                    shuffle.right - shuffle.left - 32.,
                    33.,
                ),
                11.5,
                Center,
                fg,
                fa,
            )?;
            m.register(shuffle, Action::Wall);
        }

        // 下拉与热搜条共用输入框下方的空间，同一帧只绘制并注册其中一层。
        if let Some(panel) = m.layout_search_suggestions(box_rect) {
            self.draw_search_suggestions(m, panel)
        } else {
            self.draw_hot_words(
                m,
                box_rect,
                scope,
                pal,
                focused && !m.mosaic.search_blurred,
                input_empty,
                showing_results,
            )
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_hot_words(
        &self,
        m: &mut Model,
        box_rect: Rect,
        scope: Rect,
        pal: SearchHubPalette,
        focused: bool,
        input_empty: bool,
        showing_results: bool,
    ) -> Result<()> {
        let visible = should_show_hot_words(
            focused,
            input_empty,
            m.mosaic.library_only,
            showing_results,
            m.online.hot_words.len(),
        );
        let opacity = m.mosaic.reveal.words;
        if !visible {
            m.mosaic.cancel_hot();
        }
        if opacity <= 0. || showing_results || m.online.hot_words.is_empty() {
            m.mosaic.hot_max = 0.;
            return Ok(());
        }
        let strip_y = box_rect.bottom.max(scope.bottom) + 12.;
        let strip = rect(276., strip_y, (self.w - 276. - 36.).max(160.), 28.);
        let mut total_w = 0f32;
        let widths: Vec<f32> = m
            .online
            .hot_words
            .iter()
            .map(|word| (estimate_text_width(word, 11.5) + 24.).clamp(48., 220.))
            .collect();
        for (i, w) in widths.iter().enumerate() {
            total_w += *w + if i + 1 < widths.len() { 8. } else { 22. };
        }
        let max_offset = (total_w - (strip.right - strip.left)).max(0.);
        m.mosaic.hot_max = max_offset;
        m.mosaic.hot_offset = m.mosaic.hot_offset.clamp(0., max_offset);
        m.mosaic.hot_strip = visible.then_some(strip);

        let fade_mode = hot_edge_fade(m.mosaic.hot_offset, max_offset);
        self.p.clip(strip);
        if opacity < 1. {
            self.p.layer(strip, 0., opacity)?;
        }
        let layered = push_horizontal_fade(&self.p, strip, fade_mode)?;
        let mut x = strip.left - m.mosaic.hot_offset;
        let words = m.online.hot_words.clone();
        for (i, word) in words.iter().enumerate() {
            let w = widths[i];
            let chip = rect(x, strip.top, w, 26.);
            x += w + 8.;
            if chip.right < strip.left || chip.left > strip.right {
                continue;
            }
            let action = Action::Do(Cmd::HotWord(i));
            let down = m.mosaic.word_down(i);
            if visible {
                m.mosaic.hot_rects.push((i, chip));
                let mut hit = chip;
                hit.left = hit.left.max(strip.left);
                hit.right = hit.right.min(strip.right);
                m.register(hit, action);
            }
            let (chip, hover, _) = m.effect(crate::interactions::Kind::Button, action, chip);
            let chip = if down {
                crate::interactions::scaled(chip, 0.94, 0.)
            } else {
                chip
            };
            self.p.fill(
                chip,
                13.,
                pal.chip_bg.0,
                pal.chip_bg.1 + (1. - pal.chip_bg.1) * hover.min(1.),
            );
            self.p.edge(chip, 13., pal.chip_edge.0, pal.chip_edge.1);
            self.p.text(
                word,
                chip,
                11.5,
                Center,
                pal.text_primary.0,
                pal.text_primary.1,
            )?;
        }
        if layered {
            self.p.pop();
        }
        if opacity < 1. {
            self.p.pop();
        }
        self.p.unclip();
        Ok(())
    }
}
