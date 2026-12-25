// 将平台动作、视图路由和播放队列命令分隔，集中撤销过期请求。
use super::*;
impl Model {
    pub fn command(&mut self, c: Cmd) {
        use Cmd::*;
        let panel = self.shell.panel;
        if matches!(
            c,
            Next(_)
                | Enqueue(_)
                | Remove(_)
                | Clear
                | Move(..)
                | Play(_)
                | PlayAll
                | Remote(..)
                | Shelf(..)
                | Choose(_)
        ) {
            self.shell.fetch = None;
        }
        if matches!(c, Play(_) | QueuePlay(_) | Remote(..) | Clear) {
            self.shell.flow.cancel_play();
        }
        match c {
            Go(Page::Wall) if matches!(self.page, Page::Wall | Page::Search) => {
                self.clear_search_hub()
            }
            Go(page @ (Page::Artist(i) | Page::Album(i)))
                if self.shell.streams.contains_key(&i) =>
            {
                let song = &self.shell.streams[&i];
                let target = if matches!(page, Page::Artist(_)) {
                    song.artist_shelf()
                } else {
                    song.album_shelf()
                };
                self.open_remote_detail(target);
            }
            Go(page) => self.navigate(page),
            Close if !self.shell.prefs.tray && !self.shell.prefs.exit => {
                self.show_panel(Panel::Quit)
            }
            Exit => self.shell.pending = Some(Exit),
            Policy(i) => {
                self.shell.prefs.tray = i == 1;
                self.shell.prefs.exit = i == 2;
                self.save();
            }
            Prefer(i) => {
                self.shell.prefs.quality = match i {
                    0 => "lossless",
                    1 => "high",
                    _ => "standard",
                }
                .into();
                self.save();
            }
            DesktopUpdate(refresh) => self.online.update_desktop(refresh),
            SyncLikes => self.online.sync_likes(),
            Sync(push) => self.sync_favorites(push),
            Proxy(key) => self.proxy_command(key),
            Back => {
                if let Some(p) = self.shell.back.pop() {
                    self.navigate(p);
                    if p == Page::Search {
                        self.restore_search();
                    }
                    self.shell.back.pop();
                }
            }
            Pop(p) => {
                if panel == Some(p) && !self.shell.leaving {
                    self.hide_panel()
                } else {
                    self.show_panel(p)
                }
            }
            Dismiss => {
                if panel == Some(Panel::Qr) {
                    self.online.cancel_login();
                }
                if panel == Some(Panel::Disclaimer) {
                    self.shell.pending_files.clear();
                    self.shell.pending_install = None;
                }
                self.hide_panel();
            }
            Block => {}
            Offset(d) => {
                self.shell.prefs.offset = (self.shell.prefs.offset + d).clamp(-120, 120);
                self.lyrics.reset(self.active() as f32 * crate::model::ROW);
            }
            Shift(d) => {
                self.shell.shelf_start = self
                    .shell
                    .shelf_start
                    .saturating_add_signed(d as isize)
                    .min(self.shell.shelf_max)
            }
            Input(Edit::Search) => {
                if !matches!(self.page, Page::Search | Page::Wall) || self.stage.open {
                    self.navigate(if self.shell.query.is_empty() {
                        Page::Wall
                    } else {
                        Page::Search
                    });
                }
                self.shell.pending = Some(c);
            }
            Files | Migrate | Folder | PluginFile | Input(_) | Tray | Pin | Desktop | Minimize
            | Maximize | Close => {
                if c == Tray {
                    self.hide_panel();
                }
                self.shell.force_tray = c == Tray;
                self.shell.pending = Some(c);
            }
            Theme => self.click(Action::Theme),
            Mode => {
                self.media.cycle_mode();
                self.shell.notice(self.media.mode.label());
            }
            Shuffle => {
                self.media.toggle_shuffle();
                self.shell.notice(self.media.mode.label());
            }
            Mute => self.media.toggle_mute(),
            Favorite(i) => {
                self.media.toggle_favorite(i);
                if matches!(panel, Some(Panel::Track(_))) {
                    self.hide_panel();
                }
            }
            Next(i) => {
                self.media.play_next(i);
                self.hide_panel();
                self.shell.notice("已设为下一首");
            }
            Enqueue(i) => {
                self.media.enqueue(i);
                self.hide_panel();
                self.shell.notice("已添加到播放队列");
            }
            QueuePlay(i) => {
                self.cancel_resolution();
                self.media.play(i);
            }
            Remove(i) => {
                if self.index() == i {
                    self.cancel_resolution();
                }
                self.media.remove_queue(i);
                if self.media.queue.is_empty() {
                    self.shell.current = None;
                }
            }
            Move(from, d) => self
                .media
                .move_queue(from, from.saturating_add_signed(d as isize)),
            Clear => {
                self.cancel_resolution();
                self.shell.current = None;
                self.media.clear_queue();
            }
            ClearHistory => self.media.clear_history(),
            Play(i) => {
                if matches!(panel, Some(Panel::Track(_))) {
                    self.hide_panel();
                }
                if self.demo() {
                    self.click(Action::Select(i));
                    return;
                }
                self.cancel_resolution();
                if self.shell.selection.contains(&i) {
                    self.media.play_list(&self.shell.selection, i);
                } else {
                    self.media.play(i);
                }
            }
            PlayAll => {
                if let Some(&i) = self.shell.selection.first() {
                    self.command(Play(i));
                }
            }
            Add(p, i) => {
                self.media.add_to_playlist(p, i);
                self.hide_panel();
                self.shell.notice("已加入歌单");
            }
            RemoveFrom(p, i) => {
                self.media.remove_from_playlist(p, i);
                self.hide_panel();
            }
            Delete(p) => {
                self.media.delete_playlist(p);
                self.shell.back.clear();
                self.navigate(Page::Collection);
                self.shell.back.clear();
            }
            Sleep(n) => {
                self.media.set_sleep(n);
                self.hide_panel();
            }
            Flow(n) => {
                if n == 0 {
                    self.show_panel(Panel::Flip)
                } else {
                    if panel == Some(Panel::Flip) {
                        self.hide_panel();
                    }
                    self.shell.flow.change(n)
                }
            }
            FlowPlay => {
                self.play_flow();
            }
            Preferences(i) => {
                let p = &mut self.shell.prefs;
                match i {
                    1 => p.hotkeys = !p.hotkeys,
                    2 => p.compact = !p.compact,
                    _ => p.show_lyrics = !p.show_lyrics,
                }
                self.save();
            }
            _ => self.network_command(c),
        }
    }
}
