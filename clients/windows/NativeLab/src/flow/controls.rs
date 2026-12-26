// 封面流底部标题与元信息切换动画，以及四键胶囊控制栏的 BackEase 微动效绘制。
use super::motion::{cubic_ease_out, ButtonPose};
use crate::{
    glass::{self, Variant},
    interactions::scaled,
    model::{Action, Model},
    paint::{
        inside, rect,
        Font::{Center, CenterBold, Icon},
        Rect,
    },
    shell::Cmd,
    view::Scene,
};
use windows::core::Result;

#[derive(Clone, Copy, Debug)]
pub(super) struct ControlLayout {
    pub(super) prev: Rect,
    pub(super) play: Rect,
    pub(super) flip: Rect,
    pub(super) next: Rect,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PageLayout {
    pub(super) stage: Rect,
    pub(super) title: Rect,
    pub(super) meta: Rect,
    pub(super) controls: ControlLayout,
}

pub(super) fn control_layout(cx: f32, y: f32) -> ControlLayout {
    ControlLayout {
        prev: rect(cx - 159., y, 34., 34.),
        play: rect(cx - 115., y, 115., 34.),
        flip: rect(cx + 10., y, 105., 34.),
        next: rect(cx + 125., y, 34., 34.),
    }
}

pub(super) fn page_layout(w: f32, h: f32) -> PageLayout {
    let width = (w - 240.).max(1.);
    let cx = 240. + width * 0.5;
    let text_w = (width - 40.).min(520.);
    PageLayout {
        stage: rect(240., 0., width, (h - 192.).max(128.)),
        title: rect(cx - text_w * 0.5, h - 200., text_w, 28.),
        meta: rect(cx - text_w * 0.5, h - 168., text_w, 18.),
        controls: control_layout(cx, h - 138.),
    }
}

pub(super) fn flip_button_label(flipped: bool) -> &'static str {
    if flipped {
        "返回封面"
    } else {
        "翻转曲目"
    }
}

fn shift_x(r: Rect, dx: f32) -> Rect {
    Rect {
        left: r.left + dx,
        right: r.right + dx,
        ..r
    }
}

impl Scene {
    pub(super) fn draw_flow_meta(
        &self,
        m: &Model,
        layout: PageLayout,
        active: usize,
        count: usize,
        c: u32,
    ) -> Result<()> {
        let card = &m.shell.flow.items[active];
        let meta = card.meta_line(active, count);
        let swap = &m.shell.flow.motion.text;
        if swap.active() {
            let eased = cubic_ease_out(swap.progress);
            let out_alpha = (1. - swap.progress).powi(2);
            let out_dx = -14. * swap.direction * eased;
            let in_dx = 14. * swap.direction * (1. - eased);
            if out_alpha > 0.01 && !swap.old_title.is_empty() {
                self.p.text(
                    &swap.old_title,
                    shift_x(layout.title, out_dx),
                    20.,
                    CenterBold,
                    c,
                    0.96 * out_alpha,
                )?;
                self.p.text(
                    &swap.old_meta,
                    shift_x(layout.meta, out_dx * 0.75),
                    12.5,
                    Center,
                    c,
                    0.58 * out_alpha,
                )?;
            }
            self.p.text(
                &card.title,
                shift_x(layout.title, in_dx),
                20.,
                CenterBold,
                c,
                0.96 * eased,
            )?;
            self.p.text(
                &meta,
                shift_x(layout.meta, in_dx * 0.75),
                12.5,
                Center,
                c,
                0.58 * eased,
            )?;
        } else {
            self.p
                .text(&card.title, layout.title, 20., CenterBold, c, 0.96)?;
            self.p.text(&meta, layout.meta, 12.5, Center, c, 0.58)?;
        }
        Ok(())
    }

    pub(super) fn draw_flow_controls(
        &mut self,
        m: &mut Model,
        controls: ControlLayout,
        flipped: bool,
    ) -> Result<()> {
        let prev_act = Action::Do(Cmd::Flow(-1));
        let play_act = Action::Do(Cmd::FlowPlay);
        let flip_cmd = if flipped { Cmd::Dismiss } else { Cmd::Flow(0) };
        let flip_act = Action::Do(flip_cmd);
        let next_act = Action::Do(Cmd::Flow(1));

        let interactive = !m.shell.flow.dragging;
        let state = |r: Rect, act: Action| {
            if !interactive {
                (false, false)
            } else {
                let over = inside(r, m.cursor.0, m.cursor.1);
                (over, over && m.pressed(act))
            }
        };
        m.shell.flow.motion.sync_buttons([
            state(controls.prev, prev_act),
            state(controls.play, play_act),
            state(controls.flip, flip_act),
            state(controls.next, next_act),
        ]);
        let poses: [ButtonPose; 4] = [
            m.shell.flow.motion.buttons[0].pose(false),
            m.shell.flow.motion.buttons[1].pose(true),
            m.shell.flow.motion.buttons[2].pose(false),
            m.shell.flow.motion.buttons[3].pose(false),
        ];

        let (glass_fg, glass_a) = glass::ink(m.light, false);

        // 左侧上一张圆形液态玻璃按钮
        let prev_face = scaled(controls.prev, poses[0].scale, poses[0].dy);
        self.gpu.surface(
            prev_face,
            17. * poses[0].scale,
            m.light,
            poses[0].opacity,
            Variant::Standalone,
            poses[0].glow,
        )?;
        self.p.text(
            "\u{e76b}",
            prev_face,
            14. * poses[0].scale,
            Icon,
            glass_fg,
            glass_a * poses[0].opacity,
        )?;
        m.register(controls.prev, prev_act);

        // 中央主按钮：对齐 PrimaryPillButtonStyle（高对比铂银/曜石胶囊 + BackEase 微弹）
        let play_face = scaled(controls.play, poses[1].scale, poses[1].dy);
        let (play_bg, play_fg) = if m.light {
            (0x141518, 0xffffff)
        } else {
            (0xf4f5f8, 0x0e0f12)
        };
        self.p
            .fill(play_face, 17. * poses[1].scale, play_bg, poses[1].opacity);
        if !m.light {
            self.p.edge(
                play_face,
                17. * poses[1].scale,
                0xffffff,
                0.08 * poses[1].opacity,
            );
        }
        let ps = poses[1].scale;
        let play_h = play_face.bottom - play_face.top;
        self.p.text(
            "\u{e768}",
            rect(play_face.left + 19. * ps, play_face.top, 13. * ps, play_h),
            12. * ps,
            Icon,
            play_fg,
            poses[1].opacity,
        )?;
        self.p.text(
            "播放全部",
            rect(
                play_face.left + 35. * ps,
                play_face.top,
                play_face.right - play_face.left - 44. * ps,
                play_h,
            ),
            13. * ps,
            CenterBold,
            play_fg,
            poses[1].opacity,
        )?;
        m.register(controls.play, play_act);

        // 翻转曲目液态玻璃胶囊按钮
        let flip_face = scaled(controls.flip, poses[2].scale, poses[2].dy);
        let fs = poses[2].scale;
        let flip_h = flip_face.bottom - flip_face.top;
        self.gpu.surface(
            flip_face,
            17. * fs,
            m.light,
            poses[2].opacity,
            Variant::Standalone,
            poses[2].glow,
        )?;
        if flipped {
            self.p.text(
                flip_button_label(true),
                flip_face,
                13. * fs,
                Center,
                glass_fg,
                glass_a * poses[2].opacity,
            )?;
        } else {
            self.p.text(
                "\u{e72c}",
                rect(flip_face.left + 14. * fs, flip_face.top, 14. * fs, flip_h),
                11.5 * fs,
                Icon,
                glass_fg,
                glass_a * poses[2].opacity,
            )?;
            self.p.text(
                flip_button_label(false),
                rect(
                    flip_face.left + 30. * fs,
                    flip_face.top,
                    flip_face.right - flip_face.left - 38. * fs,
                    flip_h,
                ),
                13. * fs,
                Center,
                glass_fg,
                glass_a * poses[2].opacity,
            )?;
        }
        m.register(controls.flip, flip_act);

        // 右侧下一张圆形液态玻璃按钮
        let next_face = scaled(controls.next, poses[3].scale, poses[3].dy);
        self.gpu.surface(
            next_face,
            17. * poses[3].scale,
            m.light,
            poses[3].opacity,
            Variant::Standalone,
            poses[3].glow,
        )?;
        self.p.text(
            "\u{e76c}",
            next_face,
            14. * poses[3].scale,
            Icon,
            glass_fg,
            glass_a * poses[3].opacity,
        )?;
        m.register(controls.next, next_act);
        Ok(())
    }
}
