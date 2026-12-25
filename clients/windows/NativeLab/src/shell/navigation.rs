// 将每一级远端详情和分页游标绑定到返回记录，切号或停用插件后丢弃快照。
use super::*;
use crate::online::{DetailSnapshot, Shelf};
pub struct Previous {
    page: Page,
    scroll: f32,
    bio: bool,
    ranking: bool,
    detail: Option<Shelf>,
    snapshot: Option<DetailSnapshot>,
    carousels: crate::pages::carousel::Carousels,
}
impl Shell {
    pub fn opened_from_discovery(&self) -> bool {
        self.back.last().is_some_and(|r| r.page == Page::Discover)
    }
}
impl Model {
    pub(super) fn remember_page(&mut self) {
        if self.shell.back.len() >= 32 {
            self.shell.back.remove(0);
        }
        let remote = matches!(
            self.page,
            Page::Remote | Page::Browse(crate::pages::carousel::Row::Detail)
        );
        let detail = if remote {
            self.shell.detail.clone()
        } else {
            None
        };
        let snapshot = detail.as_ref().and_then(|_| self.online.detail_snapshot());
        self.shell.back.push(Previous {
            page: self.page,
            scroll: self.scroll,
            bio: self.shell.show_bio,
            ranking: self.shell.ranking,
            detail,
            snapshot,
            carousels: std::mem::take(&mut self.shell.carousels),
        });
    }
    pub fn clear_detail_history(&mut self) {
        self.shell.detail = None;
        if !self.shell.followed.is_empty() {
            self.shell.followed.clear();
            self.shell.bump_ui_rev();
        }
        self.shell
            .back
            .retain(|r| r.detail.is_none() && r.page != Page::Remote);
    }
    pub(super) fn go_back(&mut self) {
        let Some(r) = self.shell.back.pop() else {
            return;
        };
        self.enter_page(r.page);
        self.shell.carousels = r.carousels;
        self.shell.carousels.begin_frame();
        self.shell.carousels.release();
        self.shell.show_bio = r.bio;
        self.shell.ranking = r.ranking;
        self.target = r.scroll;
        self.scroll = r.scroll;
        if let Some(shelf) = r.detail {
            self.shell.heading = shelf.name.clone();
            self.shell.detail = Some(shelf.clone());
            if let Some(saved) = r.snapshot {
                self.online.restore_detail(saved);
            } else {
                self.target = 0.;
                self.scroll = 0.;
                self.online.open(shelf);
            }
        } else if r.page == Page::Search {
            self.restore_search();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paint::rect;
    fn example(name: &str) -> Shelf {
        let mut s = Shelf::default();
        s.source = "fixture".into();
        s.kind = "album".into();
        s.name = name.into();
        s.id = name.into();
        s
    }
    fn track(name: &str) -> Song {
        let mut s = Song::default();
        s.source = "fixture".into();
        s.title = name.into();
        s.id = name.into();
        s
    }
    #[test]
    fn artist_album_returns_to_artist_then_query_and_scroll() {
        let mut m = Model::new();
        m.submit(Edit::Search, "forest");
        m.online.songs.push(track("forest"));
        m.scroll = 123.;
        m.open_remote_detail(Some(example("artist")));
        m.online.results.push(example("album"));
        m.online.songs.push(track("first"));
        m.scroll = 450.;
        m.command(Cmd::Shelf(0, true));
        m.online.songs.push(track("second"));
        assert_eq!(m.shell.heading, "album");
        m.command(Cmd::Back);
        assert_eq!(m.page, Page::Remote);
        assert_eq!(m.shell.heading, "artist");
        assert_eq!(m.online.songs[0].id, "first");
        assert_eq!(m.scroll, 450.);
        m.command(Cmd::Back);
        assert_eq!(m.page, Page::Search);
        assert_eq!(m.online.songs[0].id, "forest");
        assert_eq!(m.scroll, 123.);
    }
    #[test]
    fn scope_change_clears_remote_rows_and_rejects_stale_history() {
        let mut m = Model::new();
        m.submit(Edit::Search, "old");
        m.online.songs.push(track("old"));
        m.online.results.push(example("old"));
        m.click(Action::LibraryScope(true));
        m.submit(Edit::Search, "new");
        m.click(Action::LibraryScope(false));
        assert!(m.online.songs.is_empty() && m.online.results.is_empty());
        assert_eq!(m.shell.query, "new");
        m.open_remote_detail(Some(example("album")));
        m.navigate(Page::Settings);
        m.clear_detail_history();
        assert!(!m.shell.back.iter().any(|r| r.page == Page::Remote));
    }
    #[test]
    fn online_context_and_favorite_do_not_start_playback() {
        let mut m = Model::new();
        m.online.songs.push(track("first"));
        m.register(
            rect(300., 100., 300., 50.),
            Action::Do(Cmd::Remote(0, false)),
        );
        crate::platform::menu(&mut m, 330., 130.);
        assert_eq!(m.shell.panel, Some(Panel::Track(0)));
        m.command(Cmd::RemoteFavorite(0, false));
        assert!(m.remote_liked(0, false));
        assert!(m.media.queue.is_empty() && !m.playing());
        m.command(Cmd::RemoteFavorite(0, false));
        assert!(!m.remote_liked(0, false));
    }
    #[test]
    fn clean_defaults_do_not_override_explicit_choices() {
        let prefs: Prefs = serde_json::from_str("{}").unwrap();
        assert!(prefs.dark && prefs.show_lyrics);
        let prefs: Prefs = serde_json::from_str(r#"{"dark":false,"show_lyrics":false}"#).unwrap();
        assert!(!prefs.dark && !prefs.show_lyrics);
        let mut m = Model::new();
        m.command(Cmd::Close);
        m.command(Cmd::RememberClose);
        m.command(Cmd::Tray);
        assert!(m.shell.prefs.tray && !m.shell.prefs.exit);
    }
    #[test]
    fn scrollbar_drag_is_clamped_and_keeps_axes_independent() {
        let mut m = Model::new();
        for side in [false, true] {
            let x = if side { 230. } else { 1100. };
            m.track_thumb(side, rect(x, 30., 5., 50.), 150., 400.);
            m.down(x, 45.);
            m.pointer(x, 95.);
            m.up(x, 95., false);
            assert_eq!(m.scroll, 200.);
            assert_eq!(m.target, 200.);
            assert_eq!(m.shell.side_offset, if side { 200. } else { 0. });
        }
    }
    #[test]
    fn high_resolution_flow_scroll_retains_fractional_steps() {
        let mut m = Model::new();
        m.page = Page::Flow;
        m.cursor = (500., 250.);
        for _ in 0..119 {
            assert!(m.scroll_overlay(1. / 120.));
        }
        assert_eq!(m.shell.flow_wheel, 119.);
        m.scroll_overlay(1. / 120.);
        assert_eq!(m.shell.flow_wheel, 0.);
        m.scroll_overlay(-1.75);
        assert_eq!(m.shell.flow_wheel, -90.);
        m.scroll_overlay(0.75);
        assert_eq!(m.shell.flow_wheel, 0.);
    }
}
