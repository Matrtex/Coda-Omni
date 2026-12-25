// 只从有专辑归属的音轨和真实专辑条目创建墙面，按唱片身份和封面去重。
use super::*;
use crate::{model::Page, online::Shelf};
use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

const NAME_TOKENS: &[&str] = &[
    "歌单",
    "播放列表",
    "收藏夹",
    "我喜欢的",
    "私人雷达",
    "每日推荐",
    "日推",
    "红心",
    "自建",
    "网友自制",
    "个人收藏",
    "合集",
    "合辑",
    "大合集",
    "精选集",
    "串烧",
    "慢摇",
    "土嗨",
    "喊麦",
    "车载",
    "广场舞",
    "铃声",
    "彩铃",
    "抖音热歌",
    "抖音神曲",
    "网红神曲",
    "网络热歌",
    "热歌榜",
    "飙升榜",
    "新歌榜",
    "原创榜",
    "排行榜",
    "榜单",
    "电台",
    "播客",
    "有声书",
    "听书",
    "相声",
    "评书",
    "小品",
    "白噪音",
    "助眠",
    "冥想",
    "催眠",
    "asmr",
    "故事汇",
    "伴奏",
    "消音",
    "纯伴奏",
    "dj版",
    "dj舞曲",
    "dj串烧",
    "playlist",
    "compilation",
    "mixtape",
    "podcast",
    "audiobook",
    "karaoke",
    "ringtone",
    "white noise",
    "sleep sounds",
    "radio show",
    "top 100",
    "top 50",
    "my favorites",
    "liked songs",
];
const NAMES: &[&str] = &[
    "未知专辑",
    "unknown album",
    "unknown",
    "默认专辑",
    "未命名",
    "未命名专辑",
    "单曲",
    "single",
    "本地音乐",
    "local music",
    "音乐",
    "music",
    "歌曲",
    "默认",
];
const ARTISTS: &[&str] = &[
    "群星",
    "华语群星",
    "欧美群星",
    "日韩群星",
    "various artists",
    "various",
    "网络歌手",
    "未知歌手",
    "unknown artist",
    "unknown",
    "dj",
    "官方歌单",
    "编辑精选",
    "电台",
    "播客",
    "歌单",
    "music editorial",
];
const ARTIST_TOKENS: &[&str] = &[
    "歌单",
    "电台",
    "播客",
    "合集",
    "排行榜",
    "编辑精选",
    "playlist",
    "editorial",
    "podcast",
];
const COVER_TOKENS: &[&str] = &[
    "default_album",
    "default-album",
    "no_cover",
    "nocover",
    "placeholder",
    "playlist_default",
    "user_avatar",
    "/playlist/",
    "ugc_playlist",
];
const EXTENSIONS: &[&str] = &[
    ".mp3", ".flac", ".wav", ".m4a", ".aac", ".ogg", ".opus", ".wma", ".alac", ".ape",
];

pub(super) struct Album {
    pub(super) title: String,
    pub(super) artist: String,
    pub(super) local: Option<usize>,
    pub(super) online: Option<Shelf>,
}

fn clean(title: &str, artist: &str, online: bool) -> bool {
    let name = title.trim().to_lowercase();
    let author = artist.trim().to_lowercase();
    !name.is_empty()
        && name.encode_utf16().count() <= 96
        && !NAMES.contains(&name.as_str())
        && !NAME_TOKENS.iter().any(|s| name.contains(s))
        && !EXTENSIONS.iter().any(|s| name.ends_with(s))
        && (!online
            || (!author.is_empty()
                && !ARTISTS.contains(&author.as_str())
                && !ARTIST_TOKENS.iter().any(|s| author.contains(s))))
}

pub(crate) fn valid_album(s: &Shelf) -> bool {
    let url = s.cover.trim().to_lowercase();
    s.kind == "album"
        && !s.id.trim().is_empty()
        && !s.source.trim().is_empty()
        && clean(&s.name, &s.artist, true)
        && url.len() >= 6
        && !COVER_TOKENS.iter().any(|token| url.contains(token))
}

fn fingerprint(m: &Model) -> u64 {
    let mut h = DefaultHasher::new();
    let local = m.mosaic.library_only;
    (m.media.revision, m.count(), m.media.favorites.len(), local).hash(&mut h);
    if !local {
        m.online.selected.hash(&mut h);
        for list in [&m.online.shelves, &m.online.discovery] {
            list.len().hash(&mut h);
            for s in list.iter().filter(|s| s.kind == "album").take(240) {
                (&s.id, &s.source, &s.cover, &s.name, &s.artist).hash(&mut h);
            }
        }
        m.online.recommend.len().hash(&mut h);
        for s in m.online.recommend.iter().take(32) {
            (&s.album, &s.cover, &s.source).hash(&mut h);
        }
    }
    h.finish()
}

impl Model {
    pub(super) fn prepare_wall(&mut self) {
        if self.mosaic.source.as_ref() != Some(&self.online.selected) {
            self.mosaic.source = Some(self.online.selected.clone());
            self.mosaic.cursor = 0;
            self.mosaic.last_probe = None;
            self.mosaic.stamp = None;
            self.mosaic.reset();
        }
        let stamp = fingerprint(self);
        if self.mosaic.stamp == Some(stamp) {
            return;
        }
        let mut pool = Vec::new();
        let mut seen = HashSet::new();
        let mut covers = HashSet::new();
        if !self.mosaic.library_only {
            let shelves = self
                .online
                .shelves
                .iter()
                .chain(&self.online.discovery)
                .filter(|s| s.kind == "album");
            let supplied = shelves.clone().take(24).count();
            let shelves = shelves.cloned();
            let extra = self.online.recommend.iter().filter_map(|t| t.album_shelf());
            for s in shelves.chain(extra.take(if supplied < 24 { usize::MAX } else { 0 })) {
                if pool.len() == 240 {
                    break;
                }
                if !valid_album(&s) {
                    continue;
                }
                let url = s.cover.trim().to_lowercase();
                let key = (s.source.to_lowercase(), s.id.to_lowercase());
                let canonical = url.split(['?', '#']).next().unwrap_or_default().to_owned();
                if !seen.insert(key) || !covers.insert(canonical) {
                    continue;
                }
                pool.push(Album {
                    title: s.name.clone(),
                    artist: s.artist.clone(),
                    local: None,
                    online: Some(s),
                });
            }
        }
        if pool.len() < 16 {
            let mut seen = HashSet::new();
            for id in self.media.favorites.iter().copied().chain(0..self.count()) {
                if pool.len() >= 240 {
                    break;
                }
                let (title, artist) = if self.demo() {
                    self.info(id)
                } else {
                    let Some(t) = self.media.tracks.get(id) else {
                        continue;
                    };
                    if t.path.as_os_str().is_empty() {
                        continue;
                    }
                    (t.album.as_str(), t.artist.as_str())
                };
                if !clean(title, artist, false)
                    || !seen.insert((title.to_lowercase(), artist.to_lowercase()))
                {
                    continue;
                }
                pool.push(Album {
                    title: title.to_owned(),
                    artist: artist.to_owned(),
                    local: Some(id),
                    online: None,
                });
            }
        }
        let wall = &mut self.mosaic;
        // 首批和手动重排分别洗牌；后台流式到达的专辑只在旧顺序尾部追加。
        let initial = wall.stamp.is_none() || wall.pool.is_empty();
        if initial {
            wall.reset();
            pool.sort_by_cached_key(|item| {
                let mut h = DefaultHasher::new();
                (wall.seed, &item.artist, &item.title, item.local).hash(&mut h);
                h.finish()
            });
        } else {
            let same = |a: &Album, b: &Album| {
                a.local == b.local
                    && a.title == b.title
                    && a.artist == b.artist
                    && a.online.as_ref().map(|s| (&s.source, &s.id))
                        == b.online.as_ref().map(|s| (&s.source, &s.id))
            };
            let mut kept = Vec::with_capacity(pool.len());
            for old in &wall.pool {
                if let Some(pos) = pool.iter().position(|item| same(item, old)) {
                    kept.push(pool.remove(pos));
                } else {
                    // 资料库发生删除或资源失效时丢弃旧命中，不允许错开相同索引的新专辑。
                    wall.assigned.clear();
                    wall.caption = None;
                    wall.hover = None;
                    wall.scales.clear();
                }
            }
            kept.append(&mut pool);
            pool = kept;
        }
        let previous = wall.pool.len();
        wall.stamp = Some(stamp);
        wall.pool = pool;
        let cap = if initial {
            if wall.library_only {
                48
            } else {
                64
            }
        } else {
            wall.count + wall.pool.len().saturating_sub(previous).min(18)
        };
        wall.count = wall.pool.len().min(cap.max(1));
    }

    pub(super) fn request_albums(&mut self) {
        let w = &mut self.mosaic;
        let browse_page = self.page == Page::Wall
            || (self.page == Page::Search && self.shell.query.trim().is_empty());
        if !browse_page || self.stage.open || w.library_only || w.count >= 240 || !self.online.ready
        {
            return;
        }
        let need_hot = w.last_probe.is_none() && self.online.hot_words.is_empty();
        let initial = w.last_probe.is_none() && (w.count < 24 || need_hot);
        if !(initial || w.force || w.more) {
            return;
        }
        if !w.force
            && w.last_probe
                .is_some_and(|last| last.elapsed().as_millis() < 900)
        {
            return;
        }
        if self.online.discover_albums(w.cursor) {
            w.last_probe = Some(std::time::Instant::now());
            w.cursor = w.cursor.wrapping_add(1);
            w.force = false;
            w.more = false;
        }
    }

    pub fn open_wall_album(&mut self, i: usize) {
        let Some(item) = self.mosaic.pool.get(i) else {
            return;
        };
        if let Some(s) = &item.online {
            self.shell.heading.clone_from(&s.name);
            self.online.open(s.clone());
            self.navigate(Page::Remote);
        } else if let Some(id) = item.local {
            if self.demo() {
                self.click(Action::Select(id));
            } else {
                self.navigate(Page::Album(id));
            }
        }
    }
}

#[test]
fn filter_rejects_collections_and_empty_album_names() {
    assert!(!clean("未知专辑", "", false));
    assert!(!clean("原创榜", "音乐人", true));
    assert!(!clean("第一张", "", true));
    assert!(clean("第一张", "乐手", true));
}
