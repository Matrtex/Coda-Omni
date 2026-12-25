// 新发现页数据聚合与防重入拉取：严格按来源隔离并去重单曲、歌手与专辑。
use super::super::{
    badges::resolve_badge,
    search::SongRowItem,
    search_sections::{AlbumCard, ArtistCard},
};
use crate::{
    model::{Action, Model},
    shell::Cmd,
};
use std::collections::HashSet;

pub(super) struct DiscoverData {
    pub(super) songs: Vec<SongRowItem>,
    pub(super) artists: Vec<ArtistCard>,
    pub(super) albums: Vec<AlbumCard>,
}

impl DiscoverData {
    pub(super) fn is_empty(&self) -> bool {
        self.songs.is_empty() && self.artists.is_empty() && self.albums.is_empty()
    }
}

fn source_visible(selected: &str, source: &str) -> bool {
    selected.is_empty() || source.eq_ignore_ascii_case(selected)
}

/// 复用真实模型状态聚合新发现三段内容，严格校验来源隔离与歌手/专辑精确标识。
pub(super) fn collect_discover_data(m: &Model) -> DiscoverData {
    if !m.online.explore_topic.is_empty()
        && (!m.online.songs.is_empty()
            || m.online
                .results
                .iter()
                .any(|s| matches!(s.kind.as_str(), "album" | "artist")))
    {
        return topic_rows(m);
    }
    let selected = m.online.selected.as_str();

    let mut songs: Vec<SongRowItem> = m
        .online
        .recommend
        .iter()
        .enumerate()
        .filter(|(_, s)| source_visible(selected, &s.source))
        .map(|(index, _)| SongRowItem::Online {
            index,
            recommend: true,
        })
        .collect();
    if songs.is_empty() && selected.is_empty() {
        songs.extend(m.shell.selection.iter().copied().map(SongRowItem::Local));
    }

    let artists = collect_artists(m, selected);
    let albums = collect_albums(m, selected);
    DiscoverData {
        songs,
        artists,
        albums,
    }
}

fn collect_artists(m: &Model, selected: &str) -> Vec<ArtistCard> {
    let mut artists = Vec::new();
    let mut seen = HashSet::<(String, String)>::new();
    for (i, shelf) in m.online.shelves.iter().enumerate() {
        if shelf.account || shelf.kind != "artist" || !source_visible(selected, &shelf.source) {
            continue;
        }
        let key = (
            shelf.source.to_ascii_lowercase(),
            shelf.id.to_ascii_lowercase(),
        );
        if seen.insert(key) {
            artists.push(ArtistCard {
                name: shelf.name.clone(),
                cover: shelf.cover.clone(),
                source: shelf.source.clone(),
                action: Action::Do(Cmd::Shelf(i, false)),
            });
            if artists.len() >= 28 {
                return artists;
            }
        }
    }
    for (i, song) in m.online.recommend.iter().enumerate() {
        if !source_visible(selected, &song.source) {
            continue;
        }
        let Some(shelf) = song.artist_shelf() else {
            continue;
        };
        let key = (
            shelf.source.to_ascii_lowercase(),
            shelf.id.to_ascii_lowercase(),
        );
        if seen.insert(key) {
            artists.push(ArtistCard {
                name: shelf.name,
                cover: String::new(),
                source: shelf.source,
                action: Action::Do(Cmd::SongDetail(i, true, true)),
            });
            if artists.len() >= 28 {
                return artists;
            }
        }
    }
    for (i, shelf) in m.online.shelves.iter().enumerate() {
        if shelf.account || shelf.kind != "album" || !source_visible(selected, &shelf.source) {
            continue;
        }
        let Some(artist_shelf) = shelf.artist_shelf() else {
            continue;
        };
        let key = (
            artist_shelf.source.to_ascii_lowercase(),
            artist_shelf.id.to_ascii_lowercase(),
        );
        if seen.insert(key) {
            artists.push(ArtistCard {
                name: artist_shelf.name,
                cover: String::new(),
                source: artist_shelf.source,
                action: Action::Do(Cmd::ShelfArtist(i, false)),
            });
            if artists.len() >= 28 {
                break;
            }
        }
    }
    artists
}

fn collect_albums(m: &Model, selected: &str) -> Vec<AlbumCard> {
    let mut albums = Vec::new();
    let mut seen = HashSet::<(String, String)>::new();
    for (i, shelf) in m.online.discovery.iter().enumerate() {
        if !source_visible(selected, &shelf.source) {
            continue;
        }
        let key = (
            shelf.source.to_ascii_lowercase(),
            shelf.id.to_ascii_lowercase(),
        );
        if seen.insert(key) {
            let subtitle = if shelf.artist.is_empty() {
                resolve_badge(&shelf.source, &m.online.plugins).label
            } else {
                shelf.artist.clone()
            };
            albums.push(AlbumCard {
                name: shelf.name.clone(),
                subtitle,
                cover: shelf.cover.clone(),
                source: shelf.source.clone(),
                action: Action::Do(Cmd::DiscoveryAlbum(i)),
                artist_action: None,
            });
            if albums.len() >= 30 {
                return albums;
            }
        }
    }
    for (i, shelf) in m.online.shelves.iter().enumerate() {
        if shelf.account || shelf.kind != "album" || !source_visible(selected, &shelf.source) {
            continue;
        }
        let key = (
            shelf.source.to_ascii_lowercase(),
            shelf.id.to_ascii_lowercase(),
        );
        if seen.insert(key) {
            let subtitle = if shelf.artist.is_empty() {
                resolve_badge(&shelf.source, &m.online.plugins).label
            } else {
                shelf.artist.clone()
            };
            let artist_action = shelf
                .artist_shelf()
                .map(|_| Action::Do(Cmd::ShelfArtist(i, false)));
            albums.push(AlbumCard {
                name: shelf.name.clone(),
                subtitle,
                cover: shelf.cover.clone(),
                source: shelf.source.clone(),
                action: Action::Do(Cmd::Shelf(i, false)),
                artist_action,
            });
            if albums.len() >= 30 {
                return albums;
            }
        }
    }
    if albums.len() < 10 {
        for (i, song) in m.online.recommend.iter().enumerate() {
            if !source_visible(selected, &song.source) {
                continue;
            }
            let Some(album_shelf) = song.album_shelf() else {
                continue;
            };
            let key = (
                album_shelf.source.to_ascii_lowercase(),
                album_shelf.id.to_ascii_lowercase(),
            );
            if seen.insert(key) {
                let subtitle = if album_shelf.artist.is_empty() {
                    resolve_badge(&album_shelf.source, &m.online.plugins).label
                } else {
                    album_shelf.artist
                };
                let artist_action = song
                    .artist_shelf()
                    .map(|_| Action::Do(Cmd::SongDetail(i, true, true)));
                albums.push(AlbumCard {
                    name: album_shelf.name,
                    subtitle,
                    cover: album_shelf.cover,
                    source: album_shelf.source,
                    action: Action::Do(Cmd::SongDetail(i, true, false)),
                    artist_action,
                });
                if albums.len() >= 30 {
                    break;
                }
            }
        }
    }
    albums
}

pub(super) fn discover_subtitle(m: &Model, data: &DiscoverData) -> String {
    let scope = if m.online.selected.is_empty() {
        "跨平台聚合".to_owned()
    } else {
        m.online
            .plugins
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(&m.online.selected))
            .map(|p| p.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| m.online.selected.clone())
    };
    if !m.online.explore_topic.is_empty()
        && (!m.online.songs.is_empty() || !m.online.results.is_empty())
    {
        return format!(
            "{scope} · 随机探索 · 热门主题「{}」",
            m.online.explore_topic
        );
    }
    if m.shell.busy {
        return if data.is_empty() {
            "正在拉取各平台随机热门音乐…".to_owned()
        } else {
            format!("{scope} · 正在持续补全推荐内容…")
        };
    }
    if !m.online.selected.is_empty() {
        return if data.is_empty() {
            format!("{scope} · 随机探索单曲、歌手与专辑")
        } else {
            format!(
                "{scope} · {} 首单曲 · {} 位歌手 · {} 张专辑",
                data.songs.len(),
                data.artists.len(),
                data.albums.len()
            )
        };
    }
    "跨全平台随机探索单曲、歌手与专辑".to_owned()
}

pub(super) fn ensure_discover_feed(m: &mut Model) {
    m.online.explore(false);
}

fn topic_rows(m: &Model) -> DiscoverData {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut out = DiscoverData {
        songs: vec![],
        artists: vec![],
        albums: vec![],
    };
    let mut seen = HashSet::new();
    let key = |source: &str, id: &str| {
        let mut h = DefaultHasher::new();
        (m.online.explore_seed, source, id).hash(&mut h);
        h.finish()
    };
    let mut order: Vec<_> = m
        .online
        .songs
        .iter()
        .enumerate()
        .filter(|(_, s)| source_visible(&m.online.selected, &s.source))
        .collect();
    // 同一来源内部洗牌，迟到的平台只在末尾追加，不移动已显示的命中区。
    for group in order.chunk_by_mut(|a, b| a.1.source == b.1.source) {
        group.sort_by_cached_key(|(_, s)| key(&s.source, &s.id));
    }
    out.songs
        .extend(order.into_iter().map(|(index, _)| SongRowItem::Online {
            index,
            recommend: false,
        }));
    for (i, s) in m.online.results.iter().enumerate() {
        if !source_visible(&m.online.selected, &s.source)
            || !seen.insert((&s.source, &s.kind, &s.id))
        {
            continue;
        }
        let action = Action::Do(Cmd::Shelf(i, true));
        if s.kind == "artist" {
            out.artists.push(ArtistCard {
                name: s.name.clone(),
                cover: s.cover.clone(),
                source: s.source.clone(),
                action,
            });
        } else if s.kind == "album" {
            out.albums.push(AlbumCard {
                name: s.name.clone(),
                cover: s.cover.clone(),
                source: s.source.clone(),
                action,
                subtitle: if s.artist.is_empty() {
                    resolve_badge(&s.source, &m.online.plugins).label
                } else {
                    s.artist.clone()
                },
                artist_action: s
                    .artist_shelf()
                    .map(|_| Action::Do(Cmd::ShelfArtist(i, true))),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::online::{Plugin, Shelf, Song};

    #[test]
    fn discover_topic_avoids_repeat_and_keeps_indices_for_playback() {
        let mut m = Model::new();
        let mut plugin = Plugin::default();
        plugin.enabled = true;
        plugin.id = "one".into();
        m.online.plugins.push(plugin);
        m.online.ready = true;
        m.online.hot_words = vec!["日落".into(), "风".into()];
        m.online.explore(false);
        let first = m.online.explore_topic.clone();
        m.online.explore(true);
        assert_ne!(m.online.explore_topic, first);
        let mut song = Song::default();
        song.source = "one".into();
        song.id = "a".into();
        m.online.songs.push(song);
        ensure_discover_feed(&mut m);
        let data = collect_discover_data(&m);
        assert!(matches!(
            data.songs.as_slice(),
            [SongRowItem::Online {
                index: 0,
                recommend: false
            }]
        ));
        assert!(discover_subtitle(&m, &data).contains(&m.online.explore_topic));
        m.online.selected = "two".into();
        assert!(collect_discover_data(&m).songs.is_empty());
    }
    #[test]
    fn discover_collects_isolated_songs_artists_and_albums_without_duplicates() {
        let mut m = Model::new();
        {
            let mut row = Plugin::default();
            row.id = "alpha".into();
            row.name = "测试声源".into();
            row.enabled = true;
            m.online.plugins.push(row);
        }
        {
            let mut row = Song::default();
            row.title = "星海".into();
            row.artist = "歌手甲".into();
            row.album = "夜航".into();
            row.source = "alpha".into();
            row.id = "s1".into();
            m.online.recommend.push(row);
        }
        {
            let mut row = Song::default();
            row.title = "他源曲".into();
            row.artist = "歌手乙".into();
            row.album = "他源辑".into();
            row.source = "beta".into();
            row.id = "s2".into();
            m.online.recommend.push(row);
        }
        {
            let mut row = Shelf::default();
            row.name = "歌手甲".into();
            row.id = "ar1".into();
            row.source = "alpha".into();
            row.kind = "artist".into();
            m.online.shelves.push(row);
        }
        {
            let mut row = Shelf::default();
            row.name = "歌手甲重复".into();
            row.id = "AR1".into();
            row.source = "ALPHA".into();
            row.kind = "artist".into();
            m.online.shelves.push(row);
        }
        {
            let mut row = Shelf::default();
            row.name = "夜航".into();
            row.artist = "歌手甲".into();
            row.id = "al1".into();
            row.source = "alpha".into();
            row.kind = "album".into();
            m.online.discovery.push(row);
        }
        {
            let mut row = Shelf::default();
            row.name = "夜航重复".into();
            row.artist = "歌手甲".into();
            row.id = "AL1".into();
            row.source = "alpha".into();
            row.kind = "album".into();
            m.online.shelves.push(row);
        }

        let all = collect_discover_data(&m);
        assert_eq!(all.songs.len(), 2);
        assert_eq!(all.artists.len(), 1);
        assert_eq!(all.albums.len(), 1);

        m.online.selected = "alpha".into();
        let filtered = collect_discover_data(&m);
        assert_eq!(filtered.songs.len(), 1);
        assert_eq!(filtered.artists.len(), 1);
        assert_eq!(filtered.albums.len(), 1);
        assert!(discover_subtitle(&m, &filtered).contains("测试声源"));
    }
}
