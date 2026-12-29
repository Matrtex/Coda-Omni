// 保留先到平台的展示顺序，按来源增量修订推荐、资料库与详情，严格隔离账号与歌手 ID。
use super::{
    array, engine::Group, normalize_image_url, string, transport::escape, valid_id, DetailMeta,
    Online, Shelf, Song,
};
use serde_json::{json, Value};

impl Online {
    pub fn select(&mut self, index: Option<usize>) {
        let next = if let Some(i) = index {
            let Some(p) = self.plugins.get(i).filter(|p| p.enabled && !p.lx) else {
                self.status = "请选择已启用且支持检索的音乐源".into();
                return;
            };
            p.id.clone()
        } else {
            String::new()
        };
        if self.selected == next {
            return;
        }
        self.selected = next;
        self.clear_discovery();
        self.reset_search();
        self.keyword.clear();
        self.songs.clear();
        self.results.clear();
        self.load_home();
        self.load_library();
    }

    pub(super) fn available(&self, id: &str) -> bool {
        (self.selected.is_empty() || self.selected == id)
            && self
                .plugins
                .iter()
                .any(|p| !p.lx && p.enabled && p.id == id)
    }

    pub(super) fn load_home(&mut self) {
        self.cancel(Group::Home);
        self.cancel(Group::Library);
        let active: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| self.available(&p.id))
            .map(|p| p.id.clone())
            .collect();
        self.recommend.retain(|song| active.contains(&song.source));
        self.shelves.retain(|s| active.contains(&s.source));
        if active.is_empty() {
            return;
        }
        let mut url = "/api/recommend/stream".to_string();
        if !self.selected.is_empty() {
            url.push_str(&format!("?pluginId={}", escape(&self.selected)));
        }
        self.submit(Group::Home, move |task| {
            task.http.stream(&url, None, |row| {
                let source = string(&row["sourceId"]);
                if !valid_id(&source)
                    || !["tracks", "playlists", "albums"]
                        .iter()
                        .any(|k| row[*k].is_array())
                {
                    return Ok(());
                }
                let songs = songs(&row["tracks"], &source);
                let shelves = shelves(&row, &source, false);
                task.deliver(move |o| {
                    if !o.available(&source) {
                        return;
                    }
                    replace(&mut o.recommend, songs, |s| s.source == source);
                    replace(&mut o.shelves, shelves, |s| {
                        s.source == source && !s.account
                    });
                    o.content_rev = o.content_rev.wrapping_add(1);
                })
            })
        });
    }

    pub(super) fn load_library(&mut self) {
        self.cancel(Group::Library);
        let sources: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| p.logged_in && p.has_library && self.available(&p.id))
            .map(|p| (p.id.clone(), p.owner.clone(), p.epoch.clone()))
            .collect();
        self.shelves
            .retain(|s| !s.account || sources.iter().any(|(id, _, _)| id == &s.source));
        for (id, owner, epoch) in sources {
            self.submit(Group::Library, move |task| {
                let path = format!("/api/sources/{}/library?summary=true", escape(&id));
                let mut fetched = task.http.get(&path);
                if fetched.is_err() && task.active() {
                    // 启动并发抖动时短退避重试一次，避免瞬时 502 导致侧栏歌单空白或误报全局错误。
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    if task.active() {
                        fetched = task.http.get(&path);
                    }
                }
                let Ok(root) = fetched else {
                    // 保留已缓存歌单；若该平台尚无歌单，至少保底展示「我喜欢的音乐」入口而不弹通用报错。
                    return task.deliver(move |o| {
                        let same_session = o.plugins.iter().any(|p| {
                            p.id == id
                                && p.enabled
                                && !p.lx
                                && p.logged_in
                                && p.has_library
                                && p.owner == owner
                                && p.epoch == epoch
                        });
                        if o.available(&id)
                            && same_session
                            && !o.shelves.iter().any(|s| s.account && s.source == id)
                        {
                            o.shelves.push(Shelf {
                                name: "我喜欢的音乐".into(),
                                kind: "liked".into(),
                                source: id,
                                account: true,
                                ..Default::default()
                            });
                            o.content_rev = o.content_rev.wrapping_add(1);
                        }
                    });
                };
                if !root["playlists"].is_array() || !string(&root["error"]).is_empty() {
                    return Ok(());
                }
                let mut shelves = shelves(&root, &id, true);
                let has_playlist = shelves.iter().any(|s| s.kind == "playlist");
                if array(&root["playlists"]).next().is_some() && !has_playlist {
                    return Ok(());
                }
                shelves.insert(
                    0,
                    Shelf {
                        name: "我喜欢的音乐".into(),
                        kind: "liked".into(),
                        source: id.clone(),
                        account: true,
                        ..Default::default()
                    },
                );
                task.deliver(move |o| {
                    let same_session = o.plugins.iter().any(|p| {
                        p.id == id
                            && p.enabled
                            && !p.lx
                            && p.logged_in
                            && p.has_library
                            && p.owner == owner
                            && p.epoch == epoch
                    });
                    if o.available(&id) && same_session {
                        replace(&mut o.shelves, shelves, |s| s.account && s.source == id);
                        o.content_rev = o.content_rev.wrapping_add(1);
                    }
                })
            });
        }
    }

    pub fn open(&mut self, shelf: Shelf) {
        self.reset_search();
        self.keyword.clear();
        self.songs.clear();
        self.results.clear();
        // 指定歌曲的详情只校验其真实声源，首页筛选不影响历史和收藏中的跨平台跳转。
        if !self
            .plugins
            .iter()
            .any(|p| p.enabled && !p.lx && p.id == shelf.source)
        {
            self.status = "该音乐平台未启用，请前往音乐平台检查".into();
            return;
        }
        // 严格歌手路由：缺少精确歌手 ID 时拒绝按名字猜测跳转，避免进入同名歌手主页。
        if shelf.kind == "artist" && !valid_id(&shelf.id) {
            self.status = "缺少精确歌手 ID，无法打开歌手主页".into();
            return;
        }
        if self.paged || shelf.kind == "liked" {
            self.start_pages(shelf);
            return;
        }
        let session = (shelf.account || shelf.kind == "playlist")
            .then(|| self.session_token(&shelf.source))
            .flatten();
        self.submit(Group::Search, move |task| {
            let (tracks, results, meta) = legacy_detail(&task.http, &shelf)?;
            let expected_source = shelf.source.clone();
            task.deliver(move |o| {
                if let Some((owner, epoch)) = &session {
                    if !o.session_matches(&expected_source, owner, epoch) {
                        return;
                    }
                }
                o.songs = tracks;
                o.results = results;
                if meta.is_some() {
                    o.detail_meta = meta;
                }
                o.content_rev = o.content_rev.wrapping_add(1);
            })
        });
    }
}

pub(super) fn detail_image(item: &Value) -> String {
    [
        &item["avatarUrl"],
        &item["artist"]["avatarUrl"],
        &item["artist"]["coverUrl"],
        &item["coverUrl"],
        &item["avatar"],
        &item["picUrl"],
        &item["imgUrl"],
        &item["pic"],
    ]
    .into_iter()
    .map(|v| normalize_image_url(&string(v)))
    .find(|s| !s.is_empty())
    .unwrap_or_default()
}

pub(super) fn legacy_detail(
    client: &super::transport::Client,
    shelf: &Shelf,
) -> super::Result<(Vec<Song>, Vec<Shelf>, Option<DetailMeta>)> {
    let root = client.post(
        "/api/detail",
        &json!({
            "sourceId": shelf.source,
            "kind": shelf.kind,
            "id": shelf.id,
            "name": shelf.name,
            "artist": shelf.artist
        }),
    )?;
    let detail = &root["detail"];
    if detail["sourceId"]
        .as_str()
        .is_some_and(|id| id != shelf.source)
    {
        return Err("详情来源不匹配");
    }
    let items = ["songs", "tracks", "hotSongs"]
        .into_iter()
        .map(|k| &detail[k])
        .filter(|v| v.is_array())
        .max_by_key(|v| array(v).count())
        .ok_or("没有可用的曲目列表")?;
    let tracks = songs(items, &shelf.source);
    let results = shelves(detail, &shelf.source, false);
    let cover = detail_image(detail);
    let bio = biography(detail);
    let evidence = crate::poster::ArtistEvidence::for_shelf(&shelf.kind, detail);
    let meta = (!cover.is_empty() || !bio.is_empty() || !evidence.genres.is_empty()).then(|| DetailMeta {
        evidence,
        source: shelf.source.clone(),
        id: shelf.id.clone(),
        cover,
        bio,
    });
    Ok((tracks, results, meta))
}

impl Song {
    pub fn restored(source: String, id: String, t: &crate::media::Track) -> Self {
        Self::restored_with_cover(source, id, t, String::new())
    }

    pub fn restored_with_cover(
        source: String,
        id: String,
        t: &crate::media::Track,
        cover: String,
    ) -> Self {
        Self {
            source,
            id,
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            cover,
            duration: t.duration,
            ..Self::default()
        }
    }

    // 同一会话内的分页摘要可能省略封面、跳转标识或插件解析参数。
    pub fn fill_missing(&mut self, old: &Self) {
        if self.id != old.id || self.source != old.source {
            return;
        }
        for (new, previous) in [
            (&mut self.cover, &old.cover),
            (&mut self.artist_id, &old.artist_id),
            (&mut self.album_id, &old.album_id),
            (&mut self.artist, &old.artist),
            (&mut self.album, &old.album),
            (&mut self.title, &old.title),
        ] {
            if new.trim().is_empty() {
                new.clone_from(previous);
            }
        }
        if self.duration <= 0. {
            self.duration = old.duration;
        }
        if self.liked_at.is_none() {
            self.liked_at = old.liked_at;
        }
        if self.liked_rank.is_none() { self.liked_rank = old.liked_rank; }
        if self.popularity.is_none() { self.popularity = old.popularity; }
        if self.stream_data().is_none() {
            self.data.clone_from(&old.data);
        }
    }

    pub(super) fn request(&self) -> Value {
        json!({
            "id": self.id,
            "sourceId": self.source,
            "title": self.title,
            "artistId": self.artist_id,
            "artists": self.artist,
            "albumId": self.album_id,
            "albumName": self.album,
            "album": {"id": self.album_id, "name": self.album},
            "durationMs": (self.duration * 1000.).round() as i64,
            "data": self.data
        })
    }
}

pub(super) fn songs(items: &Value, source: &str) -> Vec<Song> {
    array(items)
        .filter_map(|item| {
            let id = string(&item["id"]);
            let title = string(&item["title"]);
            if id.is_empty() || title.is_empty() {
                return None;
            }
            let by = &item["artists"];
            let mut artist = string(by);
            if artist.is_empty() {
                artist = array(by)
                    .map(|a| {
                        if a.is_string() {
                            string(a)
                        } else {
                            string(&a["name"])
                        }
                    })
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" / ");
            }
            let mut artist_id = string(&item["artistId"]);
            if artist_id.is_empty() {
                artist_id = array(by)
                    .find_map(|a| {
                        let candidate = string(&a["id"]);
                        (!candidate.is_empty()).then_some(candidate)
                    })
                    .unwrap_or_default();
            }
            if artist_id.is_empty() {
                artist_id = string(&item["artist"]["id"]);
            }
            let album = [&item["albumName"], &item["album"], &item["album"]["name"]]
                .into_iter()
                .map(string)
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            let mut album_id = string(&item["albumId"]);
            if album_id.is_empty() {
                album_id = string(&item["album"]["id"]);
            }
            Some(Song {
                id,
                title,
                artist,
                album,
                artist_id,
                album_id,
                source: source.to_string(),
                cover: [
                    &item["coverUrl"],
                    &item["picUrl"],
                    &item["album"]["coverUrl"],
                    &item["album"]["picUrl"],
                ]
                .into_iter()
                .map(|v| normalize_image_url(&string(v)))
                .find(|s| !s.is_empty())
                .unwrap_or_default(),
                duration: item["durationMs"].as_f64().unwrap_or_default().max(0.) / 1000.,
                liked_at: crate::media::parse_liked_at(item),
                liked_rank: None,
                popularity: super::ops::parse_popularity(&item["popularity"]),
                data: item["data"].clone(),
            })
        })
        .take(5000)
        .collect()
}

fn biography(item: &Value) -> String {
    let mut parts = Vec::new();
    let aliases = array(&item["aliases"])
        .chain(array(&item["alias"]))
        .take(4)
        .filter_map(|v| v.as_str())
        .collect::<Vec<_>>();
    if !aliases.is_empty() {
        parts.push(format!("别名 {}", aliases.join(" / ")));
    }
    if let Some(fans) = item["fansCount"]
        .as_u64()
        .or_else(|| item["fanCount"].as_u64())
    {
        parts.push(format!("{fans} 位听众关注"));
    }
    if let Some(desc) = ["description", "briefDesc", "bio"]
        .iter()
        .filter_map(|k| item[*k].as_str())
        .find(|s| !s.trim().is_empty())
    {
        parts.push(
            desc.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(500)
                .collect(),
        );
    }
    parts.join(" · ").chars().take(600).collect()
}
pub(super) fn shelves(row: &Value, source: &str, account: bool) -> Vec<Shelf> {
    let mut entries = Vec::new();
    for (key, kind) in [
        ("playlists", "playlist"),
        ("albums", "album"),
        ("artists", "artist"),
    ] {
        for item in array(&row[key]).take(2000) {
            let id = string(&item["id"]);
            let mut name = string(&item["name"]);
            if name.is_empty() {
                name = string(&item["title"]);
            }
            if id.is_empty() || name.is_empty() {
                continue;
            }
            if kind == "artist" && !valid_id(&id) {
                continue;
            }
            let artist = [
                &item["artistName"],
                &item["artist"]["name"],
                &item["artist"],
                &item["creatorName"],
            ]
            .into_iter()
            .map(string)
            .find(|s| !s.is_empty())
            .unwrap_or_else(|| {
                array(&item["artists"])
                    .map(|a| {
                        if a.is_string() {
                            string(a)
                        } else {
                            string(&a["name"])
                        }
                    })
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" / ")
            });
            let mut artist_id = string(&item["artistId"]);
            if artist_id.is_empty() {
                artist_id = string(&item["artist"]["id"]);
            }
            if artist_id.is_empty() {
                artist_id = array(&item["artists"])
                    .find_map(|a| {
                        let candidate = string(&a["id"]);
                        (!candidate.is_empty()).then_some(candidate)
                    })
                    .unwrap_or_default();
            }
            let track_count = item["trackCount"]
                .as_u64()
                .or_else(|| item["musicSize"].as_u64())
                .or_else(|| item["songCount"].as_u64())
                .or_else(|| item["albumSize"].as_u64());
            entries.push(Shelf {
                artist,
                id,
                name,
                source: source.to_string(),
                cover: detail_image(item),
                kind: kind.into(),
                track_count,
                group: string(&item["groupName"]),
                bio: biography(item),
                evidence: crate::poster::ArtistEvidence::for_shelf(kind, item),
                personalized: item["isPersonalized"].as_bool().unwrap_or(false),
                play_count: item["playCount"]
                    .as_u64()
                    .or_else(|| item["playCount"].as_str()?.parse().ok()),
                artist_id,
                account,
            });
        }
    }
    entries
}

fn replace<T>(items: &mut Vec<T>, new: Vec<T>, belongs: impl Fn(&T) -> bool) {
    let index = items.iter().position(&belongs).unwrap_or(items.len());
    items.retain(|item| !belongs(item));
    items.splice(index..index, new);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_buckets_keep_late_sources_and_tracks() {
        let mut rows = vec![1, 1, 3, 3];
        replace(&mut rows, vec![1], |n| *n == 1);
        replace(&mut rows, vec![2, 2], |n| *n == 2);
        assert_eq!(rows, [1, 3, 3, 2, 2]);
        let data = json!([{
            "id": 7,
            "title": "测试",
            "sourceId": "forged",
            "artists": [{"id": 99, "name": "甲"}, "乙"],
            "album": {"id": 88, "name": "专辑"},
            "durationMs": 1001
        }]);
        let parsed = songs(&data, "declared");
        assert_eq!(parsed[0].request()["durationMs"], 1001);
        assert_eq!(parsed[0].request()["artistId"], "99");
        assert_eq!(parsed[0].source, "declared");
        assert_eq!(parsed[0].artist, "甲 / 乙");
        let artist = parsed[0].artist_shelf().unwrap();
        assert_eq!(artist.kind, "artist");
        assert_eq!(artist.id, "99");
        assert_eq!(artist.name, "甲");
    }

    #[test]
    fn strict_artist_routing_rejects_missing_or_invalid_id() {
        let mut o = Online::default();
        o.plugins.push(super::super::Plugin {
            id: "alpha".into(),
            enabled: true,
            ..Default::default()
        });
        o.open(Shelf {
            source: "alpha".into(),
            kind: "artist".into(),
            name: "同名歌手".into(),
            id: String::new(),
            ..Default::default()
        });
        assert!(o.status.contains("精确歌手 ID"));
        assert!(o.songs.is_empty());

        let parsed = shelves(
            &json!({"artists": [{"id": "../bad", "name": "非法"}, {"id": "123", "name": "合法", "musicSize": 120, "avatarUrl": "http://img.example.test/{size}/ar.jpg"}]}),
            "alpha",
            false,
        );
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].id, "123");
        assert_eq!(parsed[0].track_count, Some(120));
        assert_eq!(parsed[0].cover, "http://img.example.test/400/ar.jpg");

        let no_id_song = Song {
            source: "alpha".into(),
            id: "1".into(),
            artist: "同名歌手".into(),
            ..Default::default()
        };
        assert!(no_id_song.artist_shelf().is_none());
    }
}
