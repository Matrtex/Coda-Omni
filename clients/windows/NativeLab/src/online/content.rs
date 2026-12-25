// 保留先到平台的展示顺序，按来源增量修订推荐与歌单，切歌时隔离迟到结果。
use super::{
    array, engine::Group, string, transport::escape, valid_id, Online, Playback, Result, Shelf,
    Song,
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
            .map(|p| p.id.clone())
            .collect();
        self.shelves
            .retain(|s| !s.account || sources.contains(&s.source));
        for id in sources {
            self.submit(Group::Library, move |task| {
                let root = task.http.get(&format!(
                    "/api/sources/{}/library?summary=true",
                    escape(&id)
                ))?;
                if !root["playlists"].is_array() {
                    return Err("云端歌单暂不可用");
                }
                if !string(&root["error"]).is_empty() {
                    return Err("无法同步云端资料库");
                }
                let mut shelves = shelves(&root, &id, true);
                if !shelves.is_empty() || array(&root["playlists"]).next().is_none() {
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
                } else {
                    return Err("云端歌单格式异常");
                }
                task.deliver(move |o| {
                    if o.available(&id) {
                        replace(&mut o.shelves, shelves, |s| s.account && s.source == id);
                    }
                })
            });
        }
    }

    pub fn restore_results(&mut self, query: String, songs: Vec<Song>, shelves: Vec<Shelf>) {
        self.reset_search();
        self.keyword = query;
        self.songs = songs;
        self.results = shelves;
    }
    pub fn search(&mut self, keyword: &str) {
        self.reset_search();
        let kw = keyword.trim();
        if self.keyword != kw {
            self.keyword = kw.to_string();
            self.songs.clear();
            self.results.clear();
        }
        if kw.is_empty() || !self.plugins.iter().any(|p| self.available(&p.id)) {
            return;
        }
        let mut request =
            json!({"keyword":kw,"songLimit":25,"artistLimit":14,"albumLimit":15,"offset":0});
        if !self.selected.is_empty() {
            request["sourceIds"] = json!([self.selected]);
        }
        self.submit(Group::Search, move |task| {
            let mut first = true;
            task.http
                .stream("/api/aggregate/search/stream", Some(request), |row| {
                    let source = string(&row["sourceId"]);
                    if !valid_id(&source) || !row["songs"].is_array() {
                        return Ok(());
                    }
                    let tracks = songs(&row["songs"], &source);
                    let results = shelves(&row, &source, false);
                    let initial = std::mem::take(&mut first);
                    task.deliver(move |o| {
                        if o.available(&source) {
                            o.append_results(initial, tracks, results);
                        }
                    })
                })
        });
    }

    pub fn open(&mut self, shelf: Shelf) {
        self.reset_search();
        self.keyword.clear();
        self.songs.clear();
        self.results.clear();
        if !self.available(&shelf.source) {
            return;
        }
        if self.paged || shelf.kind == "liked" {
            self.start_pages(shelf);
            return;
        }
        self.submit(Group::Search, move |task| {
            let root = task.http.post(
                "/api/detail",
                &json!({"sourceId":shelf.source,
                "kind":shelf.kind,"id":shelf.id,"name":shelf.name}),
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
            task.deliver(move |o| {
                o.songs = tracks;
                o.results = results;
            })
        });
    }

    pub fn play(&mut self, song: Song, quality: &str) {
        self.resolve_song(song, quality, false);
    }
    pub fn resolve_song(&mut self, song: Song, quality: &str, switching: bool) {
        self.cancel_playback();
        if !self
            .plugins
            .iter()
            .any(|p| p.id == song.source && p.enabled && !p.lx)
        {
            self.status = "该音源已停用或被移除".into();
            return;
        }
        self.playing_source.clone_from(&song.source);
        let requested = quality.trim().to_string();
        let payload = song.request();
        let lyrics_request = payload.clone();
        self.status = "正在解析播放地址…".into();
        self.submit(Group::Playback, move |task| {
            let automatic = requested.is_empty();
            let root = task.http.post(
                "/api/playback/resolve",
                &json!({
                    "song":payload,"quality": if automatic {"lossless"}else{&requested},
                    "allowCrossSourceFallback":false,"allowQualityDowngrade":automatic||!switching
                }),
            )?;
            let url = ticket(
                &root,
                task.http.port,
                &song.source,
                if switching { &requested } else { "" },
            )?;
            let qualities = array(&root["availableQualities"])
                .filter(|q| q["available"] != false)
                .map(|q| string(&q["id"]))
                .filter(|id| valid_id(id))
                .collect();
            let trial = root["status"] == "trial_only" || root["audio"]["isTrial"] == true;
            task.deliver(move |o| {
                o.qualities = qualities;
                o.status = if trial {
                    "平台提供的是试听片段"
                } else {
                    ""
                }
                .into();
                o.resolved = true;
                o.playback = Some(Playback {
                    song,
                    url,
                    lrc: o.lyrics.take().unwrap_or_default(),
                });
            })
        });
        self.submit(Group::Playback, move |task| {
            let Ok(root) = task.http.post(
                "/api/lyrics/resolve",
                &json!({
                    "song":lyrics_request,"allowCommunityFallback":true
                }),
            ) else {
                return Ok(());
            };
            let lyrics = &root["lyrics"];
            let mut lrc = string(&lyrics["main"]["text"]);
            if lrc.is_empty() {
                lrc = string(&lyrics["lrc"]);
            }
            if lrc.is_empty() || lrc.len() > 2 << 20 {
                return Ok(());
            }
            let translation = string(&lyrics["translation"]);
            let romanization = string(&lyrics["romanization"]);
            if !translation.is_empty() || !romanization.is_empty() {
                lrc = json!({"main":lrc,"translation":translation,"romanization":romanization})
                    .to_string();
            }
            task.deliver(move |o| {
                if let Some(p) = &mut o.playback {
                    p.lrc = lrc;
                } else {
                    o.lyrics = Some(lrc);
                }
            })
        });
    }

    pub fn cancel_playback(&mut self) {
        self.cancel(Group::Playback);
        self.cancel(Group::Comments);
        self.playing_source.clear();
        self.playback = None;
        self.resolved = false;
        self.lyrics = None;
        self.comments.clear();
        self.qualities.clear();
    }

    pub fn take_playback(&mut self) -> Option<Playback> {
        self.playback.take()
    }
    pub fn take_lyrics(&mut self) -> Option<String> {
        if self.resolved && self.playback.is_none() {
            self.lyrics.take()
        } else {
            None
        }
    }

    pub fn comments(&mut self, song: Song, latest: bool) {
        self.cancel(Group::Comments);
        self.comments.clear();
        self.submit(Group::Comments, move |task| {
            let root = task.http.post(
                "/api/comments",
                &json!({"song":song.request(),
                "sort":if latest {"latest"} else {"hot"},"limit":25,"offset":0}),
            )?;
            let items = array(&root["items"])
                .filter_map(|row| {
                    let nick = string(&row["user"]["nickname"]);
                    let text = string(&row["content"]);
                    let who = if nick.is_empty() {
                        "听友"
                    } else {
                        nick.as_str()
                    };
                    (!text.is_empty()).then(|| format!("{who}    {text}"))
                })
                .take(100)
                .collect();
            task.deliver(move |o| o.comments = items)
        });
    }
}

fn ticket(root: &Value, port: u16, source: &str, quality: &str) -> Result<String> {
    let audio = &root["audio"];
    if root["sourceId"] != source
        || !matches!(root["status"].as_str(), Some("playable" | "trial_only"))
    {
        return Err("该音乐源暂时无法播放");
    }
    if !quality.is_empty()
        && (audio["quality"] != quality
            || root["status"] == "trial_only"
            || audio["isTrial"] == true)
    {
        return Err("当前曲目暂不支持所选音质");
    }
    let path = audio["proxiedUrl"].as_str().unwrap_or_default();
    let code = path
        .strip_prefix("/api/proxy/audio?ticket=")
        .unwrap_or_default();
    if code.len() != 32 || !code.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("无效的本机播放票据");
    }
    Ok(format!("http://127.0.0.1:{port}{path}"))
}

impl Song {
    pub fn restored(source: String, id: String, t: &crate::media::Track) -> Self {
        Self {
            source,
            id,
            title: t.title.clone(),
            artist: t.artist.clone(),
            album: t.album.clone(),
            duration: t.duration,
            ..Self::default()
        }
    }
    fn request(&self) -> Value {
        json!({"id":self.id,"sourceId":self.source,"title":self.title,"artists":self.artist,
            "albumId":self.album_id,"albumName":self.album,"album":{"id":self.album_id,"name":self.album},
            "durationMs":(self.duration*1000.).round() as i64,"data":self.data})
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
                album_id,
                source: source.to_string(),
                cover: string(&item["coverUrl"]),
                duration: item["durationMs"].as_f64().unwrap_or_default().max(0.) / 1000.,
                data: item["data"].clone(),
            })
        })
        .take(5000)
        .collect()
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
            entries.push(Shelf {
                artist,
                id,
                name,
                source: source.to_string(),
                cover: string(&item["coverUrl"]),
                kind: kind.into(),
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
    fn proxy_and_quality_must_match_request() {
        let mut row = json!({"sourceId":"test","status":"playable","audio":{
            "quality":"lossless","proxiedUrl":"/api/proxy/audio?ticket=0123456789abcdef0123456789abcdef"
        }});
        assert!(ticket(&row, 56000, "test", "lossless").is_ok());
        assert!(ticket(&row, 56000, "other", "lossless").is_err());
        assert!(ticket(&row, 56000, "test", "higher").is_err());
        row["status"] = json!("trial_only");
        assert!(ticket(&row, 56000, "test", "lossless").is_err());
        assert!(ticket(&row, 56000, "test", "").is_ok());
        row["audio"]["proxiedUrl"] = json!("http://example.invalid/audio");
        assert!(ticket(&row, 56000, "test", "").is_err());
    }
    #[test]
    fn stable_buckets_keep_late_sources_and_tracks() {
        let mut rows = vec![1, 1, 3, 3];
        replace(&mut rows, vec![1], |n| *n == 1);
        replace(&mut rows, vec![2, 2], |n| *n == 2);
        assert_eq!(rows, [1, 3, 3, 2, 2]);
        let data = json!([{"id":7,"title":"测试","sourceId":"forged","artists":[{"name":"甲"},"乙"],"album":{"name":"专辑"},"durationMs":1001}]);
        let parsed = songs(&data, "declared");
        assert_eq!(parsed[0].request()["durationMs"], 1001);
        assert_eq!(parsed[0].source, "declared");
        assert_eq!(parsed[0].artist, "甲 / 乙");
    }
}
