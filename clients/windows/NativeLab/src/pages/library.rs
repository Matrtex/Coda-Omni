// 收藏与歌单详情视图：封面主色融底、常规标题与自动反色曲目矩阵。
use super::{
    sources::{
        detail_hero::{DetailCoverSource, PosterHeroSpec},
        shared::Palette,
    },
    *,
};
use crate::{interactions::Kind, poster::DetailEntityKind};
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
            subtitle(
                "",
                m.online
                    .likes_count_for(n, m.media.local_favorites_count()),
                n,
                true,
            ),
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
        let mut detail_pal: Option<Palette> = None;
        let mut start = if !liked {
            // 在线歌单与本地歌单共用封面取色与标题排版。
            let (title, summary) = header(m);
            let local_custom_cover = match m.page {
                Page::Playlist(i) => m.media.playlists.get(i).and_then(|p| p.cover_image.clone()),
                _ => None,
            };
            let remote_cover = m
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
                });
            let cover_key = if local_custom_cover.is_some() {
                None
            } else if let Some(ref url) = remote_cover {
                Some(self.p.queue_remote(&mut m.online, url))
            } else if let Some(i) = m.shell.selection.first().copied() {
                self.p.queue_cover_priority(m, i);
                Some(i)
            } else {
                None
            };
            let grid = if let Some(ref custom) = local_custom_cover {
                self.p.custom_cover_grid(custom).map(|g| (*g).clone())
            } else {
                cover_key.and_then(|k| self.p.albums.cover_grid(k).cloned())
            };
            let entity_key = match (&m.page, m.shell.detail.as_ref()) {
                (Page::Remote, Some(d)) => format!("{}:{}", d.source, d.id),
                (Page::Playlist(i), _) => format!("local-playlist:{i}:{title}"),
                _ => format!("playlist:{title}"),
            };
            let tone = self.p.poster.resolve_palette(
                grid.as_ref(),
                &entity_key,
                &title,
                DetailEntityKind::Playlist,
                m.light,
                "",
            );
            let pal = Palette::from_detail_tone(&tone);
            detail_pal = Some(pal);
            self.paint_detail_backdrop(&tone)?;

            let cover_src = if let Some(ref custom) = local_custom_cover {
                DetailCoverSource::Custom(custom)
            } else if let Some(k) = cover_key {
                DetailCoverSource::AlbumKey(k)
            } else {
                DetailCoverSource::None
            };
            let desc = m
                .shell
                .detail
                .as_ref()
                .filter(|_| remote)
                .map(|d| d.bio.trim().to_owned())
                .unwrap_or_default();
            let mut next_y = self.cinematic_card_hero(
                m,
                y,
                &tone,
                PosterHeroSpec {
                    title: &title,
                    subtitle: "",
                    subtitle_cmd: None,
                    meta_line: &summary,
                    placeholder_glyph: "\u{e8d6}",
                    play_cmd: if remote {
                        Cmd::DetailPlay(false)
                    } else {
                        Cmd::PlayAll
                    },
                    shuffle_cmd: remote.then_some(Cmd::DetailPlay(true)),
                    show_info_orb: !desc.is_empty(),
                    info_active: m.shell.show_bio,
                    cover: cover_src,
                },
                true,
            )? + 12.;

            // 在线歌单简介折叠卡与刷新按钮，或本地自建歌单管理栏。
            if remote {
                if m.shell.show_bio && !desc.is_empty() {
                    let body_h = super::sources::shared::wrapped_text_height(
                        &desc,
                        w - 36.,
                        12.5,
                        20.,
                        10,
                    )
                    .max(20.);
                    let card_h = 14. + 22. + 6. + body_h + 14.;
                    let card = rect(X, next_y, w, card_h);
                    self.detail_status_card(tone.is_bright_backdrop, card)?;
                    self.p.text(
                        "歌单简介",
                        rect(X + 18., next_y + 14., 120., 22.),
                        13.5,
                        Bold,
                        pal.primary,
                        pal.primary_a,
                    )?;
                    self.p.wrapped(
                        &desc,
                        rect(X + 18., next_y + 42., w - 36., body_h),
                        12.5,
                        pal.secondary,
                        pal.secondary_a,
                    )?;
                    next_y += card_h + 16.;
                }
                let refresh_r = rect(X + w - 82., next_y - 4., 82., 28.);
                if refresh_r.bottom > 0. && refresh_r.top < self.h {
                    self.detail_pill_button(m, refresh_r, "刷新", Cmd::ReloadDetail, pal)?;
                }
            } else if let Page::Playlist(i) = m.page {
                let has_cover = local_custom_cover.is_some();
                let mut actions: Vec<(&str, f32, Cmd)> = vec![
                    (
                        if has_cover { "更换封面" } else { "自选封面" },
                        86.,
                        Cmd::PickPlaylistCover(i),
                    ),
                ];
                if has_cover {
                    actions.push(("移除封面", 86., Cmd::ClearPlaylistCover(i)));
                }
                actions.push(("重命名", 74., Cmd::Input(Edit::Rename(i))));
                actions.push(("导出 JSON", 90., Cmd::ExportPlaylist(i)));
                actions.push(("删除歌单", 86., Cmd::Pop(Panel::Delete(i))));
                let total_w: f32 =
                    actions.iter().map(|(_, bw, _)| *bw).sum::<f32>() + 8. * (actions.len() - 1) as f32;
                let mut bx = X + ((w - total_w) * 0.5).max(0.);
                for (lbl, bw, cmd) in actions {
                    self.detail_pill_button(m, rect(bx, next_y, bw, 32.), lbl, cmd, pal)?;
                    bx += bw + 8.;
                }
                next_y += 46.;
            }
            next_y + 10.
        } else {
            let top = y + 4.;
            if top + 148. > 0. {
                let art = rect(X, top, 148., 148.);
                self.p.liked_cover(art)?;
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
                self.primary_play_pill(m, rect(x, by, 120., 37.), "播放全部", Cmd::PlayAll)?;
                if m.online.can_sync_likes() {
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
                }
            }
            self.favorites_sort_bar(m, top + 168., w)?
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
        let empty_ink = detail_pal.map_or_else(|| ink(m), |p| p.primary);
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
                    empty_ink,
                    0.65,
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
        let end = self.track_grid_themed(
            m,
            start,
            if remote {
                rows::Group::Remote
            } else {
                rows::Group::Selection
            },
            detail_pal,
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

    fn detail_pill_button(
        &self,
        m: &mut Model,
        r: Rect,
        text: &str,
        cmd: Cmd,
        pal: Palette,
    ) -> Result<()> {
        let action = Action::Do(cmd);
        m.register(r, action);
        let (face, hover, _) = m.effect(Kind::Button, action, r);
        let radius = (face.bottom - face.top) * 0.5;
        self.p.fill(face, radius, pal.badge, pal.badge_a + 0.08 * hover);
        self.p.edge(face, radius, pal.primary, 0.14 + 0.10 * hover);
        self.p
            .text(text, face, 12., CenterBold, pal.primary, pal.primary_a)
    }

    #[allow(dead_code)]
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
            .text("为你挑选", rect(X, t, 300., 32.), 20., Bold, ink(m), 1.)?;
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
