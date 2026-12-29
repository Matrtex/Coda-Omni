// 浮层固定采样底图，只平移内容；舞台内联评论/队列由主舞台承载，非舞台保持抽屉。
mod app_update;
mod desktop_menu;
mod dialogs;
mod platform_menu;
mod index_menu;
mod popovers;
mod quality_tooltip;
mod sign_in;

use crate::{
    glass::{self, Variant},
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    slider::{self, Style},
    stage::layout::StageLayout,
    view::{ink, Scene},
    widgets::*,
};
use dialogs::*;
use popovers::*;
pub(crate) use quality_tooltip::{
    build_quality_rows, disabled_quality_tooltip, draw_disabled_tooltip, quality_source_name,
};
use windows::core::Result;

pub(crate) fn input_pill(w: f32, h: f32) -> Rect {
    rect((w - 442.) * 0.5, (h - 40.) * 0.5, 442., 40.)
}

pub(crate) fn draw_dialog_input(p: &Paint, m: &Model, w: f32, h: f32) -> Result<()> {
    use crate::wall::hub::{draw_input_pill, SearchHubPalette};
    let palette = SearchHubPalette::for_theme(m.light);
    draw_input_pill(p, input_pill(w, h), &palette, u8::from(m.shell.edit_focused) as f32, true)
}

fn volume_pill_rect(bar: Option<Rect>, w: f32, h: f32, slide: f32) -> Rect {
    let fallback = rect(w - 220., h - 68., 180., 52.);
    let b = bar.unwrap_or(fallback);
    let right = b.right - 12.;
    let cy = (b.top + b.bottom) * 0.5;
    let pw = 156. * (0.24 + 0.76 * slide.clamp(0., 1.));
    rect(right - pw, cy - 18., pw, 36.)
}

fn sources_popover_rect(enabled_count: usize, h: f32, slide: f32) -> Rect {
    let base_h = (92. + enabled_count as f32 * 36.).min((h - 148.).max(112.));
    let base = rect(12., 124., 216., base_h);
    let scale = 0.94 + 0.06 * slide.clamp(0., 1.);
    let dy = -6. * (1. - slide.clamp(0., 1.));
    scaled(base, scale, dy)
}

fn centered_popover_rect(w: f32, h: f32, pw: f32, ph: f32, slide: f32) -> Rect {
    let t = slide.clamp(0., 1.);
    let base = rect((w - pw) * 0.5, (h - ph) * 0.5, pw, ph);
    scaled(base, 0.95 + 0.05 * t, 8. * (1. - t))
}

/// 浅色主题下为 Toast 叠加高不透明度磨砂遮罩与细描边，防止底层搜索/曲库文字透字。
pub(crate) fn toast_scrim(light: bool, alpha: f32) -> Option<(u32, f32, u32, f32)> {
    light.then_some((0xfafbfd, 0.92 * alpha, 0x0f172a, 0.10 * alpha))
}

const TOAST_TRAVEL: f32 = 10.;

fn toast_rect(w: f32, h: f32, stage: bool, chars: usize, alpha: f32) -> Rect {
    let height = 51.;
    let mut width = (chars as f32 * 14. + 70.).clamp(152., (w * 0.63).max(152.));
    let (left, top) = if stage {
        // 舞台只调整锚点与可用宽度，给完整的滑入行程留出空间。
        let l = StageLayout::compute(w, h);
        width = width.min(l.viewport.left - 24.);
        let left = ((l.x + l.right - width) * 0.5).clamp(12., l.viewport.left - width - 8.);
        let below_title = l.top + 70.;
        let top = if below_title + height + TOAST_TRAVEL < l.bottom_top {
            below_title
        } else {
            l.cover.bottom - height - TOAST_TRAVEL - 16.
        };
        (left, top)
    } else {
        ((w - width) * 0.5, h * 0.48)
    };
    rect(left, top + TOAST_TRAVEL * (1. - alpha), width, height)
}

fn overlay_panel(m: &Model) -> Option<Panel> {
    m.shell
        .panel
        .filter(|_| crate::stage::inline_panel(m).is_none())
}

impl Scene {
    pub fn overlay_bounds(&self, m: &Model) -> Option<Rect> {
        let area = match overlay_panel(m) {
            Some(Panel::Queue | Panel::Comments) => rect(self.w - 390., 48., 376., self.h - 136.),
            Some(Panel::Flip) => rect(
                (self.w + 240.) * 0.5 - 208.,
                ((self.h - 200.) * 0.5 + 6.).max(192.) - 208.,
                416.,
                416.,
            ),
            Some(Panel::Sources) => rect(8., 116., 224., (self.h - 140.).max(120.)),
            Some(Panel::Volume) => return None,
            Some(panel @ (Panel::ScaleMenu | Panel::PlatformQuality | Panel::PlatformActions)) => {
                let (_, r) = self.platform_menu_rect(m, panel)?;
                rect(
                    (r.left - 10.).max(0.),
                    (r.top - 12.).max(0.),
                    r.right - r.left + 20.,
                    r.bottom - r.top + 24.,
                )
            }
            Some(Panel::Track(i)) => {
                let r = track_menu_bounds(self.w, self.h, m, i);
                rect(
                    (r.left - 10.).max(0.),
                    (r.top - 10.).max(0.),
                    r.right - r.left + 20.,
                    r.bottom - r.top + 20.,
                )
            }
            Some(Panel::DesktopLyricsMenu) => {
                let r = desktop_menu::desktop_lyrics_menu_bounds(self.w, self.h, m);
                rect(
                    (r.left - 10.).max(0.),
                    (r.top - 10.).max(0.),
                    r.right - r.left + 20.,
                    r.bottom - r.top + 20.,
                )
            }
            Some(Panel::Quality) => {
                let count = if !m.online.quality_options.is_empty() {
                    m.online.quality_options.len()
                } else {
                    m.online.qualities.len() + 1
                };
                let q = StageLayout::quality_popover(self.w, self.h, count);
                rect(
                    (q.left - 12.).max(0.),
                    (q.top - 16.).max(0.),
                    q.right - q.left + 24.,
                    q.bottom - q.top + 24.,
                )
            }
            Some(_) => rect(self.w * 0.5 - 262., 15., 524., self.h - 30.),
            None if m.stage.open && m.shell.ttl > 0. && m.shell.edit.is_none() => {
                let mut r = toast_rect(self.w, self.h, true, m.shell.toast.chars().count(), 1.);
                r.bottom += TOAST_TRAVEL;
                r
            }
            None if m.shell.ttl > 0. || m.shell.edit.is_some_and(|kind| kind != Edit::Search) => {
                rect(self.w * 0.14, self.h * 0.48 - 134., self.w * 0.72, 276.)
            }
            None if m.shell.chrome.v > 0. => rect(self.w - 192., 1., 191., 48.),
            None => return None,
        };
        Some(area)
    }

    pub fn overlays(&mut self, m: &mut Model) -> Result<()> {
        if let Some(panel) = overlay_panel(m) {
            let context_menu = panel.is_context_menu();
            if !context_menu {
                m.shell.track_menu_rect = None;
                m.shell.track_menu_hotspot_base = None;
                m.hotspots.clear();
                m.register(rect(0., 0., self.w, self.h), Action::Do(Cmd::Dismiss));
            }
            if matches!(panel, Panel::ScaleMenu | Panel::PlatformQuality | Panel::PlatformActions) {
                self.platform_menu(m, panel)?;
            } else if let Panel::Track(i) = panel {
                m.shell.track_menu_hotspot_base = Some(m.hotspots.len());
                render_track_menu(self, m, i)?;
            } else if panel == Panel::DesktopLyricsMenu {
                m.shell.track_menu_hotspot_base = Some(m.hotspots.len());
                desktop_menu::render_desktop_lyrics_menu(self, m)?;
            } else if panel == Panel::Qr {
                self.sign_in_panel(m)?;
            } else if panel == Panel::Flip {
                self.flip(m)?;
                crate::flow::register_flipped_controls(m, self.w, self.h);
            } else {
                self.popover(m, panel)?;
            }
            if m.shell.leaving && !context_menu {
                m.hotspots.clear();
            }
        } else {
            m.shell.track_menu_rect = None;
            m.shell.track_menu_hotspot_base = None;
        }
        if let Some(kind) = m.shell.edit.filter(|kind| *kind != Edit::Search) {
            let create = kind == Edit::Create;
            let r = if create {
                rect((self.w - 492.) / 2., (self.h - 160.) / 2., 492., 224.)
            } else {
                rect((self.w - 492.) / 2., (self.h - 160.) / 2., 492., 160.)
            };
            self.gpu.surface(r, 22., m.light, 1., Variant::Panel, 0.)?;
            let heading = match kind {
                Edit::Search => "搜索歌曲、歌手、专辑",
                Edit::Note(_) => "听歌笔记 · 仅本机本次播放可见",
                Edit::LxUrl => "导入洛雪音源 · 输入可信的 HTTPS 脚本直链",
                Edit::Hub => "输入插件源地址",
                Edit::Proxy => "输入代理地址",
                Edit::Create => "输入新歌单名称（可选 1:1 离线封面）",
                Edit::Rename(_) => "修改歌单名称",
            };
            self.p.text(
                heading,
                rect(r.left + 25., r.top + 15., 438., 28.),
                16.,
                Bold,
                ink(m),
                0.95,
            )?;
            if create {
                let preview = rect(r.left + 25., r.top + 114., 52., 52.);
                let draft_cover = m.shell.draft_playlist_cover.clone();
                let mut drawn = false;
                if let Some(ref cov) = draft_cover {
                    drawn = self.p.draw_cover_image(cov, preview, 10., 1.)?;
                }
                if !drawn {
                    self.p.water(preview, 10., m.light, 0.7)?;
                    self.p.text("\u{e8d6}", preview, 22., Icon, ink(m), 0.62)?;
                }
                label(
                    &self.p,
                    m,
                    rect(r.left + 90., r.top + 123., 96., 34.),
                    if draft_cover.is_some() { "更换封面" } else { "自选封面" },
                    Cmd::PickDraftCover,
                )?;
                if draft_cover.is_some() {
                    label(
                        &self.p,
                        m,
                        rect(r.left + 194., r.top + 123., 92., 34.),
                        "移除封面",
                        Cmd::ClearDraftCover,
                    )?;
                }
            }
            self.p.text(
                "Enter 确认    ·    Esc 取消",
                rect(r.left + 25., r.bottom - 40., 438., 26.),
                12.,
                Text,
                ink(m),
                0.64,
            )?;
        }
        if m.shell.ttl > 0. {
            let a = ((2.35 - m.shell.ttl) / 0.17)
                .min(m.shell.ttl / 0.19)
                .clamp(0., 1.);
            let r = toast_rect(self.w, self.h, m.stage.open, m.shell.toast.chars().count(), a);
            self.gpu.surface(r, 20., m.light, a, Variant::Panel, 0.)?;
            if let Some((fill_col, fill_a, edge_col, edge_a)) = toast_scrim(m.light, a) {
                self.p.fill(r, 20., fill_col, fill_a);
                self.p.edge(r, 20., edge_col, edge_a);
            }
            self.p.text(&m.shell.toast, r, 13.5, Center, ink(m), a)?;
        }
        if (m.shell.busy || m.media.importing) && !m.stage.open {
            let x = 240. + (self.w - 240.) * m.loading;
            self.p
                .fill(rect(x, 0., (self.w - x).min(84.), 2.5), 1., ink(m), 0.61);
        }
        Ok(())
    }

    fn popover(&mut self, m: &mut Model, panel: Panel) -> Result<()> {
        use Panel::*;
        let k = m.shell.fade.v;
        let slide = m.shell.slide.v;
        let right = self.w;
        let height = self.h;
        let centered = |w, h| centered_popover_rect(right, height, w, h, slide);
        let enabled_sources = m.online.plugins.iter().filter(|p| p.enabled).count();
        let quality_count = if !m.online.quality_options.is_empty() {
            m.online.quality_options.len()
        } else {
            m.online.qualities.len() + 1
        };
        let r = match panel {
            Queue | Comments => rect(right - 390., 48., 376., height - 136.),
            Volume => volume_pill_rect(m.shell.bar, right, height, slide),
            Sources => sources_popover_rect(enabled_sources, height, slide),
            Quality => {
                let base = StageLayout::quality_popover(right, height, quality_count);
                scaled(base, 0.88 + 0.12 * slide, -10. * (1. - slide))
            }
            Add(i) => centered(364., add_panel_height(m, i, height)),
            ClearCache | Logout(_) | RemovePlugin(_) => centered(320.,172.),
            NativeAddon(_) => centered(448., 224.),
            Disclaimer => centered(495., 270.),
            AppUpdate => centered(456., 228.),
            Sleep => centered(294., 300.),
            _ => centered(369., 184.),
        };
        m.register(r, Action::Do(Cmd::Block));
        if k <= 0. {
            return Ok(());
        }
        let light = m.light;
        let (c, alpha) = glass::ink(light, false);
        let (sub, sub_a) = glass::ink(light, true);
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        let (variant, rad) = match panel {
            Volume => (Variant::Pill, 18.),
            Sources => (Variant::Pill, 20.),
            Quality => (Variant::Panel, 16.),
            _ => (Variant::Panel, 22.),
        };
        if panel != Volume {
            self.gpu.surface(r, rad, light, k, variant, 0.)?;
        }
        let p = &self.p;
        p.layer(r, rad, k)?;

        // 1. 悬浮播放条内嵌式向左展开音量药丸（左滑杆 + 右动态音量键 + 上方百分比微气泡）。
        if panel == Volume {
            p.volume_insert(r, light)?;
            let pw = r.right - r.left;
            if pw >= 56. {
                let cy = (r.top + r.bottom) * 0.5;
                let slider_w = (pw - 13. - 8. - 28. - 5.).max(0.);
                if slider_w > 8. {
                    slider::draw(
                        p,
                        m,
                        rect(r.left + 13., cy - 10., slider_w, 20.),
                        Style::PillVolume,
                        light,
                    )?;
                }
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Pop(Volume)),
                    rect(r.right - 33., cy - 14., 28., 28.),
                    volume_glyph(m.media.volume()),
                    c,
                    alpha,
                    15.5,
                    hover_tint,
                    light,
                )?;
            }
            p.pop();
            self.volume_hud(
                m.media.volume(),
                light,
                r.right,
                r.top,
                m.shell.micro.hud,
                k,
            )?;
            return Ok(());
        }

        let dx = if matches!(panel, Queue | Comments) {
            (1. - slide) * if m.shell.leaving { 14. } else { 18. }
        } else {
            0.
        };
        let x = r.left + 17. + dx;
        let w = (r.right - r.left - 34.).max(1.);
        let y = r.top + 13.;

        // 2. 紧凑菜单头（声源切换与动态音质）vs 标准抽屉/对话框头。
        let mut start = match panel {
            Sources => {
                p.text(
                    "切换音乐声源",
                    rect(r.left + 17., r.top + 10., 120., 20.),
                    10.5,
                    Bold,
                    sub,
                    sub_a,
                )?;
                let manage = rect(r.right - 50., r.top + 8., 40., 24.);
                let manage_action = Action::Do(Cmd::Go(Page::Sources));
                let (face, mh, mp) = m.effect(Kind::Button, manage_action, manage);
                if mh > 0.001 || mp > 0.001 {
                    p.fill(face, 12., c, 0.06 * mh + 0.06 * mp);
                }
                p.text(
                    "管理",
                    face,
                    10.5,
                    Center,
                    if mh > 0.3 { c } else { sub },
                    (sub_a + 0.25 * mh).min(1.),
                )?;
                m.register(manage, manage_action);
                r.top + 36.
            }
            Quality => {
                let heading = quality_source_name(m)
                    .map(|name| format!("{name} · 播放音质"))
                    .unwrap_or_else(|| "选择播放音质".into());
                p.text(
                    &heading,
                    rect(
                        r.left + 14.,
                        r.top + 8.,
                        (r.right - r.left - 28.).max(1.),
                        20.,
                    ),
                    10.5,
                    Bold,
                    sub,
                    sub_a,
                )?;
                r.top + 32.
            }
            _ => {
                let title = match panel {
                    ClearCache => "清空音频缓存？",
                    Logout(_) => "退出登录？",
                    Quit => "关闭 Coda-Omni",
                    Queue => "播放列表",
                    Comments => "歌曲评论",
                    Delete(_) => "删除歌单",
                    RemovePlugin(_) if m.shell.remove_target.as_ref().is_some_and(|(_, lx)| *lx) => "删除洛雪音源",
                    RemovePlugin(_) => "卸载插件",
                    NativeAddon(_) => {
                        if m.shell.native_addon_target.as_ref().is_some_and(|(_, _, next)| !*next) {
                            "停用原生扩展模块"
                        } else {
                            "启用原生扩展模块"
                        }
                    }
                    Add(_) => "加入歌单",
                    Sleep => "定时关闭",
                    Disclaimer => "第三方插件使用说明",
                    AppUpdate => "发现新版本",
                    _ => "",
                };
                p.text(
                    title,
                    rect(x, y, (w - 36.).max(1.), 30.),
                    16.5,
                    Bold,
                    c,
                    alpha,
                )?;
                if panel == Queue && !m.media.queue.is_empty() {
                    p.text(
                        &format!("{} 首", m.media.queue.len()),
                        rect(x + 76., y + 2., 58., 28.),
                        11.5,
                        Text,
                        sub,
                        sub_a,
                    )?;
                    label(
                        p,
                        m,
                        rect(x + w - 178., y + 1., 76., 27.),
                        m.media.mode.label(),
                        Cmd::Mode,
                    )?;
                    label(
                        p,
                        m,
                        rect(x + w - 96., y + 1., 58., 27.),
                        "清空",
                        Cmd::Clear,
                    )?;
                } else if panel == Comments
                    && (m.online.comment_total > 0 || !m.online.local_notes.is_empty())
                {
                    p.text(
                        &format!(
                            "{} 条",
                            m.online
                                .comment_total
                                .saturating_add(m.online.local_notes.len())
                        ),
                        rect(x + 76., y + 2., 64., 28.),
                        11.5,
                        Text,
                        sub,
                        sub_a,
                    )?;
                }
                circle_button(
                    p,
                    m,
                    Action::Do(Cmd::Dismiss),
                    rect(x + w - 28., y + 1., 28., 28.),
                    "\u{e8bb}",
                    sub,
                    sub_a,
                    11.,
                    hover_tint,
                    light,
                )?;
                if matches!(panel, Queue | Comments) {
                    p.fill(rect(r.left, y + 39., r.right - r.left, 0.8), 0., c, 0.08);
                }
                y + 46.
            }
        };

        if panel == Comments {
            let pill = rect(x, start, 152., 30.);
            p.fill(pill, 15., c, if light { 0.06 } else { 0.09 });
            p.fill(
                rect(
                    x + if m.online.comments_latest { 77. } else { 3. },
                    start + 3.,
                    72.,
                    24.,
                ),
                12.,
                c,
                0.12,
            );
            if m.count() > 0 {
                label(
                    p,
                    m,
                    rect(x + w - 108., start + 1., 108., 28.),
                    "写听歌笔记",
                    Cmd::Input(Edit::Note(m.index())),
                )?;
            }
            label(
                p,
                m,
                rect(x + 3., start + 3., 72., 24.),
                "热门",
                Cmd::Comments(false),
            )?;
            label(
                p,
                m,
                rect(x + 77., start + 3., 72., 24.),
                "最新",
                Cmd::Comments(true),
            )?;
            start += 40.;
        }

        let mut t = start - m.shell.offset;
        let clip = rect(
            r.left,
            start,
            r.right - r.left,
            (r.bottom - start - 10.).max(1.),
        );
        p.clip(clip);
        let cursor = m.hotspots.len();
        let mut hovered_tip: Option<(Rect, String)> = None;
        match panel {
            Sources => render_sources_body(p, m, r, light, &mut t, start)?,
            Quality => hovered_tip = render_quality_body(p, m, r, light, &mut t, start)?,
            Queue => render_queue_body(p, m, r, x, w, light, &mut t, start)?,
            Comments => render_comments_body(p, m, r, x, w, light, &mut t, start)?,
            Quit => render_quit_body(p, m, x, w, t, c, light)?,
            Disclaimer => render_disclaimer_body(p, m, x, w, &mut t, c)?,
            AppUpdate => app_update::render_app_update_body(p, m, x, w, t, c, light)?,
            NativeAddon(i) => platform_menu::render_native_addon_body(p, m, i, x, w, t, c)?,
            ClearCache | Logout(_) | Delete(_) | RemovePlugin(_) => render_confirm_body(p, m, panel, x, w, t, c)?,
            _ => render_menu_ops_body(p, m, panel, r, x, w, &mut t, start)?,
        }
        let mut keep = cursor;
        for idx in cursor..m.hotspots.len() {
            let (mut hit, action) = m.hotspots[idx];
            hit.top = hit.top.max(clip.top);
            hit.bottom = hit.bottom.min(clip.bottom);
            if hit.bottom > hit.top {
                m.hotspots[keep] = (hit, action);
                keep += 1;
            }
        }
        m.hotspots.truncate(keep);
        m.shell.panel_limit = (t + m.shell.offset - clip.bottom).max(0.);
        m.shell.scroll_to = m.shell.scroll_to.min(m.shell.panel_limit);
        p.unclip();
        p.pop();
        if let Some((anchor, tip)) = hovered_tip {
            draw_disabled_tooltip(p, anchor, &tip, light, right, height)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
