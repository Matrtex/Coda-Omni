// 应用搜索范围、在线评论和歌单名称等原生编辑结果。
use super::*;
impl Model {
    pub fn switch_search_scope(&mut self, local: bool) {
        if self.mosaic.library_only == local {
            return;
        }
        self.mosaic.library_only = local;
        self.shell.search_section = 0;
        self.mosaic.shuffle();
        self.wall = (0., 0.);
        if self.page == Page::Search {
            self.scroll = 0.;
            self.target = 0.;
            self.shell.saved_search = None;
            self.online.ensure_query(&self.shell.query, local);
        }
    }
    pub(super) fn send_comment(&mut self, id: usize) {
        if let Some((_, song)) = self.shell.current.as_ref().filter(|(i, _)| *i == id && id == self.index()) {
            self.online.post_comment(song);
        }
    }
    pub fn submit(&mut self, kind: Edit, text: &str) {
        let text = text.trim();
        match kind {
            Edit::Comment(id) if self.index() == id => {
                self.online.composer.draft = text.to_owned();
                self.command(Cmd::PostComment(id));
            }
            Edit::Search => {
                self.shell.fetch = None;
                self.shell.saved_search = None;
                self.mosaic.suggest.clear();
                if text.is_empty() {
                    self.clear_search_hub();
                    return;
                }
                crate::wall::suggest::record_history(&mut self.shell.prefs.search_history, text);
                self.save();
                self.shell.search_section = 0;
                self.shell.query = text.to_owned();
                self.navigate(Page::Search);
                self.shell.carousels = Default::default();
                self.online.ensure_query(text, self.mosaic.library_only);
            }
            Edit::Create if !text.is_empty() => {
                let draft_cover = self.shell.draft_playlist_cover.take();
                if let Some(p) = self.media.create_playlist(text) {
                    if let Some(cover) = draft_cover {
                        if let Err(err) = self.media.set_playlist_cover(p, Some(cover)) {
                            self.shell.notice(format!("歌单已创建，但封面保存失败：{err}"));
                        }
                    }
                    if let Some(Panel::Add(i)) = self.shell.panel {
                        self.media.add_to_playlist(p, i);
                    }
                    self.navigate(Page::Playlist(p));
                } else {
                    self.shell.notice("请使用其他歌单名称");
                }
            }
            Edit::Rename(p) if !text.is_empty() => {
                self.media.rename_playlist(p, text);
            }
            Edit::Proxy => self.online.set_proxy_url(text),
            Edit::LxUrl => self.online.import_lx_url(text),
            Edit::Hub => {
                self.online.configure(text);
            }
            _ => {}
        }
    }
}
