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

fn normalize_album_token(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// 标准化封面地址用于去重：剥离本地代理包装、协议头、查询参数与常见尺寸后缀。
fn canonical_cover_key(raw: &str) -> String {
    let trimmed = raw.trim();
    let unwrapped = trimmed
        .strip_prefix("/api/proxy/image?url=")
        .and_then(|rest| rest.split('&').next())
        .map(percent_decode_basic)
        .unwrap_or_else(|| trimmed.to_owned());
    let lower = unwrapped.to_lowercase();
    let no_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .or_else(|| lower.strip_prefix("//"))
        .unwrap_or(&lower);
    no_scheme.split(['?', '#']).next().unwrap_or_default().to_owned()
}

fn percent_decode_basic(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = (bytes[i + 1] as char).to_digit(16);
            let lo = (bytes[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

fn album_identity_key(title: &str, artist: &str) -> (String, String) {
    (normalize_album_token(title), normalize_album_token(artist))
}

fn fingerprint(m: &Model) -> u64 {
    let mut h = DefaultHasher::new();
    let local = m.mosaic.library_only;
    (
        m.media.revision,
        m.count(),
        m.media.favorites.len(),
        m.media.history.len(),
        m.media.playlists.len(),
        m.shell.streams.len(),
        local,
    )
        .hash(&mut h);
    if local {
        for s in m.online.shelves.iter().filter(|s| s.account && s.kind == "playlist").take(64) {
            (&s.id, &s.source, &s.cover, &s.name).hash(&mut h);
        }
    } else {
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
    pub(crate) fn prepare_wall(&mut self) {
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
        let mut identities = HashSet::new();
        if !self.mosaic.library_only {
            let shelves = self
                .online
                .shelves
                .iter()
                .chain(&self.online.discovery)
                .filter(|s| s.kind == "album")
                .cloned();
            let extra = self.online.recommend.iter().filter_map(|t| t.album_shelf());
            let stream_albums = self
                .shell
                .streams
                .values()
                .filter(|s| self.online.selected.is_empty() || s.source == self.online.selected)
                .filter_map(|t| t.album_shelf());
            for s in shelves.chain(extra).chain(stream_albums) {
                if pool.len() == 240 {
                    break;
                }
                if !valid_album(&s) {
                    continue;
                }
                let key = (s.source.to_lowercase(), s.id.to_lowercase());
                let canonical = canonical_cover_key(&s.cover);
                let identity = album_identity_key(&s.name, &s.artist);
                if !seen.insert(key)
                    || (!canonical.is_empty() && !covers.insert(canonical))
                    || (!identity.0.is_empty() && !identities.insert(identity))
                {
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
        if self.mosaic.library_only {
            // 「你的资料库」聚合本地曲库、云端红心收藏、最近播放与云端自建/收藏歌单，杜绝本地文件为 0 时出现大片空白。
            for id in self
                .media
                .favorites
                .iter()
                .copied()
                .chain(self.media.history.iter().copied())
            {
                if pool.len() >= 240 {
                    break;
                }
                let Some(song) = self.shell.streams.get(&id) else {
                    continue;
                };
                if let Some(shelf) = song.album_shelf().filter(valid_album) {
                    let key = (shelf.source.to_lowercase(), shelf.id.to_lowercase());
                    let canonical = canonical_cover_key(&shelf.cover);
                    let identity = album_identity_key(&shelf.name, &shelf.artist);
                    if seen.insert(key)
                        && (canonical.is_empty() || covers.insert(canonical))
                        && (identity.0.is_empty() || identities.insert(identity))
                    {
                        pool.push(Album {
                            title: shelf.name.clone(),
                            artist: shelf.artist.clone(),
                            local: Some(id),
                            online: Some(shelf),
                        });
                    }
                } else if !song.cover.trim().is_empty() {
                    let display = if !song.album.trim().is_empty() {
                        &song.album
                    } else {
                        &song.title
                    };
                    let canonical = canonical_cover_key(&song.cover);
                    let identity = album_identity_key(display, &song.artist);
                    if (canonical.is_empty() || covers.insert(canonical))
                        && (identity.0.is_empty() || identities.insert(identity))
                    {
                        let mut synthetic = Shelf::default();
                        synthetic.cover.clone_from(&song.cover);
                        synthetic.name = display.to_owned();
                        synthetic.artist.clone_from(&song.artist);
                        synthetic.source.clone_from(&song.source);
                        pool.push(Album {
                            title: display.to_owned(),
                            artist: song.artist.clone(),
                            local: Some(id),
                            online: Some(synthetic),
                        });
                    }
                }
            }
            for s in self
                .online
                .shelves
                .iter()
                .filter(|s| s.account && s.kind == "playlist" && !s.cover.trim().is_empty())
            {
                if pool.len() >= 240 {
                    break;
                }
                let key = (s.source.to_lowercase(), s.id.to_lowercase());
                let canonical = canonical_cover_key(&s.cover);
                if seen.insert(key) && (canonical.is_empty() || covers.insert(canonical)) {
                    pool.push(Album {
                        title: s.name.clone(),
                        artist: if s.artist.is_empty() {
                            "我的歌单".into()
                        } else {
                            s.artist.clone()
                        },
                        local: None,
                        online: Some(s.clone()),
                    });
                }
            }
        }
        if self.mosaic.library_only || pool.len() < 48 {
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
                let identity = album_identity_key(title, artist);
                if !clean(title, artist, false) || !identities.insert(identity) {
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
            // 热门专辑窗口滚动淘汰、推荐来源扩充时，只解绑确实消失的唱片。
            // 同一专辑的展示名变化不应改变格子，标题也不能用作跨声源的身份键。
            let same = |a: &Album, b: &Album| match (&a.online, &b.online) {
                (Some(a), Some(b)) => a.source == b.source && a.id == b.id,
                (None, None) => a.local == b.local,
                _ => false,
            };
            let mut kept = Vec::with_capacity(pool.len());
            let mut indices = vec![None; wall.pool.len()];
            for (old_index, old) in wall.pool.iter().enumerate() {
                if let Some(pos) = pool.iter().position(|item| same(item, old)) {
                    indices[old_index] = Some(kept.len());
                    kept.push(pool.remove(pos));
                }
            }
            wall.assigned.retain(|_, id| {
                if let Some(n) = indices.get(*id).copied().flatten() {
                    *id = n;
                    true
                } else {
                    false
                }
            });
            wall.caption = wall
                .caption
                .and_then(|id| indices.get(id).copied().flatten());
            wall.hover = wall.hover.filter(|cell| wall.assigned.contains_key(cell));
            wall.scales
                .retain(|cell, _| wall.assigned.contains_key(cell));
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
            wall.count + wall.pool.len().saturating_sub(previous).min(24)
        };
        wall.count = wall.pool.len().min(cap.max(1));
        // 若此前候选池过小导致屏内已出现重复，池扩容后清空旧绑定以便立即重排为零重复视口。
        if !initial && wall.pool.len() > previous && previous < 64 {
            let unique_assigned: HashSet<usize> = wall.assigned.values().copied().collect();
            if unique_assigned.len() < wall.assigned.len() {
                wall.assigned.clear();
            }
        }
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
        let need_fill = w.count < 64 && w.cursor < 4;
        let initial = (w.last_probe.is_none() && need_hot) || need_fill;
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
            if !s.id.trim().is_empty() && !s.kind.trim().is_empty() {
                self.open_remote_detail(Some(s.clone()));
            } else if let Some(id) = item.local {
                self.click(Action::Select(id));
            }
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

#[test]
fn wall_detail_replaces_old_header_and_restores_nested_history() {
    let mut m = Model::new();
    m.navigate(Page::Wall);
    let album = |name: &str| {
        let mut item = Shelf::default();
        item.name = name.into();
        item.id = name.into();
        item.source = "fixture".into();
        item.kind = "album".into();
        item
    };
    m.shell.detail = Some(album("old"));
    m.mosaic.pool.push(Album {
        title: "first".into(),
        artist: "singer".into(),
        local: None,
        online: Some(album("first")),
    });
    m.open_wall_album(0);
    assert_eq!(m.page, Page::Remote);
    assert_eq!(m.shell.detail.as_ref().unwrap().id, "first");
    m.online.results.push(album("second"));
    m.scroll = 80.;
    m.command(crate::shell::Cmd::Shelf(0, true));
    m.command(crate::shell::Cmd::Back);
    assert_eq!(m.shell.detail.as_ref().unwrap().id, "first");
    assert_eq!(m.scroll, 80.);
    assert_eq!(m.online.results[0].id, "second");
    m.command(crate::shell::Cmd::Back);
    assert_eq!(m.page, Page::Wall);
}
