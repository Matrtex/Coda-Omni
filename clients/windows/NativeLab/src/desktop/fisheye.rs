// 左侧鱼眼桌面歌词状态同步器：缓存分词结果、驱动切行弹性弹簧与计算可见窗快照。

mod blur;
pub mod geometry;
mod label;
mod lexicon;
pub mod render;
mod sample;
pub mod segment;
pub mod timeline;

#[cfg(test)]
mod polish_tests;
#[cfg(test)]
mod row_count_tests;
#[cfg(test)]
mod tests;

use crate::{
    desktop::{
        layout::{
            locked_timer_interval_ms, monitor_work_and_dpi, next_progress, quantize_hover,
            quantize_progress, timer_interval_ms, UNLOCK_CMD,
        },
        render::Frame,
        Overlay,
    },
    media::VerbatimSpan,
    model::{LyricsState, Model},
    shell::DesktopLyricsStyle,
};
use geometry::{
    clamp_fisheye, clamp_fisheye_anchor, default_fisheye_anchor, immersive_left_dimensions,
    quantize_pop, quantize_scroll, resolve_fisheye_dimensions, Spring, ACTIVE_REST_SCALE,
    MAX_VISIBLE_HALF_ROWS, MIN_VISIBLE_HALF_ROWS,
};
use render::FisheyeCanvas;
use timeline::{active_segment_index, build_segments, refine_segments_by_width, Segment};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    core::{Error, Result},
    Win32::{
        Foundation::{POINT, RECT, SIZE},
        UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW,
        },
    },
};

/// 左侧鱼眼定时器节拍：切行滚动/弹性放大期间无论锁定与否均保持 16ms（~60fps），收敛后立刻回落静息节拍。
pub(super) fn fisheye_timer_interval_ms(
    spring_animating: bool,
    locked: bool,
    hover_moving: bool,
    dwell_active: bool,
    active_lyrics: bool,
    progress: f32,
    target: f32,
) -> u32 {
    if spring_animating {
        16
    } else if locked {
        locked_timer_interval_ms(hover_moving, dwell_active, active_lyrics, progress, target)
    } else {
        timer_interval_ms(hover_moving, active_lyrics, progress, target)
    }
}

pub(super) fn anchor_path(classic_file: Option<&Path>, style: DesktopLyricsStyle) -> Option<PathBuf> {
    let base = classic_file?;
    match style {
        DesktopLyricsStyle::Classic => Some(base.to_path_buf()),
        DesktopLyricsStyle::LeftFisheye => Some(base.with_file_name("desktop-fisheye.json")),
    }
}

pub(super) fn load_anchor(
    classic_file: Option<&Path>,
    style: DesktopLyricsStyle,
    saved_size: Option<(u16, u16)>,
) -> POINT {
    let saved = anchor_path(classic_file, style)
        .and_then(|p| fs::read(p).ok())
        .and_then(|v| serde_json::from_slice::<(i32, i32)>(&v).ok());
    let (primary_work, primary_dpi) = monitor_work_and_dpi(POINT::default());
    match style {
        DesktopLyricsStyle::Classic => {
            let safe = saved.map_or(
                POINT {
                    x: (primary_work.left + primary_work.right) / 2,
                    y: primary_work.bottom - 132 * primary_dpi as i32 / 96,
                },
                |(x, y)| POINT { x, y },
            );
            let (work, dpi) = monitor_work_and_dpi(safe);
            crate::desktop::layout::resolve_anchor(saved, work, dpi)
        }
        DesktopLyricsStyle::LeftFisheye => {
            let (_, _, init_size) = resolve_fisheye_dimensions(primary_work, primary_dpi, saved_size);
            let fallback = default_fisheye_anchor(primary_work, primary_dpi, init_size);
            let safe = saved.map_or(fallback, |(x, y)| POINT { x, y });
            let (work, dpi) = monitor_work_and_dpi(safe);
            let (_, _, size) = resolve_fisheye_dimensions(work, dpi, saved_size);
            clamp_fisheye_anchor(safe, size, work)
        }
    }
}

#[derive(Default)]
pub(super) struct FisheyeRuntime {
    pub(super) state: FisheyeState,
    pub(super) canvas: Option<FisheyeCanvas>,
    last_key: (u64, Option<usize>, i32, u16),
}

impl FisheyeRuntime {
    pub(super) fn reset(&mut self) {
        self.state.reset();
        self.canvas = None;
        self.last_key = (0, None, i32::MIN, u16::MAX);
    }
}

impl Overlay {
    pub(super) fn sync_style(&mut self, style: DesktopLyricsStyle, saved_size: Option<(u16, u16)>) {
        if self.style == style {
            return;
        }
        self.style = style;
        self.anchor = load_anchor(self.file.as_deref(), style, saved_size);
        self.canvas = None;
        self.fisheye.reset();
        self.contrast.reset_surface();
        self.redraw = true;
    }

    /// 左侧鱼眼一键「贴左全高自适应」：紧贴当前显示器最左侧边缘并占满完整工作区高度。
    pub(super) fn fit_fisheye_left_half(&mut self, m: &mut Model) {
        let (work, dpi) = monitor_work_and_dpi(self.anchor);
        let (_, _, size) = immersive_left_dimensions(work, dpi);
        let anchor = default_fisheye_anchor(work, dpi, size);
        self.anchor = clamp_fisheye_anchor(anchor, size, work);
        if let Some(file) = anchor_path(self.file.as_deref(), DesktopLyricsStyle::LeftFisheye) {
            if let Ok(bytes) = serde_json::to_vec(&(self.anchor.x, self.anchor.y)) {
                crate::async_save::save_atomic(file, bytes);
            }
        }
        m.shell.prefs.desktop_fisheye_size = None;
        m.save();
        m.shell.notice("左侧鱼眼已贴左占满屏幕高度");
        self.contrast.defer();
        self.redraw = true;
    }

    /// 驱动左侧鱼眼单帧同步、弹性弹簧推进、静息零重绘判定与分层窗提交。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_fisheye(
        &mut self,
        m: &Model,
        locked: bool,
        down: u8,
        hover_btn: u8,
        moved: bool,
        display_changed: bool,
        bounds: RECT,
        hover_moving: bool,
        over_unlock: bool,
    ) -> Result<()> {
        let (work, mon_dpi) = monitor_work_and_dpi(self.anchor);
        let dpi = mon_dpi.max(96);
        let saved_size = m.shell.prefs.desktop_fisheye_size;
        let font_scale = m.shell.prefs.desktop_font_scale;
        if display_changed {
            self.redraw = true;
            let cur_size = SIZE {
                cx: (bounds.right - bounds.left).max(1),
                cy: (bounds.bottom - bounds.top).max(1),
            };
            self.anchor = clamp_fisheye_anchor(self.anchor, cur_size, work);
        }
        let mut reset = self.fisheye.canvas.as_ref().is_none_or(|c| c.dpi != dpi);
        let needs_show = reset || display_changed;
        if reset {
            if self.fisheye.canvas.is_some() {
                self.contrast.defer();
            }
            self.fisheye.canvas =
                Some(FisheyeCanvas::new_configured(dpi, work, saved_size, font_scale)?);
        } else if let Some(canvas) = self.fisheye.canvas.as_mut() {
            if canvas.reconfigure(dpi, work, saved_size, font_scale)? {
                self.contrast.defer();
                reset = true;
            }
        }
        let (snap, canvas_size, target) = {
            let canvas = self.fisheye.canvas.as_mut().ok_or_else(Error::empty)?;
            let max_fit_w = (canvas.metrics.max_text_width - 2.0).max(1.0);
            let max_units = canvas.metrics.max_display_units;
            let visible_half = canvas.metrics.visible_half_rows;
            let snap = self.fisheye.state.sync_measured(
                m,
                Instant::now(),
                max_units,
                max_fit_w,
                visible_half,
                |s| canvas.measure_min_font_width(s),
            );
            let target = match (snap.active_index, snap.active_span) {
                (Some(idx), Some(span)) => {
                    canvas.pixel_progress_for_span(snap.revision, idx, &snap.active_text, span)?
                }
                _ => snap.active_progress,
            };
            (snap, canvas.size, target)
        };
        let progress = next_progress(
            self.frame.progress,
            target,
            self.clock.elapsed().as_secs_f32(),
            snap.line_changed,
            m.playing(),
        );
        let active_lyrics = m.playing() && !m.lines().is_empty();
        let animating = hover_moving || snap.animating;
        let base_interval = fisheye_timer_interval_ms(
            snap.animating,
            locked,
            hover_moving,
            self.dwell.dwelling_or_visible(),
            active_lyrics,
            progress,
            target,
        );
        let pos = clamp_fisheye(self.anchor, canvas_size, work);
        let hovered = if !locked && self.hover { hover_btn } else { 0 };
        let unlock_alpha = if locked { self.dwell.alpha } else { 0.0 };
        let unlock_press = locked && down == UNLOCK_CMD;
        let frame = Frame {
            progress,
            hover: self.opacity,
            unlock_alpha,
            unlock_hover: over_unlock,
            unlock_press,
            playing: m.playing(),
            light: m.light,
            fisheye: true,
            pressed: down,
            hovered,
        };
        // 左侧鱼眼悬停时只浮现顶部紧凑工具条，不在正文背后铺暗色底板，故对比度采样始终以无底板（hover=0）为准。
        let contrast_frame = Frame {
            hover: 0.0,
            ..frame
        };
        let geom_changed = moved || display_changed || reset;
        let (recolored, interval) = self.contrast.update_with_sampling(
            self.fisheye.canvas.as_mut().ok_or_else(Error::empty)?,
            bounds,
            pos,
            &contrast_frame,
            m.shell.prefs.desktop_color_preset,
            geom_changed || snap.line_changed,
            base_interval,
            !snap.animating || geom_changed,
        );
        self.set_timer(interval);
        let state_changed = self.frame.light != m.light
            || (self.opacity == 0.0 && self.frame.hover > 0.0)
            || self.frame.playing != m.playing()
            || self.frame.pressed != down
            || self.frame.hovered != hovered
            || self.frame.unlock_hover != over_unlock
            || self.frame.unlock_press != unlock_press;
        let progress_q = quantize_progress(progress, canvas_size.cx as f32);
        let hover_q = quantize_hover(self.opacity);
        let unlock_q = quantize_hover(unlock_alpha);
        let fisheye_key = (
            snap.revision,
            snap.active_index,
            quantize_scroll(snap.scroll_pos),
            quantize_pop(snap.pop_scale),
        );
        let unchanged =
            !reset && !moved && !snap.line_changed && !self.redraw && !state_changed && !recolored;
        if unchanged
            && self.last_progress_q == progress_q
            && self.last_hover_q == hover_q
            && self.last_unlock_q == unlock_q
            && self.fisheye.last_key == fisheye_key
            && pos.x == bounds.left
            && pos.y == bounds.top
        {
            return Ok(());
        }
        let min_gap = if animating { 8 } else { 30 };
        if unchanged && self.clock.elapsed() < Duration::from_millis(min_gap) {
            return Ok(());
        }
        self.clock = Instant::now();
        self.redraw = false;
        self.last_progress_q = progress_q;
        self.last_hover_q = hover_q;
        self.last_unlock_q = unlock_q;
        self.fisheye.last_key = fisheye_key;
        self.frame = frame;
        let canvas = self.fisheye.canvas.as_mut().ok_or_else(Error::empty)?;
        canvas.present(self.hwnd, pos, &self.frame, &snap)?;
        if needs_show {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
        Ok(())
    }
}

/// 可见窗口中的单条鱼眼行摘要。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleRow {
    pub index: usize,
    pub text: String,
}

/// 渲染单帧所需的完整鱼眼快照（纯数据，便于单测与跳过无变化帧）。
#[derive(Clone, Debug)]
pub struct FisheyeSnapshot {
    pub revision: u64,
    pub rows: Vec<VisibleRow>,
    pub active_index: Option<usize>,
    pub active_text: String,
    pub active_translation: String,
    pub active_span: Option<VerbatimSpan>,
    pub active_progress: f32,
    pub scroll_pos: f32,
    pub pop_scale: f32,
    pub animating: bool,
    pub line_changed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    lyrics_revision: u64,
    demo: bool,
    show_lyrics: bool,
    line_count: usize,
    first_len: usize,
    max_units_q: u16,
    max_width_q: u32,
}

pub(super) struct FisheyeState {
    cache_key: Option<CacheKey>,
    cache_rev: u64,
    segments: Vec<Segment>,
    active_index: Option<usize>,
    scroll: Spring,
    pop: Spring,
    last_step: Option<Instant>,
}

impl Default for FisheyeState {
    fn default() -> Self {
        Self {
            cache_key: None,
            cache_rev: 0,
            segments: Vec::new(),
            active_index: None,
            scroll: Spring::scroll(0.0),
            pop: Spring::pop(),
            last_step: None,
        }
    }
}

impl FisheyeState {
    pub(super) fn reset(&mut self) {
        self.active_index = None;
        self.scroll = Spring::scroll(0.0);
        self.pop = Spring::pop();
        self.last_step = None;
    }

    fn ensure_segments(
        &mut self,
        m: &Model,
        max_units: f32,
        max_fit_width: f32,
        measure: impl FnMut(&str) -> f32,
    ) {
        let lines = m.lines();
        let max_units_q = (max_units.clamp(6.0, 40.0) * 10.0).round() as u16;
        let max_width_q = if max_fit_width.is_finite() {
            max_fit_width.max(0.0).round() as u32
        } else {
            u32::MAX
        };
        let key = CacheKey {
            lyrics_revision: m.media.lyrics_revision,
            demo: m.demo(),
            show_lyrics: m.shell.prefs.show_lyrics,
            line_count: lines.len(),
            first_len: lines.first().map_or(0, |(_, t)| t.len()),
            max_units_q,
            max_width_q,
        };
        if self.cache_key == Some(key) {
            return;
        }
        self.cache_key = Some(key);
        self.cache_rev = self.cache_rev.wrapping_add(1).max(1);
        let raw = if m.demo() {
            build_segments(lines, &[], &[], |_| &[], &[], false, max_units)
        } else {
            build_segments(
                lines,
                &m.media.lyric_end,
                &m.media.translations,
                |i| m.media.line_words(i),
                m.media.backing_indices(),
                m.shell.prefs.show_lyrics,
                max_units,
            )
        };
        self.segments = if max_fit_width.is_finite() {
            refine_segments_by_width(raw, max_fit_width, measure)
        } else {
            raw
        };
        self.active_index = None;
    }

    /// 同步播放时间轴、推进弹性切行弹簧并生成可见窗口快照；静息后自动收敛 `animating == false`。
    #[cfg(test)]
    pub(super) fn sync(&mut self, m: &Model, now: Instant) -> FisheyeSnapshot {
        self.sync_with_half(m, now, MIN_VISIBLE_HALF_ROWS)
    }

    #[cfg(test)]
    pub(super) fn sync_with_half(
        &mut self,
        m: &Model,
        now: Instant,
        visible_half: usize,
    ) -> FisheyeSnapshot {
        self.sync_measured(
            m,
            now,
            segment::MAX_DISPLAY_UNITS,
            f32::INFINITY,
            visible_half,
            |_| 0.0,
        )
    }

    /// 带真实最低字号测宽回调与动态可见半窗的同步入口，确保实测超宽片段提前二次断行且缓存复用。
    pub(super) fn sync_measured(
        &mut self,
        m: &Model,
        now: Instant,
        max_units: f32,
        max_fit_width: f32,
        visible_half: usize,
        measure: impl FnMut(&str) -> f32,
    ) -> FisheyeSnapshot {
        self.ensure_segments(m, max_units, max_fit_width, measure);
        if self.segments.is_empty() {
            self.active_index = None;
            self.scroll.snap(0.0);
            self.pop.snap(ACTIVE_REST_SCALE);
            self.last_step = Some(now);
            let placeholder = match m.lyrics_state() {
                LyricsState::Loading(_) => "正在加载歌词…",
                LyricsState::Ready | LyricsState::Empty(_) => "暂无同步歌词",
            };
            return FisheyeSnapshot {
                revision: self.cache_rev,
                rows: vec![VisibleRow {
                    index: 0,
                    text: placeholder.to_owned(),
                }],
                active_index: Some(0),
                active_text: placeholder.to_owned(),
                active_translation: String::new(),
                active_span: None,
                active_progress: 0.0,
                scroll_pos: 0.0,
                pop_scale: ACTIVE_REST_SCALE,
                animating: false,
                line_changed: false,
            };
        }

        let seconds = m.smooth_time() + m.shell.prefs.offset as f64 * 0.5;
        let cur = active_segment_index(&self.segments, seconds).unwrap_or(0);
        let prev = self.active_index;
        let line_changed = prev != Some(cur);
        self.active_index = Some(cur);

        let dt = self
            .last_step
            .map_or(0.016, |t| now.saturating_duration_since(t).as_secs_f32());
        self.last_step = Some(now);

        if line_changed {
            let jump = prev.map_or(usize::MAX, |p| p.abs_diff(cur));
            if !m.playing() || prev.is_none() || jump > 4 {
                self.scroll.snap(cur as f32);
                self.pop.snap(ACTIVE_REST_SCALE);
            } else {
                self.scroll.set_target(cur as f32);
                self.pop.trigger_pop();
            }
        } else if !m.playing() && (self.scroll.moving() || self.pop.moving()) {
            // 暂停后立即收敛停表，严守低配核显静息零重绘红线。
            self.scroll.snap(cur as f32);
            self.pop.snap(ACTIVE_REST_SCALE);
        }

        let scroll_moving = self.scroll.step(dt);
        let pop_moving = self.pop.step(dt);
        let animating = scroll_moving || pop_moving;

        let visible_half = visible_half.clamp(MIN_VISIBLE_HALF_ROWS, MAX_VISIBLE_HALF_ROWS);
        let fetch_half = if animating {
            visible_half + 1
        } else {
            visible_half
        };
        let center = self.scroll.value.round().clamp(0.0, (self.segments.len() - 1) as f32) as usize;
        let start = center.saturating_sub(fetch_half);
        let end = (center + fetch_half).min(self.segments.len() - 1);
        let rows = (start..=end)
            .map(|idx| VisibleRow {
                index: idx,
                text: self.segments[idx].text.clone(),
            })
            .collect();

        let seg = &self.segments[cur];
        let active_span = (!m.demo()).then(|| seg.verbatim_span(seconds)).flatten();
        let active_progress = seg.fallback_progress(seconds);

        FisheyeSnapshot {
            revision: self.cache_rev,
            rows,
            active_index: Some(cur),
            active_text: seg.text.clone(),
            active_translation: seg.translation.clone(),
            active_span,
            active_progress,
            scroll_pos: self.scroll.value,
            pop_scale: self.pop.value,
            animating,
            line_changed,
        }
    }
}
