// 主页、本地列表、专辑墙和播放胶囊共享同一组绘制与点击区域，并支持稳态静态离屏缓存与脏矩形进度刷新。
mod cache;
mod retain;
mod scroll;
pub use scroll::ScrollThumb;
#[cfg(test)]
pub(crate) use cache::{stage_idle_key, static_cache_eligible};

use crate::{
    gpu::{FrameOutcome, Gpu, GpuStage},
    model::{Action, Model},
    paint::{Font::*, *},
    slider::{self, Style},
    stage,
    window_rect::FrameLayout,
};
use std::{path::Path, time::Instant};
use windows::{core::Result, Win32::Foundation::HWND};

pub struct Scene {
    pub p: Paint,
    pub gpu: Gpu,
    pub w: f32,
    pub h: f32,
    cache: cache::CacheState,
    pub(crate) stage_cache: stage::StageLayerCache,
    pub(crate) detail_backdrop_top: Option<u32>,
}
pub fn time(seconds: f32) -> String {
    let t = seconds as u32;
    format!("{}:{:02}", t / 60, t % 60)
}
pub fn ink(m: &Model) -> u32 {
    if m.light { 0x141518 } else { 0xffffff }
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
    let (face, hover, _) = m.effect(crate::interactions::Kind::Circle, action, r);
    if hover > 0. {
        p.fill(face, (face.bottom - face.top) * 0.5, color, hover * 0.11);
    }
    p.text(
        glyph,
        face,
        size * (face.right - face.left) / (r.right - r.left).max(1.),
        Icon,
        color,
        0.92 + 0.08 * hover,
    )
}

impl Scene {
    /// 悬停长标题时就地平滑跑马灯滚动（有界周期，移出立即归零且空闲零 GPU）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn hover_marquee(
        &self,
        m: &mut Model,
        key_seed: u64,
        hovered: bool,
        s: &str,
        r: Rect,
        size: f32,
        font: Font,
        col: u32,
        a: f32,
    ) -> Result<()> {
        let box_w = (r.right - r.left).max(1.);
        let mut offset = 0.0;
        let mut draw_rect = r;
        let occluded = m.stage.open
            || m.shell.panel.is_some()
            || m.shell.edit.is_some_and(|k| k != crate::shell::Edit::Search)
            || m.cursor.0 < 240.
            || m.cursor.1 < 44.
            || m.shell
                .bar
                .is_some_and(|b| inside(b, m.cursor.0, m.cursor.1))
            || m.shell
                .area
                .is_some_and(|a| inside(a, m.cursor.0, m.cursor.1));
        let mut no_trim = false;
        if hovered && !occluded && !s.is_empty() {
            let full_w = self.p.measure_width(s, size, font);
            let overflows = if font == Font::CardTitle {
                full_w > box_w * 1.90
            } else {
                full_w > box_w + 1.0
            };
            if overflows {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut h = DefaultHasher::new();
                key_seed.hash(&mut h);
                s.hash(&mut h);
                offset = m.shell.micro.marquee.observe(h.finish(), full_w - box_w, r);
                no_trim = true;
                if font == Font::CardTitle {
                    draw_rect.bottom = (draw_rect.top + size * 1.45).min(r.bottom);
                }
            }
        }
        self.p.marquee_text(s, draw_rect, size, font, col, a, offset, no_trim)
    }

    pub fn new(hwnd: HWND, width: u32, height: u32, dpi: u32) -> Result<Self> {
        Self::new_for_layout(hwnd, FrameLayout::plain(width, height, dpi))
    }

    pub fn new_for_layout(hwnd: HWND, layout: FrameLayout) -> Result<Self> {
        let gpu = Gpu::new_framed(hwnd, layout)?;
        let p = Paint::new(gpu.context())?;
        Ok(Self::from_parts(gpu, p, layout))
    }

    pub(crate) fn from_parts(gpu: Gpu, p: Paint, layout: FrameLayout) -> Self {
        Self {
            p,
            gpu,
            w: layout.content_w_dip,
            h: layout.content_h_dip,
            cache: cache::CacheState::default(),
            stage_cache: stage::StageLayerCache::default(),
            detail_backdrop_top: None,
        }
    }

    pub fn resize(&mut self, layout: FrameLayout) -> Result<()> {
        self.gpu.resize(layout)?;
        self.w = layout.content_w_dip;
        self.h = layout.content_h_dip;
        self.cache.reset();
        self.cache.clear_debounce();
        self.cache.clear_retained();
        self.stage_cache.clear();
        self.p.carousel_optics.clear_strips();
        self.p.poster.clear_bitmaps();
        Ok(())
    }

    /// 供探针、测试和同步截图使用，始终提交一帧。
    pub fn frame(&mut self, m: &mut Model, capture: Option<&Path>) -> Result<()> {
        let _ = self.render_frame(m, capture, false, false, false)?;
        Ok(())
    }

    /// 供主窗口消息循环使用：区分实际呈帧、静态缓存跳过与 GPU 忙重试。
    pub fn frame_interactive(&mut self, m: &mut Model, wait_for_frame: bool) -> Result<FrameOutcome> {
        self.render_frame(m, None, true, false, wait_for_frame)
    }

    #[allow(dead_code)]
    /// 供缩放同步重绘路径使用：先尝试非阻塞平衡帧延迟信号量，再原地提交一帧。
    pub fn frame_sync(&mut self, m: &mut Model) -> Result<()> {
        let _ = self.gpu.wait_frame(0);
        let _ = self.render_frame(m, None, false, true, false)?;
        Ok(())
    }

    fn render_frame(
        &mut self,
        m: &mut Model,
        capture: Option<&Path>,
        allow_skip: bool,
        sync_resize: bool,
        wait_for_frame: bool,
    ) -> Result<FrameOutcome> {
        self.gpu.reset_wait_outcome();
        self.gpu.set_eco_glass(m.shell.prefs.eco_glass);
        let eligible = !sync_resize
            && cache::static_cache_eligible(m)
            && !self.p.albums.has_pending_for_view(m);
        if eligible {
            let key = cache::static_scene_key(
                m,
                &self.p,
                self.w,
                self.h,
                self.gpu.dpi(),
                self.gpu.eco_glass(),
            );
            if self.gpu.static_cache_matches(key) {
                if let Some(slider_rect) = self.cache.slider_rect {
                    let progress_q =
                        cache::quantize_slider_progress(m, slider_rect, self.gpu.scale());
                    let progress_changed = self.cache.last_progress_q != Some(progress_q);
                    let wave_due = !self.cache.wave_spots.is_empty()
                        && self
                            .cache
                            .last_wave_at
                            .is_none_or(|t| t.elapsed() >= cache::WAVE_FRAME_INTERVAL);
                    if allow_skip && capture.is_none() && !progress_changed && !wave_due {
                        return Ok(FrameOutcome::SkippedStatic);
                    }
                    if wait_for_frame {
                        crate::watchdog::set_phase(crate::watchdog::Phase::WaitFrame);
                        self.gpu.wait_frame(50);
                    }
                    crate::watchdog::set_phase(crate::watchdog::Phase::FrameRender);
                    return self.frame_dirty_progress(m, slider_rect, progress_q, capture);
                }
            }
        }
        let stage_sig = (!sync_resize && cache::stage_idle_eligible(m, &self.p)).then(|| {
            cache::stage_idle_key(m, &self.p, self.w, self.h, self.gpu.dpi(), self.gpu.scale())
        });
        if allow_skip && capture.is_none() && stage_sig.is_some() && self.cache.stage_idle_sig == stage_sig {
            return Ok(FrameOutcome::SkippedStatic);
        }
        if wait_for_frame {
            crate::watchdog::set_phase(crate::watchdog::Phase::WaitFrame);
            self.gpu.wait_frame(50);
        }
        crate::watchdog::set_phase(crate::watchdog::Phase::FrameRender);
        let outcome = self.frame_full(m, capture, eligible, sync_resize)?;
        self.cache.stage_idle_sig = outcome.presented().then_some(stage_sig).flatten();
        Ok(outcome)
    }

    /// 稳态播放增量更新路径：仅从离屏静态缓存拷贝进度条（及可见声波徽标）脏矩形并局部重绘。
    fn frame_dirty_progress(
        &mut self,
        m: &mut Model,
        slider_rect: Rect,
        progress_q: u32,
        capture: Option<&Path>,
    ) -> Result<FrameOutcome> {
        let mut dirty = Vec::with_capacity(1 + self.cache.wave_spots.len());
        dirty.push(slider_rect);
        for &(r, _) in &self.cache.wave_spots {
            dirty.push(r);
        }
        self.gpu.restore_static_regions(&dirty)?;
        self.gpu.begin();
        self.p.matrix(transform(1., 0., 0.));
        let hotspot_count = m.hotspots.len();
        self.p.clip(slider_rect);
        let draw_res = slider::draw(&self.p, m, slider_rect, Style::Slim, m.light);
        self.p.unclip();
        m.hotspots.truncate(hotspot_count);
        draw_res?;
        for &(r, color) in &self.cache.wave_spots {
            self.p.clip(r);
            let res = crate::glyphs::draw_wave_indicator(&self.p.dc, r, true, m.time(), color);
            self.p.unclip();
            res?;
        }
        self.cache.last_progress_q = Some(progress_q);
        if !self.cache.wave_spots.is_empty() {
            self.cache.last_wave_at = Some(Instant::now());
        }
        self.gpu.set_frame_push_layers(self.p.take_push_layers());
        self.gpu.set_theme(m.light);
        self.gpu.finish(None, capture, true)
    }

    fn frame_full(
        &mut self,
        m: &mut Model,
        capture: Option<&Path>,
        eligible: bool,
        sync_resize: bool,
    ) -> Result<FrameOutcome> {
        m.shell.micro.begin();
        for b in &mut m.shell.scrolling.bars {
            b.edge = None;
        }
        self.p.local_theme = (!m.demo()).then_some(m.light);
        self.p.albums.begin(m.media.revision);
        if m.page != crate::model::Page::Flow {
            self.p.flow.clear();
        }
        retain::begin_startup_slice(&self.p, m, capture.is_some());
        self.gpu.prepare_wave(m.wave);
        let carousel_states = m.shell.carousels.row_states();
        let dpi = self.gpu.dpi();
        let eco = self.gpu.eco_glass();
        let backdrop_ver = retain::sync_backdrop_regions(
            &mut self.cache.prev_backdrop,
            &mut self.gpu,
            m,
            &self.p,
            self.w,
            self.h,
            dpi,
            eco,
            carousel_states,
        );
        let scroll_fade_alpha = if !matches!(m.page, crate::model::Page::Wall | crate::model::Page::Flow)
            && m.scroll
                > if crate::pages::is_immersive_detail_page(m) {
                    220.
                } else {
                    0.
                }
        {
            (m.scroll / 28.).clamp(0., 1.)
        } else {
            0.
        };
        let can_retain_sidebar = !sync_resize
            && self.gpu.is_ready()
            && self.cache.retained_sidebar.as_ref().is_some_and(|ret| {
                !ret.has_ready_pending_remote(&m.online)
                    && retain::sidebar_cache_key(
                        m,
                        &self.p,
                        self.w,
                        self.h,
                        self.gpu.dpi(),
                        self.gpu.eco_glass(),
                        ret.seam_x,
                        scroll_fade_alpha,
                    ) == Some(ret.key)
            });
        let _ = self.p.take_push_layers();
        self.gpu.profile_begin_frame();
        if can_retain_sidebar {
            if let Some(ret) = &self.cache.retained_sidebar {
                self.gpu.restore_sidebar_strip(ret.seam_x)?;
            }
        }
        self.gpu.begin_with_version(backdrop_ver);
        self.p.begin_wave_capture(eligible);
        let f = m.stage.frame;
        m.hotspots.clear();
        m.shell.scrollbars = [None; 2];
        m.shell.panel_thumb = None;
        m.shell.carousels.begin_frame();
        self.p.matrix(transform(1., 0., 0.));
        let bg_color = workspace_color(m.light);
        let show_browse = f.opacity < 1. || f.scale < 1. || f.y.abs() > 0.001;
        if !can_retain_sidebar {
            self.gpu.profile_begin(GpuStage::ClearCanvas);
            if !show_browse {
                self.p.clear(0x12131a, 1.);
            } else if self.gpu.has_chrome() && self.h >= 200. {
                self.p.fill(rect(240., 0., (self.w - 240.).max(0.), self.h), 0., bg_color, 1.);
            } else {
                self.p.clear(bg_color, 1.);
            }
            self.gpu.profile_end(GpuStage::ClearCanvas);
        }
        let mut deferred_slider: Option<Rect> = None;
        self.detail_backdrop_top = None;
        if show_browse {
            if can_retain_sidebar {
                let seam_x = self.cache.retained_sidebar.as_ref().map_or(240., |r| r.seam_x);
                let ws_rect = rect(seam_x, 0., (self.w - seam_x + 1.).max(0.), self.h + 1.);
                self.gpu.profile_begin(GpuStage::ClearCanvas);
                self.p.fill(ws_rect, 0., bg_color, 1.);
                self.gpu.profile_end(GpuStage::ClearCanvas);
                self.gpu.profile_begin(GpuStage::WorkspacePage);
                self.workspace(m, seam_x)?;
                self.workspace_scroll(m);
                if scroll_fade_alpha > 0. {
                    let fade_r = rect(seam_x, 0., (self.w - seam_x).max(0.), 56.);
                    if let Some(rgb) = self.detail_backdrop_top {
                        self.p.scroll_fade_color(fade_r, rgb, scroll_fade_alpha)?;
                    } else {
                        self.p.scroll_fade(fade_r, m.light, scroll_fade_alpha)?;
                    }
                }
                self.gpu.profile_end(GpuStage::WorkspacePage);
                if let Some(ret) = &self.cache.retained_sidebar {
                    m.hotspots.extend_from_slice(&ret.hotspots);
                    m.shell.scrollbars[1] = ret.scrollbar;
                    m.shell.scrolling.bars[1].edge = ret.bar_edge;
                    m.shell.micro.keep_in(rect(0., 0., 240., self.h));
                    self.p.albums.pin_ids(&ret.pinned_covers);
                }
            } else {
                self.gpu.profile_begin(GpuStage::WorkspacePage);
                self.workspace(m, 240.)?;
                self.gpu.profile_end(GpuStage::WorkspacePage);
                self.gpu.reset_surface_right_probe();
                self.p.albums.begin_pin_record();
                let side_hot_start = m.hotspots.len();
                self.gpu.profile_begin(GpuStage::SidebarDraw);
                self.sidebar(m)?;
                self.gpu.profile_end(GpuStage::SidebarDraw);
                let (pinned_covers, pending_remote_urls) = self.p.albums.finish_sidebar_record();
                let seam_x = self.gpu.max_surface_right_dip().max(240.0).ceil().min(264.0);
                if let Some(key) = retain::sidebar_cache_key(
                    m,
                    &self.p,
                    self.w,
                    self.h,
                    self.gpu.dpi(),
                    self.gpu.eco_glass(),
                    seam_x,
                    scroll_fade_alpha,
                ) {
                    self.cache.retained_sidebar = Some(retain::RetainedSidebar {
                        key,
                        seam_x,
                        hotspots: m.hotspots[side_hot_start..].to_vec(),
                        scrollbar: m.shell.scrollbars[1],
                        bar_edge: m.shell.scrolling.bars[1].edge,
                        pinned_covers,
                        pending_remote_urls,
                    });
                } else {
                    self.cache.retained_sidebar = None;
                }
                self.workspace_scroll(m);
                if scroll_fade_alpha > 0. {
                    let fade_r = rect(240., 0., (self.w - 240.).max(0.), 56.);
                    if let Some(rgb) = self.detail_backdrop_top {
                        self.p.scroll_fade_color(fade_r, rgb, scroll_fade_alpha)?;
                    } else {
                        self.p.scroll_fade(fade_r, m.light, scroll_fade_alpha)?;
                    }
                }
            }
            self.gpu.profile_begin(GpuStage::OverlayAndBar);
            if !m.stage.open {
                if let Some(bounds) = self.overlay_bounds(m) {
                    self.gpu.capture_backdrop(bounds)?;
                }
            }
            if f.bar_opacity > 0.001 {
                if eligible {
                    deferred_slider = Some(self.bar_static(m, false)?);
                } else {
                    self.bar(m)?;
                }
            }
            self.gpu.profile_end(GpuStage::OverlayAndBar);
        } else {
            self.cache.retained_sidebar = None;
        }
        if m.stage.open {
            m.hotspots.clear();
        } else if f.opacity <= 0.001 {
            self.stage_cache.clear();
        }
        if f.opacity > 0. {
            let bookmark = m.hotspots.len();
            self.gpu.profile_begin(GpuStage::WorkspacePage);
            stage::render(self, m)?;
            self.gpu.profile_end(GpuStage::WorkspacePage);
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
        // 模态弹层会清空底层热点，先为工作区可见曲目排入/钉住封面，再绘制顶栏与弹层。
        retain::queue_hotspot_covers(&self.p, m, self.w, self.h);
        let theme = m.light;
        if m.stage.open {
            m.light = self.p.albums.stage_light(m.display_index());
        }
        self.gpu.profile_begin(GpuStage::OverlayAndBar);
        let overlays = self.titlebar(m).and_then(|_| self.overlays(m));
        self.gpu.profile_end(GpuStage::OverlayAndBar);
        m.light = theme;
        overlays?;
        if !m.stage.open
            && m.shell.panel.is_none()
            && m.shell.edit.is_none()
            && m.page != crate::model::Page::Sources
        {
            if let Some((msg, is_failed)) = m.online.force_update_banner().map(|(s, f)| (s.to_string(), f)) {
                let bw = (self.w - 320.).clamp(280., 540.);
                let bx = 256. + ((self.w - 256. - bw) * 0.5).max(0.);
                let bar = rect(bx, 12., bw, 36.);
                let tint = if is_failed { 0xfa2d48 } else { 0x3b82f6 };
                self.p.fill(bar, 18., if theme { 0xffffff } else { 0x1a1c22 }, 0.96);
                self.p.fill(bar, 18., tint, if theme { 0.12 } else { 0.22 });
                self.p.edge(bar, 18., tint, 0.42);
                let tw = if is_failed { bw - 92. } else { bw - 28. };
                self.p.text(&msg, rect(bx + 14., 12., tw, 36.), 12., Bold, ink(m), 0.95)?;
                if is_failed {
                    crate::widgets::primary(
                        &self.p,
                        m,
                        rect(bx + bw - 70., 16., 58., 28.),
                        "重试",
                        crate::shell::Cmd::RetryForceUpdate,
                    )?;
                }
            }
        }
        if !m.stage.open
            && m.shell.panel.is_none()
            && m.shell.edit.is_none()
            && inside(rect(152., 18., 74., 25.), m.cursor.0, m.cursor.1)
            && (m.online.update_count() > 0 || m.online.force_update_banner().is_some())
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
        retain::queue_hotspot_covers(&self.p, m, self.w, self.h);
        if let Some(active) = m.shell.focus {
            let controls = if m.shell.panel.is_none() && !m.stage.open && matches!(m.page, crate::model::Page::Sources | crate::model::Page::Settings) {
                &m.shell.index.controls
            } else {
                &m.hotspots
            };
            if let Some((r, _)) = controls.iter().rev().find(|(_, a)| *a == active) {
                if matches!(m.page, crate::model::Page::Sources | crate::model::Page::Settings) {
                    let color=crate::pages::index::red(m);
                    self.p.edge(*r,8.,color,1.);
                    self.p.edge(rect(r.left+1.,r.top+1.,r.right-r.left-2.,r.bottom-r.top-2.),7.,color,1.);
                } else { self.p.edge(*r, 7., ink(m), 0.68); }
            }
        }
        let slice_pending = retain::finish_startup_slice(&self.p, m, capture.is_some());
        let wave_spots = self.p.finish_wave_capture();
        if let Some(slider_rect) = deferred_slider {
            if !slice_pending
                && !self.p.wave_capture_blocked()
                && !m.online.loading_images()
                && !self.p.albums.has_pending_for_view(m)
            {
                let key = cache::static_scene_key(
                    m,
                    &self.p,
                    self.w,
                    self.h,
                    self.gpu.dpi(),
                    self.gpu.eco_glass(),
                );
                let now = Instant::now();
                let stable = self.cache.pending_static_key == Some(key)
                    || self
                        .cache
                        .last_miss_at
                        .is_none_or(|t| now.duration_since(t) >= cache::STATIC_CAPTURE_DEBOUNCE);
                self.cache.pending_static_key = Some(key);
                self.cache.last_miss_at = Some(now);
                if stable {
                    self.gpu.capture_static_cache(key)?;
                    self.cache.slider_rect = Some(slider_rect);
                    self.cache.wave_spots = wave_spots.clone();
                    self.cache.last_progress_q = Some(cache::quantize_slider_progress(
                        m,
                        slider_rect,
                        self.gpu.scale(),
                    ));
                    self.cache.last_wave_at = (!wave_spots.is_empty()).then_some(now);
                } else {
                    self.gpu.invalidate_static_cache();
                    self.cache.reset();
                }
            } else {
                self.gpu.invalidate_static_cache();
                self.cache.reset();
                self.cache.clear_debounce();
            }
            let hotspot_count = m.hotspots.len();
            slider::draw(&self.p, m, slider_rect, Style::Slim, m.light)?;
            m.hotspots.truncate(hotspot_count);
            for &(r, color) in &wave_spots {
                crate::glyphs::draw_wave_indicator(&self.p.dc, r, true, m.time(), color)?;
            }
        } else {
            self.gpu.invalidate_static_cache();
            self.cache.reset();
            self.cache.last_miss_at = Some(Instant::now());
            self.cache.pending_static_key = None;
        }
        self.gpu.set_frame_push_layers(self.p.take_push_layers());
        self.gpu.set_theme(m.light);
        if m.shell.edit.is_some_and(|kind| kind != crate::shell::Edit::Search) {
            // EDIT 是独立子窗口，底板也要在主题波纹之上，避免过渡时露出矩形文字区。
            let draw = || crate::panel::draw_dialog_input(&self.p, m, self.w, self.h);
            if m.wave.is_some() && !sync_resize {
                return self.gpu.finish_with_overlay(m.wave, capture, !m.stage.open, Some(&draw));
            }
            draw()?;
        }
        if sync_resize {
            self.gpu.finish_sync(!m.stage.open)
        } else {
            self.gpu.finish(m.wave, capture, !m.stage.open)
        }
    }
}
