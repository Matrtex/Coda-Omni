// 收藏与歌单沿用同一封面头和逐行排列的曲目矩阵，虚拟化时保留真实播放序号。
use super::*;
use crate::interactions::Kind;
pub(in crate::pages) mod rows;
mod sort_bar;

fn subtitle(prefix: &str, total: usize, shown: usize, liked: bool) -> String {
    if liked {
        let mut text = format!("共 {total} 首喜欢的曲目");
        if total > shown && shown > 0 {
            text += &format!(" · 已加载 {shown} 首");
        }
        return text;
    }
    let mut text = format!("{prefix} · {total} 首");
    if total > shown {
        text += &format!(" · 已加载 {shown} 首");
    }
    text
}
fn source<'a>(m: &'a Model, id: &'a str) -> &'a str {
    m.online
        .plugins
        .iter()
        .find(|p| p.id == id)
        .map_or(id, |p| &p.name)
}
fn header(m: &Model) -> (String, String) {
    let n = m.shell.selection.len();
    match m.page {
        Page::Favorites => (
            m.title().into(),
            subtitle("", m.favorites_total(), n, true),
        ),
        Page::Remote => {
            let Some(item) = m.shell.detail.as_ref() else {
                return (m.title().into(), String::new());
            };
            let shown = m.online.songs.len();
            let total = m
                .online
                .page_progress()
                .map(|(_, n)| n)
                .or_else(|| item.track_count.and_then(|n| n.try_into().ok()))
                .unwrap_or(shown)
                .max(shown);
            let group = if !item.group.is_empty() {
                item.group.as_str()
            } else if item.kind == "liked" {
                "喜欢的音乐"
            } else {
                "歌单"
            };
            let title = if item.name.is_empty() {
                m.title()
            } else {
                &item.name
            };
            (
                title.into(),
                subtitle(
                    &format!("{} · {group}", source(m, &item.source)),
                    total,
                    shown,
                    false,
                ),
            )
        }
        _ => (m.title().into(), subtitle("本机歌单", n, n, false)),
    }
}
impl Scene {
    pub(super) fn library_page(&mut self, m: &mut Model, y: f32) -> Result<f32> {
        m.shell.detail_zone = None;
        let remote = m.page == Page::Remote;
        let liked = m.page == Page::Favorites;
        if liked && m.online.likes.message.is_empty() {
            m.online
                .load_first_likes_sorted(m.shell.prefs.favorites_sort);
        }
        let w = self.w - X - 36.;
        let top = if liked {
            y + 4.
        } else {
            self.back_pill_button(m, rect(X, y, 34., 34.))?;
            y + 54.
        };
        if top + 148. > 0. {
            let art = rect(X, top, 148., 148.);
            let local_custom_cover = match m.page {
                Page::Playlist(i) => m.media.playlists.get(i).and_then(|p| p.cover_image.clone()),
                _ => None,
            };
            if liked {
                self.p.liked_cover(art)?;
            } else if let Some(ref custom) = local_custom_cover {
                if !self.p.draw_cover_image(custom, art, 18., 1.)? {
                    self.p.water(art, 18., m.light, 0.75)?;
                    self.p.text("\u{e8d6}", art, 58., Icon, ink(m), 0.68)?;
                }
            } else if let Some(cover) = m
                .shell
                .detail
                .as_ref()
                .filter(|_| remote)
                .map(|s| s.cover.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    remote
                        .then(|| m.online.songs.first().map(|s| s.cover.clone()))
                        .flatten()
                        .filter(|s| !s.is_empty())
                })
            {
                let id = self.p.queue_remote(&mut m.online, &cover);
                self.p.image(id, art, 18., false, 1.)?;
            } else if let Some(i) = m.shell.selection.first().copied() {
                self.p.queue_cover(m, i);
                self.p.image(i, art, 18., false, 1.)?;
            } else {
                self.p.water(art, 18., m.light, 0.75)?;
                self.p.text("\u{e8d6}", art, 58., Icon, ink(m), 0.68)?;
            }
            let (title, summary) = header(m);
            let x = X + 174.;
            self.p.text(
                &title,
                rect(x, top + 14., w - 174., 42.),
                30.,
                Bold,
                ink(m),
                1.,
            )?;
            self.p.text(
                &summary,
                rect(x, top + 60., w - 174., 21.),
                13.,
                Text,
                ink(m),
                0.78,
            )?;
            let by = top + 96.;
            self.primary_play_pill(
                m,
                rect(x, by, 120., 37.),
                "播放全部",
                if remote {
                    Cmd::DetailPlay(false)
                } else {
                    Cmd::PlayAll
                },
            )?;
            if liked && m.online.can_sync_likes() {
                if m.online.likes.pending > 0 {
                    self.p.loading_compact(
                        m,
                        rect(x + 130., by, 148., 37.),
                        "正在同步…",
                        false,
                        1.,
                    )?;
                } else {
                    self.material_button(
                        m,
                        rect(x + 130., by, 80., 37.),
                        "同步喜欢",
                        Cmd::SyncLikes,
                        Variant::Standalone,
                    )?;
                }
            } else if let Page::Playlist(i) = m.page {
                let has_cover = local_custom_cover.is_some();
                let mut bx = x + 130.;
                label(
                    &self.p,
                    m,
                    rect(bx, by, 86., 37.),
                    if has_cover { "更换封面" } else { "自选封面" },
                    Cmd::PickPlaylistCover(i),
                )?;
                bx += 94.;
                if has_cover {
                    label(
                        &self.p,
                        m,
                        rect(bx, by, 86., 37.),
                        "移除封面",
                        Cmd::ClearPlaylistCover(i),
                    )?;
                    bx += 94.;
                }
                label(
                    &self.p,
                    m,
                    rect(bx, by, 76., 37.),
                    "重命名",
                    Cmd::Input(Edit::Rename(i)),
                )?;
                bx += 84.;
                label(
                    &self.p,
                    m,
                    rect(bx, by, 90., 37.),
                    "导出 JSON",
                    Cmd::ExportPlaylist(i),
                )?;
                bx += 98.;
                label(
                    &self.p,
                    m,
                    rect(bx, by, 86., 37.),
                    "删除歌单",
                    Cmd::Pop(Panel::Delete(i)),
                )?;
            } else if remote {
                // 保留随机播放、刷新快捷操作，仅在指向详情头时显示。
                self.library_tools(m, rect(x + 130., by, 164., 37.), rect(X, top, w, 148.))?;
            }
        }
        let mut start = if liked {
            self.favorites_sort_bar(m, top + 168., w)?
        } else {
            top + 176.
        };
        if liked {
            let count = m.media.recoverable_likes(&m.online.selected);
            if count > 0 {
                start = self.review_favorites(m, start, count)?;
            }
            if m.online.likes_failed() {
                self.p.text(
                    &m.online.likes.message,
                    rect(X, start, w, 30.),
                    12.,
                    Text,
                    ink(m),
                    0.7,
                )?;
                start += 38.;
            }
        }
        let count = if remote {
            m.online.songs.len()
        } else {
            m.shell.selection.len()
        };
        if count == 0 {
            if (remote && m.shell.busy) || (liked && m.online.likes.pending > 0) {
                self.p.loading_full(
                    m,
                    rect(X, start, w, 120.),
                    if liked {
                        "正在同步我喜欢的音乐…"
                    } else {
                        "正在加载曲目…"
                    },
                    "首屏曲目就绪后立即展示",
                )?;
            } else {
                self.p.text(
                    if liked {
                        "点击歌曲旁的爱心，将它收藏到这里"
                    } else {
                        "暂无歌曲"
                    },
                    rect(X, start, w, 60.),
                    14.,
                    Center,
                    ink(m),
                    0.6,
                )?;
                if remote {
                    self.material_button(
                        m,
                        rect(X + (w - 88.) * 0.5, start + 62., 88., 32.),
                        "重试",
                        Cmd::ReloadDetail,
                        Variant::Standalone,
                    )?;
                }
            }
            return Ok(start + 122.);
        }
        let end = self.track_grid(
            m,
            start,
            if remote {
                rows::Group::Remote
            } else {
                rows::Group::Selection
            },
        )?;
        if liked {
            if end < self.h + 280. && !m.online.likes_failed() {
                m.online.more_likes();
            }
            let r = rect(X + (w - 116.) * 0.5, end + 12., 116., 32.);
            if m.online.likes.pending > 0 {
                self.p.loading_compact(
                    m,
                    rect(X, end + 12., w, 32.),
                    "正在加载更多曲目…",
                    true,
                    1.,
                )?;
            } else if m.online.likes_failed() || m.online.has_more_likes() {
                let (label, cmd) = if m.online.likes_failed() {
                    ("重新同步", Cmd::SyncLikes)
                } else {
                    ("加载更多", Cmd::MoreLikes)
                };
                if r.bottom > 0. && r.top < self.h {
                    self.material_button(m, r, label, cmd, Variant::Standalone)?;
                }
            } else {
                return Ok(end);
            }
            return Ok(end + 52.);
        }
        if remote {
            self.detail_pagination_footer(m, end, w)
        } else {
            Ok(end)
        }
    }

    fn library_tools(&self, m: &mut Model, r: Rect, zone: Rect) -> Result<()> {
        // 头部下方按钮区的热区固定，经过按钮与间隙时不反复触发。
        m.shell.detail_zone = Some(zone);
        let opacity = m.shell.detail_tools.v;
        if opacity < 0.001 {
            return Ok(());
        }
        let before = m.hotspots.len();
        self.p
            .layer(rect(r.left - 6., r.top - 6., 170., 49.), 0., opacity)?;
        let result = (|| {
            label(
                &self.p,
                m,
                rect(r.left, r.top, 94., 37.),
                "随机播放",
                Cmd::DetailPlay(true),
            )?;
            icon(
                &self.p,
                m,
                rect(r.left + 101., r.top, 37., 37.),
                "\u{e72c}",
                Cmd::ReloadDetail,
            )
        })();
        self.p.pop();
        if !inside(zone, m.cursor.0, m.cursor.1) {
            m.hotspots.truncate(before);
        }
        result
    }
    fn review_favorites(&mut self, m: &mut Model, y: f32, n: usize) -> Result<f32> {
        if m.shell.old_likes_scope.as_ref() == Some(&m.online.selected) {
            self.p.text(
                &format!("找到 {n} 首旧版收藏，仅恢复到本机"),
                rect(X, y, self.w - X - 240., 32.),
                12.,
                Text,
                ink(m),
                0.83,
            )?;
            primary(
                &self.p,
                m,
                rect(self.w - 228., y, 102., 32.),
                "恢复到本机",
                Cmd::RestoreOldLikes,
            )?;
            label(
                &self.p,
                m,
                rect(self.w - 116., y, 80., 32.),
                "取消",
                Cmd::ReviewOldLikes(false),
            )?;
        } else if y + 28. > 0. {
            self.material_button(
                m,
                rect(X, y, 96., 28.),
                "找回旧版收藏",
                Cmd::ReviewOldLikes(true),
                Variant::Standalone,
            )?;
        }
        Ok(y + 44.)
    }
    pub(super) fn track_recommendations(&self, m: &mut Model, t: f32, remote: bool) -> Result<f32> {
        self.p
            .text("为你挑选", rect(X, t, 300., 32.), 22., Bold, ink(m), 1.)?;
        let group = if remote {
            rows::Group::Recommended
        } else {
            rows::Group::Selection
        };
        Ok(self.track_grid(m, t + 42., group)? + 20.)
    }
}
#[test]
fn summary_distinguishes_page_size_and_total() {
    assert_eq!(
        subtitle("", 1288, 50, true),
        "共 1288 首喜欢的曲目 · 已加载 50 首"
    );
    assert_eq!(subtitle("", 1288, 1288, true), "共 1288 首喜欢的曲目");
    assert_eq!(
        subtitle("音乐 · 创建的歌单", 506, 50, false),
        "音乐 · 创建的歌单 · 506 首 · 已加载 50 首"
    );
    assert_eq!(subtitle("音乐", 10, 10, false), "音乐 · 10 首");
}
