// 界面悬停、播放条、音量与弹层过渡动画状态步进。
use super::{Model, Panel};
use crate::{
    model::{Action, Page},
    paint::inside,
};

impl Model {
    pub fn update_surface_animation(&mut self, dt: f32) -> bool {
        let mut dirty = self.scroll_frame(dt) | self.motion_tick(dt);
        let hovering = self.hit(self.cursor.0, self.cursor.1);
        let seek = self.pressed(Action::Seek);
        let volume = self.pressed(Action::Volume);
        let chrome_free = self.shell.panel.is_none() || crate::stage::inline_panel(self).is_some();
        let s = &mut self.shell;
        s.detail_tools.step(
            self.page == Page::Remote
                && !self.stage.open
                && s.panel.is_none()
                && s.detail_zone
                    .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1)),
            dt,
            0.18,
            0.16,
        );
        let hovered = s
            .bar
            .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1))
            && !self.stage.open
            && s.panel.is_none();
        if s.area
            .is_some_and(|r| inside(r, self.cursor.0, self.cursor.1))
            && chrome_free
        {
            s.grace = 0.19;
        } else {
            s.grace = (s.grace - dt).max(0.);
        }
        s.chrome.spring(s.grace > 0., dt, 0.27, 0.18, 0.24);
        s.lift.step(hovered, dt, 0.26, 0.22);
        s.glow.step(hovered, dt, 0.24, 0.22);
        s.thumb
            .step(hovering == Some(Action::Seek) || seek, dt, 0.18, 0.22);
        s.scrub.step(
            !self.stage.open && (hovering == Some(Action::Seek) || seek),
            dt,
            0.2,
            0.21,
        );
        s.stretch.step(seek, dt, 0.18, 0.22);
        s.volume
            .step(volume || hovering == Some(Action::Volume), dt, 0.18, 0.22);
        s.expansion.step(volume, dt, 0.18, 0.22);
        let shown = s.panel.is_some() && !s.leaving;
        if s.panel == Some(Panel::Volume) {
            s.fade.step(shown, dt, 0.14, 0.105);
            s.slide.spring(shown, dt, 0.25, 0.175, 0.18);
        } else if matches!(
            s.panel,
            Some(
                Panel::ScaleMenu
                    | Panel::PlatformActions
                    | Panel::PlatformQuality
                    | Panel::ClearCache
                    | Panel::Logout(_)
                    | Panel::RemovePlugin(_)
                    | Panel::Qr
            )
        ) {
            s.fade.step(shown, dt, 0.24, 0.18);
            s.slide.step(shown, dt, 0.24, 0.18);
        } else if s.panel == Some(Panel::Flip) {
            s.fade.step(shown, dt, 0.22, 0.18);
            s.slide.step(shown, dt, 0.26, 0.18);
        } else {
            s.fade.step(shown, dt, 0.19, 0.155);
            let amp = match s.panel {
                Some(Panel::Sources) => 0.24,
                Some(Panel::Quality) => 0.34,
                _ => 0.,
            };
            s.slide.spring(shown, dt, 0.23, 0.155, amp);
        }
        if s.leaving && s.fade.v == 0. && s.slide.v == 0. {
            if matches!(self.page, Page::Settings | Page::Sources) {
                s.focus = s.index.restore_focus.take();
            }
            s.panel = None;
            s.platform_anchor = None;
            s.track_menu_anchor = None;
            s.track_menu_rect = None;
            s.track_menu_hotspot_base = None;
            s.editing_source = None;
            s.leaving = false;
            dirty = true;
        }
        s.droplet.tick(dt);
        s.ttl = (s.ttl - dt).max(0.);
        s.flow.tick(dt);
        dirty
    }
}
