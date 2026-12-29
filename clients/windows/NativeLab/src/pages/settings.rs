// 唱片内页设置：常规与播放、网络与代理、关于与更新及原生偏好与资料管理。
#[cfg(test)]
use super::settings_extra::desktop_style_desc;
use super::*;
mod appearance;
mod themes;
use crate::proxy::{pill_width, right_pills};

pub(super) const CARD_RADIUS: f32 = 16.;
pub(super) const PAD_X: f32 = 20.;

pub(super) const ROW_H: f32 = 37.;
const ROW_STEP: f32 = 48.;
pub(super) const SECTION_HEAD_H: f32 = 31.;
pub(super) const SECTION_GAP: f32 = 24.;
const ABOUT_PAD_X: f32 = 24.;
const ABOUT_PAD_Y: f32 = 22.;
const ABOUT_CARD_H: f32 = 251.;

pub(super) fn visible_in_viewport(top: f32, bottom: f32, view_h: f32) -> bool {
    bottom > 0. && top < view_h
}

pub(super) fn stacked_card_height(rows: usize) -> f32 {
    rows as f32 * ROW_STEP
}
pub(super) fn stacked_row_y(card_top: f32, index: usize) -> f32 {
    card_top + index as f32 * ROW_STEP + (ROW_STEP - ROW_H) * 0.5
}
pub(super) fn stacked_divider_y(card_top: f32, index: usize) -> f32 {
    card_top + (index + 1) as f32 * ROW_STEP
}
#[cfg(test)]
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

fn animation_fps_desc(mode: crate::gpu::AnimationFps) -> &'static str {
    match mode {
        crate::gpu::AnimationFps::Fps60 => "60 Hz 省电模式 · 核显与续航推荐",
        crate::gpu::AnimationFps::Fps120 => {
            "120 Hz 均衡推荐 · 165 Hz 及以下原生同步，180 Hz+ 限顶约 120 Hz"
        }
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
        self.index_action(m, r, text, cmd, active, disabled)
    }

    pub(super) fn draw_card_divider(&self, m: &Model, ix: f32, iw: f32, y: f32) {
        if visible_in_viewport(y, y + 1., self.h) {
            self.p.fill(
                rect(ix, y, iw, 0.5),
                0.,
                ink(m),
                if m.light { 0.065 } else { 0.075 },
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

    fn settings_about(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + ABOUT_PAD_X, w - ABOUT_PAD_X * 2.);
        let ir = ix + iw;
        let c = ink(m);
        let badge_a = if m.light { 0.045 } else { 0.086 };
        let inset_a = if m.light { 0.035 } else { 0.07 };

        self.group_title(m, top, 6, "关于与更新", crate::product::VERSION)?;
        let card_top = top + SECTION_HEAD_H;
        if !visible_in_viewport(card_top, card_top + ABOUT_CARD_H, self.h) {
            return Ok(card_top + ABOUT_CARD_H + SECTION_GAP);
        }
        self.p.fill(
            rect(X, card_top, w, ABOUT_CARD_H),
            CARD_RADIUS,
            index::paper(m),
            1.,
        );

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
            self.settings_pill(m, rects[0], action, Cmd::DesktopUpdate(false), false, busy)?;
            self.settings_pill(
                m,
                rects[1],
                refresh,
                Cmd::DesktopUpdate(true),
                false,
                m.online.release.refresh_busy,
            )?;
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
            self.index_action(
                m,
                rect(ir - 86., foot_y - 5., 86., 30.),
                "发行页面",
                Cmd::ReleaseNotes,
                false,
                false,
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
        self.group_title(m, top, 7, "更多偏好与窗口行为", "")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(6);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + SECTION_GAP);
        }
        self.p.fill(
            rect(X, card_top, w, card_h),
            CARD_RADIUS,
            index::paper(m),
            1.,
        );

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
            self.draw_row_copy(m, ix, ry, iw - 62., title, desc)?;
            self.index_toggle(m, rect(ix, ry - 4., iw, 45.), value, cmd)?;
        }

        self.draw_card_divider(m, ix, iw, stacked_divider_y(card_top, 4));
        let fps = m.shell.prefs.animation_fps;
        let y = stacked_row_y(card_top, 5);
        let width = (iw - 120.).min(315.);
        self.draw_row_copy(
            m,
            ix,
            y,
            iw - width - 14.,
            "动画帧率",
            animation_fps_desc(fps),
        )?;
        use crate::gpu::AnimationFps::*;
        self.segment(
            m,
            rect(ir - width, y + 2.5, width, 32.),
            &[
                ("60 Hz", Cmd::AnimationFps(Fps60), fps == Fps60),
                ("120 Hz", Cmd::AnimationFps(Fps120), fps == Fps120),
                ("跟随屏幕", Cmd::AnimationFps(Native), fps == Native),
            ],
            false,
        )?;
        Ok(card_top + card_h + SECTION_GAP)
    }

    fn settings_tools(&mut self, m: &mut Model, top: f32) -> Result<f32> {
        let w = (self.w - X - 36.).max(320.);
        let (ix, iw) = (X + PAD_X, w - PAD_X * 2.);
        let ir = ix + iw;

        self.group_title(m, top, 8, "快捷工具与资料管理", "")?;
        let card_top = top + SECTION_HEAD_H;
        let card_h = stacked_card_height(3);
        if !visible_in_viewport(card_top, card_top + card_h, self.h) {
            return Ok(card_top + card_h + 96.);
        }
        self.p.fill(
            rect(X, card_top, w, card_h),
            CARD_RADIUS,
            index::paper(m),
            1.,
        );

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
        self.index_title(m, t, "设置")?;
        t = self.settings_appearance(m, t + 52.)?;
        t = self.settings_lyric_themes(m, t)?;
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
