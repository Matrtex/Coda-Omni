// 设置页分组水卡视图：常规与播放、网络与代理、关于与更新及原生偏好与资料管理。
use super::*;
use crate::proxy::{pill_width, right_pills};

pub(super) const CARD_RADIUS: f32 = 18.;
pub(super) const PAD_X: f32 = 20.;
const PAD_Y: f32 = 16.;
pub(super) const ROW_H: f32 = 37.;
const ROW_STEP: f32 = 66.;
pub(super) const SECTION_HEAD_H: f32 = 36.;
pub(super) const SECTION_GAP: f32 = 22.;
const ABOUT_PAD_X: f32 = 24.;
const ABOUT_PAD_Y: f32 = 22.;
const ABOUT_CARD_H: f32 = 251.;

pub(super) fn visible_in_viewport(top: f32, bottom: f32, view_h: f32) -> bool {
    bottom > 0. && top < view_h
}

pub(super) fn stacked_card_height(rows: usize) -> f32 {
    if rows == 0 {
        return PAD_Y * 2.;
    }
    // 首行高度 38 DIP、后续每行 37 DIP，行间 14 + 0.7 + 14.3 = 29 DIP，4 行卡片高 268 DIP。
    PAD_Y * 2. + 38. + (rows - 1) as f32 * ROW_STEP
}

pub(super) fn stacked_row_y(card_top: f32, index: usize) -> f32 {
    if index == 0 {
        card_top + PAD_Y
    } else {
        card_top + PAD_Y + 67. + (index - 1) as f32 * ROW_STEP
    }
}

pub(super) fn stacked_divider_y(card_top: f32, after_row: usize) -> f32 {
    card_top + PAD_Y + 52. + after_row as f32 * ROW_STEP
}

fn close_behavior_desc(tray: bool, exit: bool) -> &'static str {
    if tray {
        "关闭后隐藏到系统托盘，音乐继续播放"
    } else if exit {
        "关闭后停止播放，并退出播放器和后台服务"
    } else {
        "每次关闭时询问要隐藏到托盘还是退出"
    }
}

fn update_status_text(message: &str, version: &str) -> String {
    if !message.is_empty() {
        message.to_owned()
    } else {
        format!("当前版本 v{version} · 点击「检查更新」获取最新发行版")
    }
}

fn update_notes_text(notes: &str) -> &str {
    if !notes.is_empty() {
        notes
    } else {
        "本地播放无需联网。在线音乐平台由你在插件中心按需安装和管理。"
    }
}

fn desktop_style_desc(style: crate::shell::DesktopLyricsStyle) -> &'static str {
    match style {
        crate::shell::DesktopLyricsStyle::Classic => {
            "居中单/双行逐字高亮与自适应对比度，支持拖拽与锁定穿透"
        }
        crate::shell::DesktopLyricsStyle::LeftFisheye => {
            "左侧对齐的圆柱透视堆叠与弹性切行，长句自动智能分词断行"
        }
    }
}

fn animation_fps_desc(mode: crate::gpu::AnimationFps) -> &'static str {
    match mode {
        crate::gpu::AnimationFps::Fps60 => "60 Hz 省电模式 · 核显与续航推荐",
        crate::gpu::AnimationFps::Fps120 => "120 Hz 均衡推荐 · 165 Hz 及以下原生同步，180 Hz+ 限顶约 120 Hz",
        crate::gpu::AnimationFps::Native => "跟随屏幕原生刷新率 · 最高 240 Hz 极致顺滑",
    }
}

fn runtime_channel_text(lab: bool) -> &'static str {
    if lab {
        "Windows x64 原生测试通道（独立曲库与插件目录）"
    } else {
        "Windows x64 原生正式通道（自动保留旧版曲库原件）"
    }
}

impl Scene {
    fn settings_pill(
        &mut self,
        m: &mut Model,
        r: Rect,
        text: &str,
        cmd: Cmd,
        active: bool,
        disabled: bool,
    ) -> Result<()> {
        if !visible_in_viewport(r.top, r.bottom, self.h) {
            return Ok(());
        }
        if disabled {
            let c = ink(m);
            self.p.fill(
                r,
                (r.bottom - r.top) * 0.5,
                c,
                if active { 0.14 } else { 0.05 },
            );
            return self.p.text(text, r, 12.5, Center, c, 0.48);
        }
        if active {
            primary(&self.p, m, r, text, cmd)
        } else {
            self.material_button(m, r, text, cmd, Variant::Standalone)
        }
    }

    pub(super) fn draw_section_title(&self, m: &Model, top: f32, title: &str) -> Result<()> {
        if visible_in_viewport(top, top + 24., self.h) {
            let w = (self.w - X - 36.).max(320.);
            self.p
                .text(title, rect(X, top, w, 24.), 18., Bold, ink(m), 0.95)?;
        }
        Ok(())
    }

    pub(super) fn draw_card_divider(&self, m: &Model, ix: f32, iw: f32, y: f32) {
        if visible_in_viewport(y, y + 1., self.h) {
            self.p.fill(
                rect(ix, y, iw, 0.7),
                0.,
                ink(m),
                if m.light { 0.04 } else { 0.08 },
            );
        }
    }

    fn draw_row_copy(
        &self,
        m: &Model,
        x: f32,
        y: f32,
        w: f32,
        title: &str,
        desc: &str,
    ) -> Result<()> {
        let c = ink(m);
        self.p
            .text(title, rect(x, y, w, 19.), 14.5, Bold, c, 0.95)?;
        self.p
            .text(desc, rect(x, y + 20., w, 17.), 12., Text, c, 0.62)
    }

    pub(super) fn settings_pills_row<const N: usize>(
        &mut self,
        m: &mut Model,
        bounds: (f32, f32, f32, f32),
        title: &str,
        desc: &str,
        size: (f32, f32),
        items: [(&str, Cmd, bool); N],
    ) -> Result<()> {
        let (ix, ir, y, rh) = bounds;
        let (pill_h, pad) = size;
        if !visible_in_viewport(y, y + rh, self.h) {
            return Ok(());
        }
        let widths = items.map(|(label, _, _)| pill_width(label, pad));
        let (rects, left_edge) = right_pills(ir, y + (rh - pill_h) * 0.5, pill_h, 8., widths);
        self.draw_row_copy(m, ix, y, (left_edge - ix - 16.).max(0.), title, desc)?;
        for (r, (text, cmd, active)) in rects.into_iter().zip(items) {
            self.settings_pill(m, r, text, cmd, active, false)?;
        }
        Ok(())
    }

    fn settings_general(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        self.draw_section_title(m, top, "常规与播放")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(5);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        water_card(&self.p, m, rect(X, card_top, w, card_h), CARD_RADIUS)?;

        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 0), 38.),
            "外观主题",
            "也可以点击窗口右上角的太阳或月亮图标切换外观",
            (30., 28.),
            [(
                if m.light {
                    "切换到深色"
                } else {
                    "切换到浅色"
                },
                Cmd::Theme,
                false,
            )],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 0));
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 1), ROW_H),
            "优先播放音质",
            "各平台默认播放最高可用音质，所选档位不可用时自动降级",
            (30., 28.),
            [("按平台设置", Cmd::Go(Page::Sources), false)],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 1));
        let (tray, exit) = (m.shell.prefs.tray, m.shell.prefs.exit);
        let close_mode = if tray {
            1
        } else if exit {
            2
        } else {
            0
        };
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 2), ROW_H),
            "关闭主窗口时",
            close_behavior_desc(tray, exit),
            (28., 26.),
            [
                ("每次询问", Cmd::Policy(0), close_mode == 0),
                ("最小化到托盘", Cmd::Policy(1), close_mode == 1),
                ("直接退出", Cmd::Policy(2), close_mode == 2),
            ],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 2));
        let desktop = m.shell.prefs.desktop;
        let lyrics_desc = if desktop {
            "歌词窗口已开启，可从托盘菜单锁定或解锁"
        } else {
            "在其他窗口上方同步显示当前歌词"
        };
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 3), ROW_H),
            "桌面悬浮歌词",
            lyrics_desc,
            (30., 28.),
            [(
                if desktop {
                    "关闭桌面歌词"
                } else {
                    "开启桌面歌词"
                },
                Cmd::Desktop,
                desktop,
            )],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 3));
        let style = m.shell.prefs.desktop_style;
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 4), ROW_H),
            "桌面歌词样式",
            desktop_style_desc(style),
            (28., 24.),
            [
                (
                    "经典居中",
                    Cmd::DesktopStyle(crate::shell::DesktopLyricsStyle::Classic),
                    style == crate::shell::DesktopLyricsStyle::Classic,
                ),
                (
                    "左侧鱼眼",
                    Cmd::DesktopStyle(crate::shell::DesktopLyricsStyle::LeftFisheye),
                    style == crate::shell::DesktopLyricsStyle::LeftFisheye,
                ),
            ],
        )?;

        Ok(card_top + card_h + SECTION_GAP)
    }

    fn settings_about(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + ABOUT_PAD_X, w - ABOUT_PAD_X * 2.);
        let ir = ix + iw;
        let c = ink(m);
        let badge_a = if m.light { 0.045 } else { 0.086 };
        let inset_a = if m.light { 0.035 } else { 0.07 };

        self.draw_section_title(m, top, "关于与更新")?;
        let card_top = top + SECTION_HEAD_H;
        if !visible_in_viewport(card_top, card_top + ABOUT_CARD_H, self.h) {
            return Ok(card_top + ABOUT_CARD_H + SECTION_GAP);
        }
        water_card(&self.p, m, rect(X, card_top, w, ABOUT_CARD_H), CARD_RADIUS)?;

        let y0 = card_top + ABOUT_PAD_Y;
        let busy = m.online.release.busy;
        let action = m.online.release.action();
        let refresh = "刷新音源配置";
        if visible_in_viewport(y0, y0 + 46., self.h) {
            let (rects, left_edge) = right_pills(
                ir,
                y0 + 7.,
                32.,
                8.,
                [pill_width(action, 32.), pill_width(refresh, 28.)],
            );
            self.p.brand(rect(ix, y0, 46., 46.), m.light, true)?;
            self.p.text(
                "Coda-Omni",
                rect(ix + 60., y0 + 2., 112., 24.),
                20.,
                Bold,
                c,
                0.95,
            )?;
            let ver = format!("v{}", crate::product::VERSION);
            let vr = rect(
                ix + 176.,
                y0 + 4.,
                pill_width(&ver, 16.).clamp(48., 92.),
                20.,
            );
            if vr.right < left_edge - 12. {
                self.p.fill(vr, 8., c, badge_a);
                self.p.text(&ver, vr, 11.5, CenterBold, c, 0.62)?;
            }
            let sub = if crate::product::LAB {
                "Windows x64 原生测试版 · PolyForm Noncommercial 1.0.0"
            } else {
                "Windows x64 原生客户端 · PolyForm Noncommercial 1.0.0"
            };
            let sw = (left_edge - (ix + 60.) - 14.).max(0.);
            self.p
                .text(sub, rect(ix + 60., y0 + 28., sw, 18.), 12., Text, c, 0.62)?;
            self.settings_pill(m, rects[0], action, Cmd::DesktopUpdate(false), true, busy)?;
            self.settings_pill(m, rects[1], refresh, Cmd::DesktopUpdate(true), false, busy)?;
        }

        let box_y = y0 + 62.;
        if visible_in_viewport(box_y, box_y + 44., self.h) {
            let status_box = rect(ix, box_y, iw, 44.);
            self.p.fill(status_box, 14., c, inset_a);
            if !m.light {
                self.p.edge(status_box, 14., 0xffffff, 0.05);
            }
            let status = update_status_text(&m.online.release.message, crate::product::VERSION);
            let tag = if busy {
                "处理中…".into()
            } else {
                format!("v{}", crate::product::VERSION)
            };
            let tag_w = pill_width(&tag, 12.).clamp(52., 96.);
            self.p.text(
                &status,
                rect(ix + 14., box_y, (iw - tag_w - 32.).max(0.), 44.),
                13.,
                Text,
                c,
                0.90,
            )?;
            self.p.text(
                &tag,
                rect(ir - 14. - tag_w, box_y, tag_w, 44.),
                12.,
                CenterBold,
                c,
                0.62,
            )?;
        }

        let notes_y = box_y + 58.;
        if visible_in_viewport(notes_y, notes_y + 40., self.h) {
            let notes = update_notes_text(&m.online.release.notes);
            self.p
                .wrapped(notes, rect(ix, notes_y, iw, 40.), 12.5, c, 0.62)?;
        }

        let div_y = notes_y + 54.;
        self.draw_card_divider(m, ix, iw, div_y);
        let foot_y = div_y + 13.;
        if visible_in_viewport(foot_y, foot_y + 20., self.h) {
            label(
                &self.p,
                m,
                rect(ir - 86., foot_y - 5., 86., 30.),
                "发行页面",
                Cmd::ReleaseNotes,
            )?;
            self.p
                .text("运行通道", rect(ix, foot_y, 64., 20.), 12., Text, c, 0.45)?;
            self.p.text(
                runtime_channel_text(crate::product::LAB),
                rect(ix + 64., foot_y, (iw - 160.).max(0.), 20.),
                12.,
                Text,
                c,
                0.62,
            )?;
        }

        Ok(card_top + ABOUT_CARD_H + SECTION_GAP)
    }

    fn settings_preferences(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;
        let c = ink(m);

        self.draw_section_title(m, top, "更多偏好与窗口行为")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(6);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        water_card(&self.p, m, rect(X, card_top, w, card_h), CARD_RADIUS)?;

        let rows = [
            (
                "主窗口置顶",
                "保持播放器主窗口始终悬浮在其他应用窗口最前端",
                m.shell.prefs.pinned,
                Cmd::Pin,
            ),
            (
                "全局快捷键",
                "Ctrl + Alt + 空格 / ← / →，在后台快速控制播放与切换曲目",
                m.shell.prefs.hotkeys,
                Cmd::Preferences(1),
            ),
            (
                "紧凑歌曲列表",
                "缩小歌曲行高以在当前窗口内展示更多曲目",
                m.shell.prefs.compact,
                Cmd::Preferences(2),
            ),
            (
                "显示翻译与音译",
                "在支持双语或罗马音的歌词中同步显示翻译与音译",
                m.shell.prefs.show_lyrics,
                Cmd::Preferences(3),
            ),
            (
                "节能玻璃模式",
                "以轻量磨砂替代多通道实时折射模糊，适合核显、低配电脑与电池续航场景",
                m.shell.prefs.eco_glass,
                Cmd::Preferences(4),
            ),
        ];
        for (i, (title, desc, value, cmd)) in rows.into_iter().enumerate() {
            if i > 0 {
                self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, i - 1));
            }
            let (ry, rh) = (stacked_row_y(card_top, i), if i == 0 { 38. } else { ROW_H });
            if !visible_in_viewport(ry, ry + rh, self.h) {
                continue;
            }
            let hit = rect(ix - 8., ry - 6., iw + 16., rh + 12.);
            if inside(hit, m.cursor.0, m.cursor.1) {
                self.p
                    .fill(hit, 10., c, if m.light { 0.035 } else { 0.055 });
            }
            self.draw_row_copy(m, ix, ry, (iw - 62.).max(0.), title, desc)?;
            let sy = ry + (rh - 24.) * 0.5;
            self.p.fill(
                rect(ir - 44., sy, 44., 24.),
                12.,
                if value { 0x34b866 } else { c },
                if value { 1. } else { 0.17 },
            );
            self.p.fill(
                rect(ir - if value { 22. } else { 42. }, sy + 2., 20., 20.),
                10.,
                0xffffff,
                1.,
            );
            m.register(hit, Action::Do(cmd));
        }

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 4));
        let fps = m.shell.prefs.animation_fps;
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 5), ROW_H),
            "动画帧率",
            animation_fps_desc(fps),
            (28., 24.),
            [
                (
                    "60 Hz",
                    Cmd::AnimationFps(crate::gpu::AnimationFps::Fps60),
                    fps == crate::gpu::AnimationFps::Fps60,
                ),
                (
                    "120 Hz",
                    Cmd::AnimationFps(crate::gpu::AnimationFps::Fps120),
                    fps == crate::gpu::AnimationFps::Fps120,
                ),
                (
                    "跟随屏幕原生",
                    Cmd::AnimationFps(crate::gpu::AnimationFps::Native),
                    fps == crate::gpu::AnimationFps::Native,
                ),
            ],
        )?;

        Ok(card_top + card_h + SECTION_GAP)
    }

    fn settings_tools(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        self.draw_section_title(m, top, "快捷工具与资料管理")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(3);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + 96.);
        }
        water_card(&self.p, m, rect(X, card_top, w, card_h), CARD_RADIUS)?;

        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 0), 38.),
            "播放与窗口快捷操作",
            "Ctrl + O 导入音乐 · Ctrl + K 搜索 · 空格 播放/暂停 · Esc 返回",
            (28., 24.),
            [
                ("定时关闭", Cmd::Pop(Panel::Sleep), false),
                ("隐藏到托盘", Cmd::Tray, false),
                ("插件中心", Cmd::Go(Page::Sources), false),
                ("专辑墙", Cmd::Go(Page::Wall), false),
            ],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 0));
        let migrate_desc = if !m.media.status.is_empty() {
            m.media.status.clone()
        } else if crate::product::LAB {
            "测试版使用独立曲库与插件目录。".into()
        } else {
            "升级后会保留旧版曲库原件。手动导入仅适用于空白资料库。".into()
        };
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 1), ROW_H),
            "旧版资料迁移",
            &migrate_desc,
            (30., 26.),
            [("从旧版目录导入资料", Cmd::Migrate, false)],
        )?;

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 1));
        self.settings_pills_row(
            m,
            (ix, ir, stacked_row_y(card_top, 2), ROW_H),
            "收藏快照",
            "使用本机桥接服务，快照不含本地文件路径或登录凭据。",
            (30., 26.),
            [
                ("写入快照", Cmd::Sync(true), false),
                ("合并快照", Cmd::Sync(false), false),
            ],
        )?;

        Ok(card_top + card_h + 96.)
    }

    pub(super) fn settings(&mut self, m: &mut Model, mut t: f32) -> Result<f32> {
        t = self.settings_general(m, t)?;
        t = self.settings_audio_cache(m, t)?;
        t = self.proxy_settings(m, t)?;
        t = self.settings_diagnostics(m, t)?;
        t = self.settings_about(m, t)?;
        t = self.settings_preferences(m, t)?;
        self.settings_tools(m, t)
    }
}

#[cfg(test)]
#[path = "settings_tests.rs"]
mod tests;
