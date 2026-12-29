// 将平台动作、视图路由和播放队列命令分隔，集中撤销过期请求。
use super::*;
impl Model {
    pub fn show_track_menu(&mut self, i: usize, anchor: Option<(f32, f32)>) {
        self.shell.track_menu_anchor = anchor;
        self.shell.track_menu_rect = None;
        self.show_panel(Panel::Track(i));
    }

    /// 曲目/桌词右键菜单非模态：点击外部或滚轮时同步即时关闭并放行当前事件，避免多一次空点击。
    pub fn dismiss_track_menu_now(&mut self) -> bool {
        if !self.shell.panel.is_some_and(Panel::is_context_menu) {
            return false;
        }
        self.shell.panel = None;
        self.shell.leaving = false;
        self.shell.fade = Tween::default();
        self.shell.slide = Tween::default();
        self.shell.track_menu_anchor = None;
        self.shell.track_menu_rect = None;
        if let Some(base) = self.shell.track_menu_hotspot_base.take() {
            self.hotspots.truncate(base.min(self.hotspots.len()));
        }
        true
    }

    pub fn track_menu_contains(&self, x: f32, y: f32) -> bool {
        self.shell.panel.is_some_and(Panel::is_context_menu)
            && !self.shell.leaving
            && self.shell.track_menu_rect.is_some_and(|r| inside(r, x, y))
    }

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
                | PlayLocalList(_)
                | PlayShelf(..)
                | PlayDiscovery(_)
                | FlowPlay
                | Choose(_)
        ) {
            self.shell.fetch = None;
            self.online.likes.extend_queue = false;
            self.online.stop_card_queue();
        } else if matches!(c, QueuePlay(_)) {
            self.online.cancel_pending_card();
        }
        if matches!(
            c,
            Play(_) | PlayAll | QueuePlay(_) | Remote(..) | Clear | Remove(_)
                | PlayLocalList(_) | PlayShelf(..) | PlayDiscovery(_) | FlowPlay
        ) {
            self.shell.auto_skip.cancel();
        }
        if matches!(
            c,
            Play(_) | QueuePlay(_) | Remote(..) | Clear
                | PlayLocalList(_) | PlayShelf(..) | PlayDiscovery(_)
        ) {
            self.shell.flow.cancel_play();
        }
        if panel == Some(Panel::Quit) && self.shell.remember_close && matches!(c, Tray | Exit) {
            self.shell.prefs.tray = c == Tray;
            self.shell.prefs.exit = c == Exit;
            self.save();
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
            ToggleAdvanced => self.shell.advanced_sources = !self.shell.advanced_sources,
            Close if !self.shell.prefs.tray && !self.shell.prefs.exit => {
                self.show_panel(Panel::Quit)
            }
            Exit => self.shell.pending = Some(Exit),
            Policy(i) => {
                self.shell.prefs.tray = i == 1;
                self.shell.prefs.exit = i == 2;
                self.save();
            }
            ToggleGroup(index) => {
                if let Some(item) = self.online.shelves.get(index) {
                    let key = crate::sidebar::group_key(item);
                    if !self.shell.collapsed_groups.remove(&key) {
                        self.shell.collapsed_groups.insert(key);
                    }
                    self.shell.bump_ui_rev();
                }
            }
            LoginMethod(method) => {
                if panel == Some(Panel::Qr) && !self.shell.leaving {
                    self.online.select_login(method, self.light);
                    self.shell.scroll_to = 0.;
                    self.shell.offset = 0.;
                    self.shell.focus = None;
                    if self.online.sign_in.is_none() {
                        self.hide_panel();
                    }
                }
            }
            PlatformQuality(index) | PlatformActions(index) => {
                if let Some(p) = self.online.plugins.get(index) {
                    self.shell.editing_source = Some(p.id.clone());
                    self.show_panel(if matches!(c, PlatformQuality(_)) {
                        Panel::PlatformQuality
                    } else {
                        Panel::PlatformActions
                    });
                }
            }
            SetPrimarySource(index) => {
                let Some(p) = self
                    .online
                    .plugins
                    .get(index)
                    .filter(|p| p.enabled && !p.lx)
                else {
                    return;
                };
                let target_id = p.id.clone();
                let target_name = if p.name.is_empty() {
                    p.id.clone()
                } else {
                    p.name.clone()
                };
                let mut active: Vec<String> = self
                    .online
                    .plugins
                    .iter()
                    .filter(|pl| pl.enabled && !pl.lx && pl.id != target_id)
                    .map(|pl| pl.id.clone())
                    .collect();
                active.insert(0, target_id.clone());
                self.shell.prefs.source_order =
                    crate::online::merge_active_order(&self.shell.prefs.source_order, &active);
                self.shell.prefs.primary_source = target_id;
                self.online.set_source_priority(
                    self.shell.prefs.primary_source.clone(),
                    self.shell.prefs.source_order.clone(),
                );
                self.online.clear_aggregate_search_cache();
                self.clear_aggregate_saved_search();
                self.save();
                if panel == Some(Panel::PlatformActions) {
                    self.hide_panel();
                }
                self.shell
                    .notice(format!("已将「{target_name}」设为主音源"));
            }
            MoveSource(index, delta) => {
                if delta == 0 {
                    return;
                }
                let active_indices: Vec<usize> = self
                    .online
                    .plugins
                    .iter()
                    .enumerate()
                    .filter(|(_, pl)| pl.enabled && !pl.lx)
                    .map(|(idx, _)| idx)
                    .collect();
                let Some(pos) = active_indices.iter().position(|&idx| idx == index) else {
                    return;
                };
                let Some(next_pos) = pos
                    .checked_add_signed(delta as isize)
                    .filter(|&n| n < active_indices.len())
                else {
                    return;
                };
                let mut active_ids: Vec<String> = active_indices
                    .iter()
                    .map(|&idx| self.online.plugins[idx].id.clone())
                    .collect();
                let moved = active_ids.remove(pos);
                active_ids.insert(next_pos, moved);
                self.shell.prefs.source_order =
                    crate::online::merge_active_order(&self.shell.prefs.source_order, &active_ids);
                if pos == 0 || next_pos == 0 {
                    self.shell.prefs.primary_source = active_ids[0].clone();
                }
                self.online.set_source_priority(
                    self.shell.prefs.primary_source.clone(),
                    self.shell.prefs.source_order.clone(),
                );
                self.online.clear_aggregate_search_cache();
                self.clear_aggregate_saved_search();
                self.save();
                if self.shell.focus == Some(Action::Do(MoveSource(index, delta))) {
                    let can_continue = next_pos
                        .checked_add_signed(delta as isize)
                        .is_some_and(|n| n < active_ids.len());
                    self.shell.focus = Some(Action::Do(MoveSource(
                        next_pos,
                        if can_continue { delta } else { -delta },
                    )));
                }
            }
            Prefer(index, level) => {
                if panel != Some(Panel::PlatformQuality) || self.shell.leaving {
                    return;
                }
                let Some(p) = self.online.plugins.get(index).filter(|p| {
                    p.enabled && !p.lx && self.shell.editing_source.as_ref() == Some(&p.id)
                }) else {
                    return;
                };
                if let Some(i) = level {
                    let Some(q) = p.levels.get(i).filter(|q| q.available && q.selectable) else {
                        return;
                    };
                    self.shell
                        .prefs
                        .platform_qualities
                        .insert(p.id.clone(), q.id.clone());
                } else {
                    self.shell.prefs.platform_qualities.remove(&p.id);
                }
                self.save();
                self.hide_panel();
            }
            ReleaseNotes | CopyQr(_) => self.shell.pending = Some(c),
            OpenPlayer(_) => {
                self.dismiss_track_menu_now();
                self.shell.pending = Some(c);
            }
            RefreshQr(id) => self.online.refresh_qr(id),
            DesktopUpdate(refresh) => self.handle_desktop_update(refresh),
            SyncLikes => self.online.sync_likes_sorted(self.shell.prefs.favorites_sort),
            ReviewOldLikes(show) => {
                self.shell.old_likes_scope = show.then(|| self.online.selected.clone())
            }
            RestoreOldLikes => {
                if self.shell.old_likes_scope.take().as_ref() == Some(&self.online.selected)
                    && self.page == Page::Favorites
                {
                    let n = self.media.restore_old_likes(&self.online.selected);
                    self.shell.notice(format!("已恢复 {n} 首本机收藏"));
                    self.save();
                }
            }
            Sync(push) => self.sync_favorites(push),
            Proxy(key) => self.proxy_command(key),
            HotWord(i) => {
                self.mosaic.library_only = false;
                self.apply_hot_word(i);
            }
            Back if matches!(self.page, Page::Search | Page::Discover)
                && self.shell.search_section != 0 =>
            {
                self.command(SearchSection(0))
            }
            Back => self.go_back(),
            SearchSection(id) => {
                self.shell.search_section = if self.shell.search_section == id {
                    0
                } else {
                    id
                };
                self.target = 0.;
                self.scroll = 0.;
            }
            RemoteFavorite(i, recommend) => {
                if let Some(id) = self.prepare_remote(i, recommend) {
                    self.command(Favorite(id));
                }
            }
            DiscoveryAlbum(i) => self.open_remote_detail(self.online.discovery.get(i).cloned()),
            ArtistRanking => {
                self.navigate(Page::Remote);
                self.shell.ranking = true;
            }
            MoreLikes => self.online.more_likes(),
            FavoritesSort(sort) => {
                if self.shell.prefs.favorites_sort != sort {
                    self.shell.prefs.favorites_sort = sort;
                    self.shell.cached = None;
                    self.shell.favorites_cache = None;
                    self.scroll = 0.;
                    self.target = 0.;
                    self.save();
                    if self.online.ready
                        && self.online.can_sync_likes()
                        && (self.online.has_more_likes()
                            || self.online.likes.pending > 0
                            || self.online.likes.server_sorted)
                    {
                        self.media.clear_cloud_favorites();
                        self.online.reload_likes_for_sort(sort);
                    }
                }
            }
            PanelThumb | LyricArea | FilterChip(_) => {}
            ArtistInfo => self.shell.show_bio = !self.shell.show_bio,
            FollowArtist => {
                if let Some(item) = self
                    .shell
                    .detail
                    .as_ref()
                    .filter(|s| s.kind == "artist" && !s.id.is_empty())
                {
                    let key = (item.source.clone(), item.id.clone());
                    if self.shell.followed.remove(&key) {
                        self.shell.notice("已取消关注");
                    } else {
                        self.shell.followed.insert(key);
                        self.shell.notice("已关注歌手");
                    }
                    self.shell.bump_ui_rev();
                }
            }
            ReloadDetail => {
                if let Some(shelf) = self.shell.detail.clone() {
                    self.shell.fetch = None;
                    self.online.open(shelf);
                }
            }
            DetailPlay(shuffle) => {
                if !self.online.songs.is_empty() {
                    if shuffle && self.media.mode != crate::media::PlayMode::Shuffle {
                        self.media.toggle_shuffle();
                        self.save();
                    }
                    let use_shuffle =
                        shuffle || self.media.mode == crate::media::PlayMode::Shuffle;
                    let first = if use_shuffle {
                        self.media.random_index(self.online.songs.len())
                    } else {
                        0
                    };
                    self.command(Remote(first, false));
                }
            }
            Pop(p) => {
                if panel == Some(p) && !self.shell.leaving {
                    self.hide_panel()
                } else if let Panel::Track(i) = p {
                    let anchor =
                        (self.cursor.0 >= 0. && self.cursor.1 >= 0.).then_some(self.cursor);
                    self.show_track_menu(i, anchor);
                } else {
                    self.show_panel(p)
                }
            }
            StageDroplet(kind) => {
                self.shell.droplet.toggle(kind);
                if self.shell.droplet.active == Some(crate::stage::droplet::StageDroplet::Quality)
                    && !self.shell.droplet.leaving
                {
                    self.request_qualities();
                } else if self.shell.droplet.active
                    == Some(crate::stage::droplet::StageDroplet::Tools)
                    && !self.shell.droplet.leaving
                {
                    self.prefetch_stage_comment_count();
                }
            }
            CloseDroplet => self.shell.droplet.close(),
            StageView(view) => {
                match view {
                    0 => {
                        if matches!(panel, Some(Panel::Queue | Panel::Comments)) {
                            self.hide_panel();
                        }
                    }
                    1 => self.show_panel(Panel::Queue),
                    2 => self.show_panel(Panel::Comments),
                    _ => {}
                }
                self.shell.droplet.close();
            }
            Dismiss => {
                if panel == Some(Panel::Disclaimer) {
                    self.shell.pending_lx_url = false;
                    self.shell.pending_files.clear();
                    self.shell.pending_install = None;
                }
                self.hide_panel();
            }
            Block | Scrollbar(_) => {}
            RememberClose => self.shell.remember_close = !self.shell.remember_close,
            Offset(d) => {
                self.shell.prefs.offset = (self.shell.prefs.offset + d).clamp(-120, 120);
                self.lyrics.reset(self.active() as f32 * crate::model::ROW);
                self.save();
            }
            PostComment(id) => self.send_comment(id),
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
            Input(Edit::LxUrl) if !self.online.accepted => {
                self.shell.pending_lx_url = true;
                self.show_panel(Panel::Disclaimer);
            }
            Files | Migrate | Folder | PluginFile | LxFile | Input(_) | Tray | Pin | Desktop | Minimize
            | Maximize | Close => {
                if c == Tray {
                    self.hide_panel();
                } else if c == Desktop && self.shell.panel == Some(Panel::DesktopLyricsMenu) {
                    self.dismiss_track_menu_now();
                }
                self.shell.force_tray = c == Tray;
                self.shell.pending = Some(c);
            }
            Theme => self.click(Action::Theme),
            Mode => {
                self.media.cycle_mode();
                self.save();
                self.shell.notice(self.media.mode.label());
            }
            Mute => self.media.toggle_mute(),
            Favorite(i) => {
                self.toggle_like(i);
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
                self.prepare_selection(i);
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
                self.prepare_selection(i);
                if self.shell.selection.contains(&i) {
                    self.media.play_list(&self.shell.selection, i);
                    self.online.likes.extend_queue = self.page == Page::Favorites;
                } else {
                    self.media.play(i);
                }
            }
            PlayLocalList(i) => {
                let Some(ids) = self
                    .media
                    .playlists
                    .get(i)
                    .map(|list| list.tracks.clone())
                    .filter(|ids| !ids.is_empty())
                else {
                    self.shell.notice("歌单里还没有歌曲");
                    return;
                };
                let start = if self.media.mode == crate::media::PlayMode::Shuffle {
                    ids[self.media.random_index(ids.len())]
                } else {
                    ids[0]
                };
                self.prepare_selection(start);
                self.media.play_list(&ids, start);
            }
            PlayShelf(i, result) => {
                let entries = if result {
                    &self.online.results
                } else {
                    &self.online.shelves
                };
                if let Some(s) = entries.get(i).cloned() {
                    self.online.play_card(s);
                }
            }
            PlayDiscovery(i) => {
                if let Some(s) = self.online.discovery.get(i).cloned() {
                    self.online.play_card(s);
                }
            }
            PlayAll => {
                if !self.shell.selection.is_empty() {
                    let pick = if self.media.mode == crate::media::PlayMode::Shuffle {
                        self.media.random_index(self.shell.selection.len())
                    } else {
                        0
                    };
                    self.command(Play(self.shell.selection[pick]));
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
                    3 => p.show_lyrics = !p.show_lyrics,
                    4 => p.eco_glass = !p.eco_glass,
                    _ => p.show_lyrics = !p.show_lyrics,
                }
                self.save();
            }
            AnimationFps(mode) => {
                if self.shell.prefs.animation_fps != mode {
                    self.shell.prefs.animation_fps = mode;
                    self.save();
                }
            }
            CloudPlaylistReadOnly => {
                self.shell
                    .notice("云端歌单暂不支持直接写入，可新建本地歌单收藏");
            }
            Quality(i) => {
                self.shell.droplet.close();
                self.network_command(Quality(i));
            }
            other if self.handle_settings_extra_cmd(other) => {}
            _ => self.network_command(c),
        }
    }
}
