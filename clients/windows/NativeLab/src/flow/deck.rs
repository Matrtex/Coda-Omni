// 封面流保留当前唱片身份，按需加载插件歌单并限制本地回退卡片数量。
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
    pub(super) cover: String,
    pub(super) tracks: Vec<usize>,
    pub(super) shelf: Option<Shelf>,
    pub(super) recommend: Vec<usize>,
}

impl Item {
    fn local(key: String, title: String, subtitle: String, ids: Vec<usize>) -> Self {
        Self {
            key,
            title,
            subtitle,
            tracks: ids,
            ..Self::default()
        }
    }
}

fn fingerprint(m: &Model) -> u64 {
    let mut h = DefaultHasher::new();
    m.media.revision.hash(&mut h);
    m.count().hash(&mut h);
    m.media.favorites.len().hash(&mut h);
    m.media.favorites.first().hash(&mut h);
    for p in m.media.playlists.iter().take(8) {
        p.name.hash(&mut h);
        p.tracks.len().hash(&mut h);
        p.tracks.first().hash(&mut h);
    }
    m.online.selected.hash(&mut h);
    m.online.shelves.len().hash(&mut h);
    for item in m.online.shelves.iter().take(32) {
        (&item.source, &item.kind, &item.id, &item.name, &item.cover).hash(&mut h);
    }
    m.online.recommend.len().hash(&mut h);
    for track in m.online.recommend.iter().take(16) {
        (&track.source, &track.id, &track.cover).hash(&mut h);
    }
    h.finish()
}

fn deck(m: &Model) -> Vec<Item> {
    let mut items = Vec::new();
    if !m.media.favorites.is_empty() {
        items.push(Item::local(
            "liked".into(),
            "我喜欢的音乐".into(),
            format!("{} 首红心收藏", m.media.favorites.len()),
            m.media.favorites.clone(),
        ));
    }
    for p in m.media.playlists.iter().take(8) {
        items.push(Item::local(
            format!("list:{}", p.name),
            p.name.clone(),
            format!("{} 首", p.tracks.len()),
            p.tracks.clone(),
        ));
    }
    let mut seen = HashSet::new();
    for (kind, kind_name, limit) in [
        ("liked", "红心收藏", 4),
        ("playlist", "歌单", 10),
        ("album", "专辑", 10),
    ] {
        for pl in m
            .online
            .shelves
            .iter()
            .filter(|pl| pl.kind == kind)
            .take(limit)
        {
            let key = format!("{}:{}:{}:{}", kind, pl.source.len(), pl.source, pl.id);
            if pl.name.trim().is_empty() || !seen.insert(key.clone()) {
                continue;
            }
            let source = m
                .online
                .plugins
                .iter()
                .find(|p| p.id == pl.source)
                .map_or("", |p| p.name.as_str());
            items.push(Item {
                key,
                title: pl.name.clone(),
                subtitle: if source.is_empty() {
                    kind_name.into()
                } else {
                    format!("{source} · {kind_name}")
                },
                cover: pl.cover.clone(),
                shelf: Some(pl.clone()),
                ..Item::default()
            });
        }
    }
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
                    cover: t.cover.clone(),
                    ..Item::default()
                });
                items.len() - 1
            });
            items[id].recommend.push(i);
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
                    Vec::new(),
                ));
                items.len() - 1
            });
            items[id].tracks.push(i);
        }
        for item in &mut items {
            if item.key.starts_with("rec:") || item.key.starts_with("album:") {
                let count = item.tracks.len() + item.recommend.len();
                item.subtitle = if item.subtitle.is_empty() {
                    format!("{count} 首")
                } else {
                    format!("{} · {count} 首", item.subtitle)
                };
            }
        }
    }
    for item in &mut items {
        if item.cover.is_empty() {
            if let Some(url) = item.tracks.iter().find_map(|i| m.shell.covers.get(i)) {
                item.cover.clone_from(url);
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
            // 异步补齐卡片时保持相机相对于活动唱片的位置，避免翻阅途中跳帧。
            flow.visual = (flow.visual + (active as f32 - flow.active as f32))
                .clamp(0., items.len().saturating_sub(1) as f32);
        } else {
            flow.visual = active as f32;
            flow.dragging = false;
        }
        flow.active = active;
        flow.items = items;
        flow.bound = None;
        flow.stamp = stamp;
    }

    pub fn sync_flow(&mut self) -> bool {
        let changed = self.shell.flow.stamp != fingerprint(self);
        if changed {
            self.reset_flow();
        }
        let open = self.shell.panel == Some(Panel::Flip) && !self.shell.leaving;
        let f = &mut self.shell.flow;
        let Some(card) = f.items.get(f.active) else {
            return changed;
        };
        if open || f.pending {
            if let Some(src) = &card.shelf {
                if f.loaded.as_ref() != Some(&card.key) {
                    f.loaded = Some(card.key.clone());
                    self.online.open(src.clone());
                    return true;
                }
                if open
                    && !self.online.songs.is_empty()
                    && self.online.can_prefetch()
                    && self.shell.offset + 582. >= self.online.songs.len() as f32 * 42.
                {
                    self.online.more();
                }
                if f.pending {
                    if !self.online.songs.is_empty() {
                        f.pending = false;
                        self.command(Cmd::Remote(0, false));
                        return true;
                    }
                    if !self.online.loading_content() {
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
                && !self.online.loading_content()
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
    }
}
