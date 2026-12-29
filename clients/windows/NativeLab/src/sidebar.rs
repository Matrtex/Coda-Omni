// 主框架共享侧栏、声源入口、羽化导航选中态与页面分发。
mod cloud;
mod header;
mod titlebar;

pub(crate) use cloud::{account_summary, group_key};
#[cfg(test)]
pub(crate) use titlebar::caption_slots;

use crate::{
    glass::Variant,
    interactions::{scaled, Kind},
    model::{Action, Model, Page},
    paint::{Font::*, *},
    shell::{Cmd, Edit, Panel},
    view::{ink, Scene},
    widgets::*,
};
use windows::{
    core::{Interface, Result},
    Win32::Graphics::Direct2D::{Common::*, *},
};
use windows_numerics::Vector2;

pub(super) enum PlaylistCover<'a> {
    None,
    Local(usize),
    Remote(&'a str),
    Embedded(&'a crate::media::playlist_cover::PlaylistCoverImage),
}

pub(super) fn icon_tone(light: bool, active: bool) -> u32 {
    match (light, active) {
        (true, false) => 0x4e525c,
        (true, true) => 0xe52240,
        (false, false) => 0x9a9ea8,
        (false, true) => 0xfa2d48,
    }
}

// 封面和头像保留原色，在图像外留出 1 DIP 间隔描边。
fn selected_image_border(p: &Paint, r: Rect, radius: f32, light: bool) {
    let border = Rect {
        left: r.left - 1.5,
        top: r.top - 1.5,
        right: r.right + 1.5,
        bottom: r.bottom + 1.5,
    };
    p.edge(border, radius + 1.5, icon_tone(light, true), 1.);
}

pub(super) fn nav_text_ink(light: bool, active: bool) -> (u32, f32) {
    match (light, active) {
        (_, true) => (icon_tone(light, true), 1.),
        (true, false) => (0x1d2433, 180. / 255.),
        (false, false) => (0xffffff, 170. / 255.),
    }
}

/// 绘制与 CodaTheme / CodaThemeLight 一致的侧栏导航横向羽化悬停底带（NavHoverBrush）。
fn nav_hover_fill(p: &Paint, r: Rect, light: bool, strength: f32) -> Result<()> {
    if strength <= 0.001 {
        return Ok(());
    }
    let stops: [(f32, f32); 4] = if light {
        [(0., 0.), (0.14, 150. / 255.), (0.58, 102. / 255.), (1., 0.)]
    } else {
        [(0., 0.), (0.18, 18. / 255.), (0.56, 11. / 255.), (1., 0.)]
    };
    let colors: Vec<_> = stops
        .into_iter()
        .map(|(position, a)| D2D1_GRADIENT_STOP {
            position,
            color: rgba(0xffffff, a * strength),
        })
        .collect();
    let shape = p.squircle(r, 11.)?;
    unsafe {
        let target: ID2D1RenderTarget = p.dc.cast()?;
        let collection =
            target.CreateGradientStopCollection(&colors, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
        let brush = target.CreateLinearGradientBrush(
            &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: Vector2 {
                    X: r.left,
                    Y: (r.top + r.bottom) * 0.5,
                },
                endPoint: Vector2 {
                    X: r.right,
                    Y: (r.top + r.bottom) * 0.5,
                },
            },
            None,
            &collection,
        )?;
        target.FillGeometry(&shape, &brush, None);
    }
    Ok(())
}

fn nav_visual(r: Rect, hover: f32, press: f32) -> (f32, Rect) {
    let shift = 3. * hover;
    let shifted = Rect {
        left: r.left + shift,
        right: r.right + shift,
        ..r
    };
    (shift, scaled(shifted, 1. - 0.025 * press, 0.))
}

impl Scene {
    pub fn workspace(&mut self, m: &mut Model, grain_left: f32) -> Result<()> {
        let left = grain_left.max(240.0);
        let width = (self.w - left).max(0.);
        if width > 0. {
            self.p.poster_grain(
                rect(left, 0., width, self.h),
                m.light,
                if m.light { 0.052 } else { 0.068 },
            );
        }
        match m.page {
            Page::Wall => self.wall(m)?,
            Page::Flow => self.coverflow(m)?,
            _ => self.page(m)?,
        }
        Ok(())
    }

    fn sidebar_backdrop(&self, r: Rect, light: bool) {
        self.p
            .fill(r, 0., if light { 0xf3f3f5 } else { 0x111114 }, 1.);
        self.p
            .poster_grain(r, light, if light { 0.044 } else { 0.056 });
    }

    /// 非滚动区侧栏项背景：选中态使用 FeatheredNav 玻璃，悬停触发横向羽化与 3px 微滑。
    fn nav_surface(&mut self, m: &mut Model, r: Rect, a: Action, active: bool) -> Result<f32> {
        let (_, hover, press) = m.effect(Kind::Nav, a, r);
        let (shift, visual) = nav_visual(r, hover, press);
        if active {
            self.gpu.surface(
                visual,
                11.,
                m.light,
                1.,
                Variant::FeatheredNav,
                response(m, r, a),
            )?;
        }
        if hover > 0.001 {
            nav_hover_fill(&self.p, visual, m.light, hover)?;
        }
        Ok(shift)
    }

    /// 滚动区内导航/歌单项背景：调用 GPU 玻璃前自动退裁切，避免 Direct2D EndDraw 栈冲突。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn scroll_nav_surface(
        &mut self,
        m: &mut Model,
        r: Rect,
        hit: Rect,
        viewport: Rect,
        a: Action,
        active: bool,
        clipped: &mut bool,
    ) -> Result<f32> {
        let (_, hover, press) = m.effect(Kind::Nav, a, hit);
        let (shift, visual) = nav_visual(r, hover, press);
        if active {
            if *clipped {
                self.p.unclip();
                *clipped = false;
            }
            self.gpu.surface(
                visual,
                11.,
                m.light,
                1.,
                Variant::FeatheredNav,
                response(m, hit, a),
            )?;
        }
        if !*clipped {
            self.p.clip(viewport);
            *clipped = true;
        }
        if hover > 0.001 {
            nav_hover_fill(&self.p, visual, m.light, hover)?;
        }
        Ok(shift)
    }

    /// 统一渲染云歌单与本地歌单条目，确保封面圆角、字号、曲目数与选中高亮一致。
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sidebar_playlist_row(
        &mut self,
        m: &mut Model,
        r: Rect,
        hit: Rect,
        viewport: Rect,
        action: Action,
        active: bool,
        cover: PlaylistCover<'_>,
        name: &str,
        count: &str,
        clipped: &mut bool,
    ) -> Result<()> {
        let light = m.light;
        let c = ink(m);
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        let shift = self.scroll_nav_surface(m, r, hit, viewport, action, active, clipped)?;
        let (fg, fg_a) = nav_text_ink(light, active);
        let cover_r = rect(25. + shift, r.top + 6., 23., 23.);
        let has_cover = match cover {
            PlaylistCover::Remote(url) => {
                self.remote_image_priority(m, url, cover_r, 6.)?;
                true
            }
            PlaylistCover::Local(id) => {
                self.p.queue_cover_priority(m, id);
                self.p.image(id, cover_r, 6., false, 1.)?;
                true
            }
            PlaylistCover::Embedded(img) => self.p.draw_cover_image(img, cover_r, 6., 1.)?,
            PlaylistCover::None => false,
        };
        if !has_cover {
            let (tint, alpha) = if active {
                (icon_tone(light, true), 1.)
            } else {
                (c, 0.56)
            };
            self.p.fill(
                cover_r,
                6.,
                hover_tint,
                if light { 9. / 255. } else { 18. / 255. },
            );
            self.p.text("\u{e8d6}", cover_r, 12., Icon, tint, alpha)?;
        } else if active {
            selected_image_border(&self.p, cover_r, 6., light);
        }
        let title_w = if count.is_empty() { 158. } else { 128. };
        self.p.text(
            name,
            rect(57. + shift, r.top, title_w, cloud::PLAYLIST_ROW_H),
            12.6,
            if active { Bold } else { Text },
            fg,
            fg_a,
        )?;
        if !count.is_empty() {
            self.p.text(
                count,
                rect(187. + shift, r.top, 31., cloud::PLAYLIST_ROW_H),
                10.5,
                Center,
                c,
                0.46,
            )?;
        }
        m.register(hit, action);
        Ok(())
    }

    pub(crate) fn sidebar(&mut self, m: &mut Model) -> Result<()> {
        let light = m.light;
        let c = ink(m);
        let plan = cloud::build_plan(m, self.h);
        m.shell.side_limit = plan.side_limit;
        m.shell.side_offset = m.shell.side_offset.clamp(0., plan.side_limit);

        // 仅填充中段滚动区底纹，顶/底固定区在后方独立绘制，消除侧栏首尾双重填充。
        self.sidebar_backdrop(
            rect(0., plan.top, 240., (plan.bottom - plan.top).max(0.)),
            light,
        );

        // 先绘滚动区与悬浮滚动条，再覆盖上下固定区，兼顾玻璃与裁切栈安全及边缘遮罩。
        let scroll_hot_start = m.hotspots.len();
        let mut clipped = false;
        let scroll_res = self.sidebar_scroll_content(m, &plan, &mut clipped);
        if clipped {
            self.p.unclip();
        }
        scroll_res?;
        cloud::clamp_hotspots(m, scroll_hot_start, plan.top, plan.bottom);

        if let Some(thumb) = cloud::scrollbar_thumb(
            plan.top,
            plan.bottom,
            m.shell.side_offset,
            m.shell.side_limit,
            m.cursor,
        ) {
            let (col, alpha) = if light {
                (
                    0x3a3a3c,
                    if thumb.hovered {
                        0x7e as f32 / 255.
                    } else {
                        0x48 as f32 / 255.
                    },
                )
            } else {
                (
                    0xffffff,
                    if thumb.hovered {
                        0x8e as f32 / 255.
                    } else {
                        0x52 as f32 / 255.
                    },
                )
            };
            self.p.fill(
                thumb.rect,
                thumb.radius,
                col,
                alpha * m.shell.scrolling.bars[1].opacity.v,
            );
            m.track_thumb(
                true,
                thumb.rect,
                plan.bottom - plan.top - 12.,
                m.shell.side_limit,
            );
        }

        self.sidebar_top(m, plan.top)?;
        self.sidebar_bottom(m, plan.bottom)?;
        self.p.fill(
            rect(239.2, 0., 0.8, self.h),
            0.,
            c,
            if light { 10. / 255. } else { 0.08 },
        );
        Ok(())
    }

    fn sidebar_scroll_content(
        &mut self,
        m: &mut Model,
        plan: &cloud::SidebarPlan,
        clipped: &mut bool,
    ) -> Result<()> {
        let light = m.light;
        let c = ink(m);
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        let (top, bottom) = (plan.top, plan.bottom);
        let viewport = rect(0., top, 239.2, (bottom - top).max(0.));
        if viewport.bottom <= viewport.top {
            return Ok(());
        }

        let mut y = top + cloud::CONTENT_TOP_PAD - m.shell.side_offset;
        let rows = [
            (Page::Wall, "搜索", "\u{e721}"),
            (Page::Home, "主页", "\u{e80f}"),
            (Page::Discover, "新发现", "\u{e707}"),
            (Page::Flow, "封面流", "\u{e8a9}"),
            (Page::Home, "正在播放", "\u{e9d9}"),
            (Page::Favorites, "我喜欢的音乐", "\u{eb52}"),
            (Page::Report, "听歌报告", "\u{e9d2}"),
        ];
        for (i, (page, title, glyph)) in rows.into_iter().enumerate() {
            if i == 5 {
                if y + cloud::SECTION_HEADER_H > top && y < bottom {
                    if !*clipped {
                        self.p.clip(viewport);
                        *clipped = true;
                    }
                    self.p
                        .text("资料库", rect(25., y + 12., 160., 22.), 11., Bold, c, 0.45)?;
                }
                y += cloud::SECTION_HEADER_H;
            }
            let r = rect(14., y, 212., cloud::NAV_ROW_H);
            if let Some(hit) = cloud::clip_rect(r, top, bottom) {
                let a = match i {
                    1 => Action::Home,
                    4 => Action::Stage,
                    _ => Action::Do(Cmd::Go(page)),
                };
                let active = if i == 4 {
                    m.stage.open
                } else {
                    !m.stage.open && (m.page == page || (i == 0 && m.page == Page::Search))
                };
                let shift = self.scroll_nav_surface(m, r, hit, viewport, a, active, clipped)?;
                let (fg, fg_a) = nav_text_ink(light, active);
                self.p.text(
                    glyph,
                    rect(25. + shift, y, 17.5, cloud::NAV_ROW_H),
                    17.5,
                    Icon,
                    icon_tone(light, active),
                    1.,
                )?;
                self.p.text(
                    title,
                    rect(52.5 + shift, y, 128., cloud::NAV_ROW_H),
                    13.5,
                    if active { Bold } else { Text },
                    fg,
                    fg_a,
                )?;
                if i == 5 {
                    let likes_total = m.online.likes_count_for(
                        m.media.favorites.len(),
                        m.media.local_favorites_count(),
                    );
                    if likes_total > 0 {
                        self.p.text(
                            &likes_total.to_string(),
                            rect(182. + shift, y, 36., cloud::NAV_ROW_H),
                            11.,
                            Center,
                            c,
                            0.46,
                        )?;
                    }
                }
                m.register(hit, a);
            }
            y += cloud::NAV_ROW_STRIDE;
        }

        // 「我的歌单」头部与操作键。
        y += cloud::PLAYLIST_HEADER_GAP;
        if y + 28. > top && y < bottom {
            if !*clipped {
                self.p.clip(viewport);
                *clipped = true;
            }
            let has_lists = !plan.groups.is_empty() || plan.show_local;
            let active = !m.stage.open && m.page == Page::Collection;
            let (fg, alpha) = if active { nav_text_ink(light, true) } else { (c, 0.52) };
            self.p
                .text("我的歌单", rect(25., y, 52., 26.), 11., Bold, fg, alpha)?;
            if has_lists {
                self.p.text(
                    "\u{e76c}",
                    rect(76., y + 9.5, 8., 8.),
                    8.,
                    Icon,
                    fg,
                    if active { 1. } else { 0.50 },
                )?;
            }
            if let Some(hit) = cloud::clip_rect(rect(14., y, 146., 28.), top, bottom) {
                m.register(hit, Action::Do(Cmd::Go(Page::Collection)));
            }
            if cloud::has_scope_login(m) {
                circle_button(
                    &self.p,
                    m,
                    Action::Do(Cmd::Refresh),
                    rect(176., y + 2., 22., 22.),
                    "\u{e72c}",
                    c,
                    0.52,
                    12.,
                    hover_tint,
                    light,
                )?;
            }
            circle_button(
                &self.p,
                m,
                Action::Do(Cmd::Input(Edit::Create)),
                rect(200., y + 2., 22., 22.),
                "\u{e710}",
                c,
                0.52,
                11.5,
                hover_tint,
                light,
            )?;
        }
        y += cloud::PLAYLIST_HEADER_STRIDE;

        self.sidebar_playlists(m, plan, viewport, y, clipped)
    }

    fn sidebar_bottom(&mut self, m: &mut Model, bottom: f32) -> Result<()> {
        let light = m.light;
        let c = ink(m);
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        let neutral = icon_tone(light, false);
        let active_icon = icon_tone(light, true);

        self.sidebar_backdrop(rect(0., bottom, 240., (self.h - bottom).max(0.)), light);

        // 底部快捷工具栏（多平台已登录账号汇总与头像 + 本地导入 + 桌面歌词）。
        let y = self.h - 49.;
        self.p.fill(rect(20., y - 13., 200., 0.7), 0., c, 0.07);
        let account = account_summary(m);
        let src_rect = rect(14., y, 148., 34.);
        let src_action = Action::Do(Cmd::Go(Page::Sources));
        let src_active = !m.stage.open && m.page == Page::Sources;
        let shift = self.nav_surface(m, src_rect, src_action, src_active)?;
        let (fg, fg_a) = nav_text_ink(light, src_active);
        let tx = if account.avatar.is_empty() {
            self.p.text(
                "\u{e77b}",
                rect(25. + shift, y, 17., 34.),
                17.,
                Icon,
                icon_tone(light, src_active),
                1.,
            )?;
            51. + shift
        } else {
            let avatar_r = rect(25. + shift, y + 6., 22., 22.);
            self.p.fill(
                avatar_r,
                11.,
                hover_tint,
                if light { 9. / 255. } else { 18. / 255. },
            );
            self.remote_image_priority(m, &account.avatar, avatar_r, 11.)?;
            if src_active {
                selected_image_border(&self.p, avatar_r, 11., light);
            }
            56. + shift
        };
        self.p.text(
            &account.title,
            rect(tx, y, (158. - tx).max(1.), 34.),
            12.5,
            if src_active { Bold } else { Text },
            fg,
            fg_a,
        )?;
        m.register(src_rect, src_action);
        circle_button(
            &self.p,
            m,
            Action::Do(Cmd::Files),
            rect(166., y + 2., 30., 30.),
            "\u{e8b7}",
            neutral,
            1.,
            16.,
            hover_tint,
            light,
        )?;
        let settings_r = rect(196., y + 2., 30., 30.);
        let settings_active = !m.stage.open && m.page == Page::Settings;
        if settings_active {
            self.p
                .fill(settings_r, 15., c, if light { 0.08 } else { 0.14 });
        }
        let settings_tone = if settings_active {
            active_icon
        } else {
            neutral
        };
        circle_button(
            &self.p,
            m,
            Action::Do(Cmd::Go(Page::Settings)),
            settings_r,
            "\u{e713}",
            settings_tone,
            1.,
            16.,
            hover_tint,
            light,
        )?;
        if m.online.release.has_offer() {
            self.p.fill(
                rect(settings_r.right - 8., settings_r.top + 3., 6., 6.),
                3.,
                0xfa2d48,
                0.95,
            );
        }
        Ok(())
    }
}
