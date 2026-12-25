// 主框架共享侧栏、声源入口、羽化导航选中态与页面分发。
mod titlebar;

use crate::{
    glass::Variant,
    glyphs,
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

pub(super) fn icon_tone(light: bool, active: bool) -> u32 {
    match (light, active) {
        (true, false) => 0x4e525c,
        (true, true) => 0x141518,
        (false, false) => 0x9a9ea8,
        (false, true) => 0xf6f7fa,
    }
}

fn nav_text_ink(light: bool, active: bool) -> (u32, f32) {
    match (light, active) {
        (true, true) => (0x101624, 245. / 255.),
        (true, false) => (0x1d2433, 180. / 255.),
        (false, true) => (0xffffff, 1.),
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

impl Scene {
    pub fn home(&mut self, m: &mut Model) -> Result<()> {
        self.p.fill(
            rect(0., 0., self.w, self.h),
            0.,
            if m.light { 0xfafafb } else { 0x0b0b0d },
            1.,
        );
        self.p.poster_grain(
            rect(240., 0., self.w - 240., self.h),
            m.light,
            if m.light { 0.052 } else { 0.068 },
        );
        match m.page {
            Page::Wall => self.wall(m)?,
            Page::Flow => self.coverflow(m)?,
            _ => self.page(m)?,
        }
        self.sidebar(m)?;
        Ok(())
    }

    /// 统一渲染侧栏导航项与歌单项背景：选中态使用 FeatheredNav 玻璃，悬停触发横向羽化与 3px 微滑。
    fn nav_surface(&mut self, m: &mut Model, r: Rect, a: Action, active: bool) -> Result<f32> {
        let (_, hover, press) = m.effect(Kind::Button, a, r);
        let shift = 3. * hover;
        let visual = scaled(
            Rect {
                left: r.left + shift,
                right: r.right + shift,
                ..r
            },
            1. - 0.025 * press,
            0.,
        );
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

    fn sidebar(&mut self, m: &mut Model) -> Result<()> {
        let light = m.light;
        let c = ink(m);
        let hover_tint = if light { 0x000000 } else { 0xffffff };
        self.p.fill(
            rect(0., 0., 240., self.h),
            0.,
            if light { 0xf3f3f5 } else { 0x111114 },
            1.,
        );
        self.p.poster_grain(
            rect(0., 0., 240., self.h),
            light,
            if light { 0.044 } else { 0.056 },
        );
        self.p.fill(
            rect(239.2, 0., 0.8, self.h),
            0.,
            c,
            if light { 10. / 255. } else { 0.08 },
        );
        let neutral = icon_tone(light, false);
        let active_icon = icon_tone(light, true);

        // 1. 顶部纯净品牌标识与插件更新徽标。
        let updates = {
            let n = m.online.update_count();
            if n > 0 {
                n
            } else {
                m.online.catalog.iter().filter(|p| p.update).count()
            }
        };
        self.p.logo(rect(20., 16., 30., 30.), light)?;
        let title_w = if updates != 0 { 92. } else { 161. };
        self.p.text(
            "Coda-Omni",
            rect(59., 15., title_w, 31.),
            15.5,
            Bold,
            c,
            0.97,
        )?;
        m.register(
            rect(14., 10., if updates != 0 { 138. } else { 210. }, 38.),
            Action::Home,
        );
        if updates != 0 {
            let badge = if m.online.update_count() > 0 {
                m.online.update_badge()
            } else {
                format!("{updates} 更新")
            };
            label(
                &self.p,
                m,
                rect(152., 18., 74., 25.),
                &badge,
                Cmd::Go(Page::Sources),
            )?;
        }

        // 2. Apple 极简声源选择器胶囊（全部声源显示聚合图标，具体声源显示状态圆点，零商业 LOGO）。
        let mut y = 58.;
        if !m.online.plugins.is_empty() {
            self.p
                .text("音乐声源", rect(20., y, 120., 18.), 10.5, Bold, c, 0.52)?;
            self.p
                .text("管理", rect(180., y, 44., 18.), 10.5, Center, c, 0.62)?;
            m.register(rect(176., y, 48., 21.), Action::Do(Cmd::Go(Page::Sources)));
            y += 24.;
            let r = rect(16., y, 208., 36.);
            let a = Action::Do(Cmd::Pop(Panel::Sources));
            let glow = if m.pressed(a) {
                0.72
            } else if inside(r, m.cursor.0, m.cursor.1) {
                0.45
            } else {
                0.
            };
            self.gpu.surface(r, 18., light, 1., Variant::Pill, glow)?;
            let selected = m
                .online
                .plugins
                .iter()
                .find(|p| p.enabled && p.id == m.online.selected);
            let enabled_count = m.online.plugins.iter().filter(|p| p.enabled).count();
            let (name, badge, specific_logged) = match selected {
                Some(plugin) => (
                    plugin.name.as_str(),
                    if plugin.logged_in {
                        "已登录".to_string()
                    } else {
                        String::new()
                    },
                    Some(plugin.logged_in),
                ),
                None => (
                    "全部声源",
                    if enabled_count > 0 {
                        format!("{enabled_count} 声源")
                    } else {
                        String::new()
                    },
                    None,
                ),
            };
            if let Some(logged) = specific_logged {
                let dot = if logged {
                    0x22c55e
                } else if light {
                    0x6b7280
                } else {
                    0x9ca3af
                };
                self.p.fill(rect(30., y + 14.75, 6.5, 6.5), 3.25, dot, 1.);
            } else {
                self.p.text(
                    "\u{e80a}",
                    rect(28., y, 14.5, 36.),
                    14.5,
                    Icon,
                    active_icon,
                    1.,
                )?;
            }
            let badge_w = if badge.is_empty() { 0. } else { 42. };
            self.p
                .text(name, rect(50., y, 146. - badge_w, 36.), 12.6, Bold, c, 0.95)?;
            if !badge.is_empty() {
                self.p.text(
                    &badge,
                    rect(196. - badge_w, y, badge_w, 36.),
                    10.5,
                    Center,
                    c,
                    0.50,
                )?;
            }
            glyphs::draw_dual_chevron(&self.p.dc, rect(203., y + 12.5, 8., 11.), rgba(c, 0.50))?;
            m.register(r, a);
            y += 48.;
        }

        // 3. 主导航、资料库与个人歌单滚动区。
        let top = y;
        y -= m.shell.side_offset;
        let bottom = self.h - 66.;
        let rows = [
            (Page::Wall, "搜索", "\u{e721}"),
            (Page::Home, "主页", "\u{e80f}"),
            (Page::Discover, "新发现", "\u{e707}"),
            (Page::Flow, "封面流", "\u{e8a9}"),
            (Page::Home, "正在播放", "\u{e9d9}"),
            (Page::Favorites, "我喜欢的音乐", "\u{eb52}"),
            (Page::Report, "听歌报告", "\u{e9d2}"),
            (Page::Library, "本地音乐", "\u{e8b7}"),
            (Page::History, "最近播放", "\u{e81c}"),
        ];
        for (i, (page, title, glyph)) in rows.into_iter().enumerate() {
            if i == 5 {
                if y >= top && y + 36. <= bottom {
                    self.p
                        .text("资料库", rect(25., y + 12., 160., 22.), 11., Bold, c, 0.45)?;
                }
                y += 38.;
            }
            if y >= top - 0.1 && y + 34. <= bottom {
                let a = match i {
                    1 => Action::Home,
                    4 => Action::Stage,
                    7 => Action::Library,
                    _ => Action::Do(Cmd::Go(page)),
                };
                let r = rect(14., y, 212., 34.);
                let active = if i == 4 {
                    m.stage.open
                } else {
                    !m.stage.open && (m.page == page || (i == 0 && m.page == Page::Search))
                };
                let shift = self.nav_surface(m, r, a, active)?;
                let (fg, fg_a) = nav_text_ink(light, active);
                self.p.text(
                    glyph,
                    rect(25. + shift, y, 17.5, 34.),
                    17.5,
                    Icon,
                    icon_tone(light, active),
                    1.,
                )?;
                self.p.text(
                    title,
                    rect(52.5 + shift, y, 140., 34.),
                    13.5,
                    if active { Bold } else { Text },
                    fg,
                    fg_a,
                )?;
                if i == 5 && !m.media.favorites.is_empty() {
                    self.p.text(
                        &m.media.favorites.len().to_string(),
                        rect(182. + shift, y, 36., 34.),
                        11.,
                        Center,
                        c,
                        0.46,
                    )?;
                }
                m.register(r, a);
            }
            y += 37.;
        }

        // 4. 「我的歌单」头部与分组列表。
        y += 14.;
        if y >= top && y + 30. <= bottom {
            let has_lists = !m.media.playlists.is_empty();
            self.p
                .text("我的歌单", rect(25., y, 52., 26.), 11., Bold, c, 0.52)?;
            if has_lists {
                self.p
                    .text("\u{e76c}", rect(76., y + 9.5, 8., 8.), 8., Icon, c, 0.50)?;
            }
            m.register(
                rect(14., y, 146., 28.),
                Action::Do(Cmd::Go(Page::Collection)),
            );
            let has_cloud = m.online.plugins.iter().any(|p| p.enabled && p.logged_in);
            if has_cloud {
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
        y += 30.;
        for i in 0..m.media.playlists.len() {
            if y >= top && y + 35. <= bottom {
                let r = rect(14., y, 212., 35.);
                let a = Action::Do(Cmd::Go(Page::Playlist(i)));
                let active = !m.stage.open && m.page == Page::Playlist(i);
                let shift = self.nav_surface(m, r, a, active)?;
                let (fg, fg_a) = nav_text_ink(light, active);
                let first_track = m.media.playlists[i].tracks.first().copied();
                let name = m.media.playlists[i].name.clone();
                let count = m.media.playlists[i].tracks.len().to_string();
                let cover = rect(25. + shift, y + 6., 23., 23.);
                if let Some(id) = first_track {
                    self.p.queue_cover(m, id);
                    self.p.image(id, cover, 6., false, 1.)?;
                } else {
                    self.p.fill(
                        cover,
                        6.,
                        if light { 0x000000 } else { 0xffffff },
                        if light { 9. / 255. } else { 18. / 255. },
                    );
                    self.p.text("\u{e8d6}", cover, 12., Icon, c, 0.56)?;
                }
                self.p.text(
                    &name,
                    rect(57. + shift, y, 128., 35.),
                    12.6,
                    if active { Bold } else { Text },
                    fg,
                    fg_a,
                )?;
                self.p.text(
                    &count,
                    rect(187. + shift, y, 31., 35.),
                    10.5,
                    Center,
                    c,
                    0.46,
                )?;
                m.register(r, a);
            }
            y += 37.;
        }
        m.shell.side_limit = (y + m.shell.side_offset - bottom + 12.).max(0.);
        m.shell.side_offset = m.shell.side_offset.min(m.shell.side_limit);

        // 5. 底部快捷工具栏（账号/插件入口复用 NavItemButtonStyle + 本地导入 + 桌面歌词）。
        let y = self.h - 48.;
        self.p.fill(rect(20., y - 10., 200., 0.7), 0., c, 0.07);
        let account = m
            .online
            .plugins
            .iter()
            .find(|p| p.enabled && p.logged_in && p.id == m.online.selected)
            .or_else(|| m.online.plugins.iter().find(|p| p.enabled && p.logged_in));
        let avatar = account.map(|a| a.avatar.clone()).unwrap_or_default();
        let title = account
            .map(|a| {
                if a.nickname.trim().is_empty() {
                    a.name.clone()
                } else {
                    a.nickname.clone()
                }
            })
            .unwrap_or_else(|| "音乐平台与插件".into());
        let src_rect = rect(14., y, 148., 34.);
        let src_action = Action::Do(Cmd::Go(Page::Sources));
        let src_active = !m.stage.open && m.page == Page::Sources;
        let shift = self.nav_surface(m, src_rect, src_action, src_active)?;
        let (fg, fg_a) = nav_text_ink(light, src_active);
        let tx = if avatar.is_empty() {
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
            self.remote_image(m, &avatar, rect(25. + shift, y + 6., 22., 22.), 11.)?;
            56. + shift
        };
        self.p.text(
            &title,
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
        let desktop_r = rect(196., y + 2., 30., 30.);
        if m.shell.prefs.desktop {
            self.p
                .fill(desktop_r, 15., c, if light { 0.08 } else { 0.14 });
        }
        circle_button(
            &self.p,
            m,
            Action::Do(Cmd::Desktop),
            desktop_r,
            "\u{e7f4}",
            if m.shell.prefs.desktop {
                active_icon
            } else {
                neutral
            },
            1.,
            16.,
            hover_tint,
            light,
        )
    }
}
