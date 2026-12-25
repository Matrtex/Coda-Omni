// 封面流卡片构建、平台与分组数量元信息格式化及按需云端曲目同步。
use super::Flow;
use crate::{
    model::Model,
    online::Shelf,
    shell::{Cmd, Panel},
};
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Default)]
pub struct Item {
    pub(super) key: String,
    pub(super) title: String,
    pub(super) subtitle: String,
    pub(super) has_count: bool,
    pub(super) cover: String,
    pub(super) cover_fallbacks: Vec<String>,
    pub(super) tracks: Vec<usize>,
    pub(super) shelf: Option<Shelf>,
    pub(super) recommend: Vec<usize>,
}

pub(super) fn push_cover_candidate(primary: &mut String, fallbacks: &mut Vec<String>, url: &str) {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return;
    }
    if primary.trim().is_empty() {
        *primary = trimmed.to_owned();
    } else if primary != trimmed
        && !fallbacks.iter().any(|existing| existing == trimmed)
        && fallbacks.len() < 4
    {
        fallbacks.push(trimmed.to_owned());
    }
}

impl Item {
    fn local(
        key: String,
        title: String,
        subtitle: String,
        has_count: bool,
        ids: Vec<usize>,
    ) -> Self {
        Self {
            key,
            title,
            subtitle,
            has_count,
            tracks: ids,
            ..Self::default()
        }
    }

    pub(super) fn meta_line(&self, index: usize, total: usize) -> String {
        if self.subtitle.trim().is_empty() {
            format!("{} / {}", index + 1, total)
        } else {
            format!("{} · {} / {}", self.subtitle, index + 1, total)
        }
    }
}

fn source_name<'a>(m: &'a Model, source_id: &str) -> &'a str {
    m.online
        .plugins
        .iter()
        .find(|p| p.id == source_id)
        .map_or("", |p| {
            let trimmed = p.name.trim();
            if trimmed.is_empty() {
                p.id.as_str()
            } else {
                trimmed
            }
        })
}

fn join_parts(parts: &[&str], count: Option<u64>) -> (String, bool) {
    let mut out = Vec::with_capacity(parts.len() + 1);
    for &part in parts {
        let trimmed = part.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_string());
        }
    }
    let has_count = if let Some(n) = count.filter(|&n| n > 0) {
        out.push(format!("{n} 首"));
        true
    } else {
        false
    };
    (out.join(" · "), has_count)
}

pub(super) fn shelf_subtitle(m: &Model, pl: &Shelf) -> (String, bool) {
    let platform = source_name(m, &pl.source);
    let count = pl.track_count.filter(|&n| n > 0);
    match pl.kind.as_str() {
        "liked" => join_parts(&[platform, "红心收藏"], count),
        "playlist" if pl.account => {
            let group = pl.group.trim();
            let group = if group.is_empty() {
                "创建的歌单"
            } else {
                group
            };
            join_parts(&[platform, group], count)
        }
        "playlist" => {
            let group = pl.group.trim();
            let group = if group.is_empty() {
                "精选歌单"
            } else {
                group
            };
            join_parts(&[platform, group], count)
        }
        "album" => {
            let artist = pl.artist.trim();
            let label = if artist.is_empty() { "专辑" } else { artist };
            join_parts(&[platform, label], count)
        }
        _ => join_parts(&[platform, pl.group.trim()], count),
    }
}

fn fingerprint(m: &Model) -> u64 {
    let mut h = DefaultHasher::new();
    m.media.revision.hash(&mut h);
    m.media.list_revision.hash(&mut h);
    m.media.favorites_revision.hash(&mut h);
    m.count().hash(&mut h);
    m.shell.ui_rev.hash(&mut h);
    m.shell.covers.len().hash(&mut h);
    m.shell.streams.len().hash(&mut h);
    m.media.favorites.len().hash(&mut h);
    for &id in m.media.favorites.iter().take(4) {
        id.hash(&mut h);
        m.shell.covers.get(&id).hash(&mut h);
        m.shell.streams.get(&id).map(|s| &s.cover).hash(&mut h);
    }
    for p in m.media.playlists.iter().take(8) {
        p.name.hash(&mut h);
        p.tracks.len().hash(&mut h);
        for &id in p.tracks.iter().take(4) {
            id.hash(&mut h);
            m.shell.covers.get(&id).hash(&mut h);
            m.shell.streams.get(&id).map(|s| &s.cover).hash(&mut h);
        }
    }
    m.online.selected.hash(&mut h);
    for plugin in &m.online.plugins {
        (&plugin.id, &plugin.name).hash(&mut h);
    }
    m.online.shelves.len().hash(&mut h);
    for item in m.online.shelves.iter().take(64) {
        (
            &item.source,
            &item.kind,
            &item.id,
            &item.name,
            &item.cover,
            item.account,
            &item.group,
            item.track_count,
            &item.artist,
        )
            .hash(&mut h);
    }
    m.online.recommend.len().hash(&mut h);
    for track in m.online.recommend.iter().take(32) {
        (&track.source, &track.id, &track.album, &track.cover).hash(&mut h);
    }
    h.finish()
}

fn push_shelf(
    m: &Model,
    items: &mut Vec<Item>,
    seen: &mut HashSet<String>,
    bucket: &str,
    pl: &Shelf,
) -> bool {
    if pl.name.trim().is_empty() {
        return false;
    }
    let key = format!("{}:{}:{}:{}", bucket, pl.source.len(), pl.source, pl.id);
    if !seen.insert(key.clone()) {
        return false;
    }
    let (subtitle, has_count) = shelf_subtitle(m, pl);
    items.push(Item {
        key,
        title: pl.name.clone(),
        subtitle,
        has_count,
        cover: pl.cover.clone(),
        shelf: Some(pl.clone()),
        ..Item::default()
    });
    true
}

fn deck(m: &Model) -> Vec<Item> {
    let mut items = Vec::new();
    let mut seen = HashSet::new();

    // 1. 红心收藏（本地优先，其次云端账户红心）
    if !m.media.favorites.is_empty() {
        items.push(Item::local(
            "liked".into(),
            "我喜欢的音乐".into(),
            format!("{} 首红心收藏", m.media.favorites.len()),
            true,
            m.media.favorites.clone(),
        ));
    }
    for pl in m
        .online
        .shelves
        .iter()
        .filter(|pl| pl.kind == "liked")
        .take(4)
    {
        push_shelf(m, &mut items, &mut seen, "liked", pl);
    }

    // 2. 用户歌单（对齐正式端 UserPlaylists.Take(8)：先云端账户歌单，再补齐本地自建歌单）
    let mut user_playlists = 0usize;
    for pl in m
        .online
        .shelves
        .iter()
        .filter(|pl| pl.account && pl.kind == "playlist")
    {
        if user_playlists >= 8 {
            break;
        }
        if push_shelf(m, &mut items, &mut seen, "upl", pl) {
            user_playlists += 1;
        }
    }
    for p in m.media.playlists.iter() {
        if user_playlists >= 8 {
            break;
        }
        let key = format!("list:{}", p.name);
        if p.name.trim().is_empty() || !seen.insert(key.clone()) {
            continue;
        }
        let (subtitle, has_count) = if p.tracks.is_empty() {
            ("本地歌单".into(), false)
        } else {
            (format!("本地歌单 · {} 首", p.tracks.len()), true)
        };
        items.push(Item::local(
            key,
            p.name.clone(),
            subtitle,
            has_count,
            p.tracks.clone(),
        ));
        user_playlists += 1;
    }

    // 3. 推荐歌单（对齐正式端 RecommendPlaylists.Take(10)）
    let mut rec_playlists = 0usize;
    for pl in m
        .online
        .shelves
        .iter()
        .filter(|pl| !pl.account && pl.kind == "playlist")
    {
        if rec_playlists >= 10 {
            break;
        }
        if push_shelf(m, &mut items, &mut seen, "rpl", pl) {
            rec_playlists += 1;
        }
    }

    // 4. 推荐专辑（对齐正式端 RecommendAlbums.Take(10)）
    let mut rec_albums = 0usize;
    for pl in m
        .online
        .shelves
        .iter()
        .filter(|pl| !pl.account && pl.kind == "album")
    {
        if rec_albums >= 10 {
            break;
        }
        if push_shelf(m, &mut items, &mut seen, "alb", pl) {
            rec_albums += 1;
        }
    }

    // 5. 卡片不足 4 张时按专辑归并推荐单曲与本地曲库（上限 16 张）
    if items.len() < 4 {
        let mut by_album = HashMap::new();
        for (i, t) in m.online.recommend.iter().enumerate() {
            let title = if t.album.trim().is_empty() {
                &t.title
            } else {
                &t.album
            };
            if title.trim().is_empty() {
                continue;
            }
            let identity = (&t.source, title);
            if !by_album.contains_key(&identity) && items.len() >= 16 {
                continue;
            }
            let id = *by_album.entry(identity).or_insert_with(|| {
                items.push(Item {
                    key: format!("rec:{}:{}:{title}", t.source.len(), t.source),
                    title: title.clone(),
                    subtitle: t.artist.clone(),
                    cover: t.cover.trim().to_owned(),
                    ..Item::default()
                });
                items.len() - 1
            });
            let entry = &mut items[id];
            push_cover_candidate(&mut entry.cover, &mut entry.cover_fallbacks, &t.cover);
            entry.recommend.push(i);
        }
        let mut by_album = HashMap::new();
        for i in 0..m.count() {
            let (title, artist) = m.info(i);
            let album = if let Some(t) = m.media.tracks.get(i) {
                if t.path.as_os_str().is_empty() {
                    continue;
                }
                if t.album.trim().is_empty() {
                    title
                } else {
                    &t.album
                }
            } else {
                title
            };
            if album.trim().is_empty() || !by_album.contains_key(album) && items.len() >= 16 {
                continue;
            }
            let id = *by_album.entry(album).or_insert_with(|| {
                items.push(Item::local(
                    format!("album:{album}"),
                    album.into(),
                    artist.into(),
                    false,
                    Vec::new(),
                ));
                items.len() - 1
            });
            items[id].tracks.push(i);
        }
        for item in &mut items {
            if item.key.starts_with("rec:") || item.key.starts_with("album:") {
                let count = item.tracks.len() + item.recommend.len();
                item.has_count = count > 0;
                item.subtitle = if item.subtitle.is_empty() {
                    format!("{count} 首")
                } else {
                    format!("{} · {count} 首", item.subtitle)
                };
            }
        }
    }

    for item in &mut items {
        for &track_id in &item.tracks {
            if let Some(url) = m.shell.covers.get(&track_id) {
                push_cover_candidate(&mut item.cover, &mut item.cover_fallbacks, url);
            }
            if let Some(song) = m.shell.streams.get(&track_id) {
                push_cover_candidate(&mut item.cover, &mut item.cover_fallbacks, &song.cover);
            }
            if !item.cover.is_empty() && item.cover_fallbacks.len() >= 4 {
                break;
            }
        }
        for &rec_idx in &item.recommend {
            if let Some(song) = m.online.recommend.get(rec_idx) {
                push_cover_candidate(&mut item.cover, &mut item.cover_fallbacks, &song.cover);
            }
        }
        if let Some(shelf) = item.shelf.as_ref() {
            if shelf.kind == "liked" {
                for &track_id in &m.media.favorites {
                    if m.shell
                        .streams
                        .get(&track_id)
                        .is_some_and(|s| s.source == shelf.source)
                    {
                        if let Some(url) = m.shell.covers.get(&track_id) {
                            push_cover_candidate(&mut item.cover, &mut item.cover_fallbacks, url);
                        }
                        if let Some(song) = m.shell.streams.get(&track_id) {
                            push_cover_candidate(
                                &mut item.cover,
                                &mut item.cover_fallbacks,
                                &song.cover,
                            );
                        }
                    }
                    if !item.cover.is_empty() && item.cover_fallbacks.len() >= 4 {
                        break;
                    }
                }
            }
            if item.cover.is_empty() {
                for song in &m.online.recommend {
                    let matched = song.source == shelf.source
                        && (shelf.kind == "liked"
                            || (shelf.kind == "album"
                                && !song.album.is_empty()
                                && song.album == shelf.name));
                    if matched {
                        push_cover_candidate(
                            &mut item.cover,
                            &mut item.cover_fallbacks,
                            &song.cover,
                        );
                    }
                }
            }
        }
    }
    items
}

impl Model {
    pub fn reset_flow(&mut self) {
        let items = deck(self);
        let stamp = fingerprint(self);
        let flow = &mut self.shell.flow;
        let same = flow
            .items
            .get(flow.active)
            .and_then(|old| items.iter().position(|it| it.key == old.key));
        let initial = match items.len() {
            6.. => 3,
            4.. => 2,
            _ => 0,
        };
        let active = same.unwrap_or_else(|| {
            if flow.items.is_empty() {
                initial
            } else {
                flow.active.min(items.len().saturating_sub(1))
            }
        });
        if same.is_none() {
            flow.pending = false;
            flow.loaded = None;
            if self.shell.panel == Some(Panel::Flip) {
                self.shell.leaving = true;
            }
        }
        if same.is_some() {
            // 异步补齐卡片时保持相机相对于活动唱片的位置与速度，避免翻阅途中跳帧。
            flow.visual = (flow.visual + (active as f32 - flow.active as f32))
                .clamp(0., items.len().saturating_sub(1) as f32);
        } else {
            flow.visual = active as f32;
            flow.dragging = false;
            flow.motion.suspend();
        }
        flow.active = active;
        flow.items = items;
        flow.bound = None;
        flow.stamp = stamp;
        self.reapply_resolved_flow_covers();
    }

    pub fn sync_flow(&mut self) -> bool {
        let mut changed = self.shell.flow.stamp != fingerprint(self);
        if changed {
            self.reset_flow();
        }
        changed |= self.sync_flow_covers();
        let open = self.shell.panel == Some(Panel::Flip) && !self.shell.leaving;
        let f = &mut self.shell.flow;
        let active = f.active;
        let Some(card) = f.items.get(active) else {
            return changed;
        };
        if open || f.pending {
            if let Some(src) = card.shelf.clone() {
                let key = card.key.clone();
                if f.loaded.as_ref() != Some(&key) {
                    f.loaded = Some(key);
                    self.online.open(src);
                    return true;
                }
                if !card.has_count {
                    let resolved = self.online.page_total.filter(|&n| n > 0).or_else(|| {
                        (!self.online.songs.is_empty()).then_some(self.online.songs.len())
                    });
                    if let Some(total) = resolved {
                        if let Some(item) = f.items.get_mut(active) {
                            item.subtitle = if item.subtitle.is_empty() {
                                format!("{total} 首")
                            } else {
                                format!("{} · {total} 首", item.subtitle)
                            };
                            item.has_count = true;
                            changed = true;
                        }
                    }
                }
                if open
                    && !self.online.songs.is_empty()
                    && self.online.can_prefetch()
                    && self.shell.offset + 582.
                        >= self.online.songs.len() as f32 * super::flip::ROW_PITCH
                {
                    self.online.more();
                }
                if !self.online.songs.is_empty() {
                    if let Some(item) = f.items.get_mut(active) {
                        let cache = f.resolved_covers.entry(item.key.clone()).or_default();
                        for song in self.online.songs.iter().take(16) {
                            let had_cover = !item.cover.is_empty();
                            push_cover_candidate(
                                &mut item.cover,
                                &mut item.cover_fallbacks,
                                &song.cover,
                            );
                            let t = song.cover.trim();
                            if !t.is_empty() && !cache.iter().any(|u| u == t) && cache.len() < 4 {
                                cache.push(t.to_owned());
                            }
                            if !had_cover && !item.cover.is_empty() {
                                changed = true;
                            }
                        }
                    }
                }
                if f.pending {
                    if !self.online.songs.is_empty() {
                        f.pending = false;
                        self.command(Cmd::Remote(0, false));
                        return true;
                    }
                    if !self.online.loading_search() {
                        f.pending = false;
                    }
                }
            }
        }
        changed
    }

    pub fn play_flow(&mut self) {
        let f = &mut self.shell.flow;
        let Some(card) = f.items.get(f.active) else {
            return;
        };
        if let Some(&i) = card.tracks.first() {
            self.shell.selection.clone_from(&card.tracks);
            f.bound = Some(f.active);
            self.command(Cmd::Play(i));
        } else if let Some(&i) = card.recommend.first() {
            self.command(Cmd::Remote(i, true));
        } else if card.shelf.is_some() {
            f.pending = true;
            if f.loaded.as_ref() == Some(&card.key)
                && self.online.songs.is_empty()
                && !self.online.loading_search()
            {
                f.loaded = None;
            }
            self.sync_flow();
        } else {
            self.shell.notice("该唱片暂无可播放曲目");
        }
    }
}

impl Flow {
    pub fn suspend(&mut self) {
        self.dragging = false;
        self.pending = false;
        self.loaded = None;
        self.bound = None;
        self.visual = self.active as f32;
        self.motion.suspend();
    }
}
