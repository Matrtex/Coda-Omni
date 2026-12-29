// 处理按压捕获、滚动条与横排拖动、滚轮和舞台手势。
use super::*;
impl Model {
    pub fn pressed(&self, a: Action) -> bool {
        self.press.as_ref().is_some_and(|p| p.action == a)
    }
    pub fn captured(&self) -> bool {
        self.press.is_some() || self.mosaic.holding_hot()
    }
    pub fn down(&mut self, x: f32, y: f32) {
        self.cursor = (x, y);
        if self
            .shell
            .panel
            .is_some_and(crate::shell::Panel::is_context_menu)
            && !self.track_menu_contains(x, y)
        {
            self.dismiss_track_menu_now();
        }
        if let Some(action) = self.hit(x, y) {
            if !matches!(action, Action::Do(crate::shell::Cmd::Scrollbar(_))) {
                self.press_carousel(x, y);
            }
            let wall = self.page == Page::Wall
                && !self.stage.open
                && x >= 240.
                && matches!(
                    action,
                    Action::Pan | Action::Select(_) | Action::WallAlbum(_)
                );
            if wall && self.wave.is_some() {
                return;
            }
            let stop_only = wall && self.velocity.0.hypot(self.velocity.1) > 100.;
            if wall {
                self.mosaic.glide.start(x, y);
                self.velocity = (0., 0.);
            }
            self.press = Some(Input {
                action,
                origin: (x, y),
                last: (x, y),
                at: Instant::now(),
                dragging: false,
                distance: 0.,
                wall,
                stop_only,
            });
            match action {
                Action::Do(crate::shell::Cmd::SourceHandle(i)) => self.begin_source_drag(i,y),
                Action::Seek => {
                    self.seek = self
                        .hotspots
                        .iter()
                        .rev()
                        .find(|(_, a)| *a == Action::Seek)
                        .map(|(r, _)| *r);
                    self.scrub(x);
                }
                Action::Lyric(_) | Action::Do(crate::shell::Cmd::LyricArea) => {
                    self.lyrics.start_drag(y)
                }
                Action::Volume => self.volume(x, y),
                _ => {}
            }
        }
    }
    pub fn pointer(&mut self, x: f32, y: f32) -> bool {
        let old = self.cursor;
        let near_old = self.shell.scrolling.near(old.0);
        let near_new = self.shell.scrolling.near(x);
        let scroll_edge = near_old != near_new
            || (near_new && ((old.1 >= 51.) != (y >= 51.)
                || self
                    .shell
                    .scrolling
                    .bars
                    .iter()
                    .any(|b| b.opacity.v < 0.999)));
        let prev = self.hit_slot(old.0, old.1);
        let tool_edge = self
            .shell
            .detail_zone
            .is_some_and(|r| inside(r, x, y) != inside(r, old.0, old.1));
        let bar_edge = self
            .shell
            .bar
            .is_some_and(|r| inside(r, x, y) != inside(r, old.0, old.1));
        let area_edge = self
            .shell
            .area
            .is_some_and(|r| inside(r, x, y) != inside(r, old.0, old.1));
        let micro_edge = self.shell.micro.hover_target_changed(old, (x, y));
        let badge = crate::paint::rect(152., 18., 74., 25.);
        let badge_edge = self.online.update_count() > 0
            && inside(badge, x, y) != inside(badge, old.0, old.1);
        self.cursor = (x, y);
        if self.shell.index.drag.is_some(){ self.preview_source_drag(y);return true; }
        let Some(p) = &mut self.press else {
            if self.page == Page::Wall && self.wave.is_none() && !self.stage.open {
                self.mosaic
                    .glide
                    .hover(matches!(self.hit(x, y), Some(Action::WallAlbum(_))));
                return true;
            }
            return scroll_edge
                || tool_edge
                || bar_edge
                || area_edge
                || micro_edge
                || badge_edge
                || (self.page == Page::Flow && self.shell.panel.is_none() && !self.stage.open)
                || prev != self.hit_slot(x, y);
        };
        p.dragging |= self.shell.carousels.drag(x, y);
        let dt = p.at.elapsed().as_secs_f32().max(0.001);
        let (dx, dy) = (x - p.last.0, y - p.last.1);
        if matches!(p.action, Action::Seek | Action::Volume) {
            self.shell.micro.strength = (dx.hypot(dy) / dt / 1100.).min(1.);
        }
        p.at = Instant::now();
        p.last = (x, y);
        let travel = y - p.origin.1;
        p.distance += dx.hypot(dy);
        p.dragging |= if p.wall {
            p.distance >= 7.
        } else if matches!(
            p.action,
            Action::Lyric(_) | Action::Do(crate::shell::Cmd::LyricArea)
        ) {
            travel.abs() >= 5.
        } else {
            travel.abs().max((x - p.origin.0).abs()) >= 6.
        };
        match p.action {
            Action::Do(crate::shell::Cmd::Scrollbar(side)) => {
                if let Some(bar) = self.shell.scrollbars[side as usize] {
                    let value = if side {
                        self.shell.side_offset
                    } else {
                        self.scroll
                    };
                    let goal = (value + dy / bar.travel * bar.limit).clamp(0., bar.limit);
                    if side {
                        self.shell.scrolling.side_target = None;
                        self.shell.scrolling.side = Default::default();
                        self.shell.side_offset = goal;
                    } else {
                        self.shell.scrolling.main = Default::default();
                        self.target = goal;
                        self.scroll = goal;
                        self.shell.carousels.tick(0., true);
                    }
                }
            }
            Action::Do(crate::shell::Cmd::PanelThumb) => {
                if let Some(thumb) = self.shell.panel_thumb {
                    let v = (self.shell.offset + dy / thumb.travel * thumb.limit)
                        .clamp(0., thumb.limit);
                    self.shell.scrolling.panel = Default::default();
                    self.shell.scroll_to = v;
                    self.shell.offset = v;
                }
            }
            Action::Grab if p.dragging => self.stage.drag(travel),
            Action::Do(crate::shell::Cmd::Flow(_)) if p.dragging => {
                self.shell.flow.drag(dx);
            }
            Action::Lyric(_) | Action::Do(crate::shell::Cmd::LyricArea) => self.lyrics.drag(y, dt),
            Action::Seek => self.scrub(x),
            Action::Volume => self.volume(x, y),
            _ if p.wall
                && p.dragging
                && self.page == Page::Wall
                && self.wave.is_none()
                && !self.stage.open =>
            {
                self.wall.0 += dx;
                self.wall.1 += dy;
                self.mosaic.glide.sample(x, y);
            }
            _ => {}
        }
        true
    }
    pub fn leave_pointer(&mut self, cancel_press: bool) {
        if cancel_press {
            self.up(0., 0., true);
            self.mosaic.cancel_hot();
        }
        self.shell.scrolling.tracking = false;
        if !self.captured() {
            self.cursor = (-1000., -1000.);
            self.mosaic.glide.hover(false);
            self.shell.grace = 0.;
            self.shell.micro.marquee.reset();
        }
    }
    pub fn finish_pointer_up(&mut self, x: f32, y: f32, w: f32, h: f32) -> bool {
        let outside = x < 0. || y < 0. || x >= w || y >= h;
        self.up(x, y, outside && self.shell.index.drag.is_some());
        if outside {
            self.leave_pointer(false);
        }
        outside
    }
    pub fn up(&mut self, x: f32, y: f32, cancel: bool) {
        if !cancel {
            self.cursor = (x, y);
        }
        if cancel {
            self.shell.carousels.cancel_press();
        } else {
            self.shell.carousels.release();
        }
        let Some(p) = self.press.take() else { return };
        if matches!(p.action,Action::Do(crate::shell::Cmd::SourceHandle(_))){
            self.finish_source_drag(y,cancel);
            return;
        }
        if matches!(p.action, Action::Do(crate::shell::Cmd::Flow(_))) && p.dragging {
            if cancel {
                self.shell.flow.cancel_drag();
            } else {
                self.shell.flow.release();
            }
        }
        if p.action == Action::Grab {
            let close = !cancel && p.dragging && y - p.origin.1 >= 96.;
            if close {
                self.hide_panel();
            }
            self.stage.release(close);
        }
        if matches!(
            p.action,
            Action::Lyric(_) | Action::Do(crate::shell::Cmd::LyricArea)
        ) {
            self.lyrics.end_drag();
        }
        if p.wall {
            if p.dragging && !cancel {
                self.wall.0 += x - p.last.0;
                self.wall.1 += y - p.last.1;
            }
            self.velocity = self
                .mosaic
                .glide
                .release(p.origin, (x, y), p.dragging && !cancel);
        }
        if p.action == Action::Seek {
            if !cancel {
                self.scrub(x);
            }
            if let Some(t) = self.preview.take() {
                if !cancel {
                    self.seek_to(t);
                }
            }
        }
        let moved = p.wall && (x - p.origin.0).hypot(y - p.origin.1) >= 7.;
        if !cancel && !p.stop_only && !moved && !p.dragging && self.hit(x, y) == Some(p.action) {
            self.shell.micro.pulse(p.action);
            self.click(p.action);
        }
        self.seek = None;
    }
    pub fn horizontal_wheel(&mut self, rows: f32) {
        self.mosaic.glide.wheel_axis(rows, &mut self.velocity, true);
    }
    pub fn wheel(&mut self, rows: f32, h: f32) {
        if self.scroll_overlay(rows) {
            return;
        }
        if self.stage.open {
            self.lyrics.wheel(rows, 93.6);
        } else if self.page == Page::Wall {
            if self.wave.is_none() {
                self.mosaic.glide.wheel(rows, &mut self.velocity);
            }
        } else {
            let max = (self.shell.content_h + 98. - h).max(0.);
            self.target = (self.target + rows * 94.).clamp(0., max);
        }
    }
}
