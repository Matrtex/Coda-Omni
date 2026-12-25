// 按来源缓存 120 秒搜索切片，支持流式结果回填与账号切换时精确失效。
use super::{
    array,
    content::{shelves, songs},
    engine::Group,
    string, valid_id, Online, Shelf, Song,
};
use serde_json::json;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

const SEARCH_CACHE_TTL: Duration = Duration::from_secs(120);
const SEARCH_CACHE_MAX: usize = 64;

struct SearchSlice {
    expires_at: Instant,
    songs: Vec<Song>,
    results: Vec<Shelf>,
}

#[derive(Default)]
pub(super) struct SearchCache {
    entries: HashMap<(String, String), SearchSlice>,
}

impl SearchCache {
    fn key(scope: &str, keyword: &str) -> (String, String) {
        let s = if scope.trim().is_empty() {
            "aggregate"
        } else {
            scope.trim()
        };
        (s.to_ascii_lowercase(), keyword.trim().to_ascii_lowercase())
    }

    pub(super) fn get(&mut self, scope: &str, keyword: &str) -> Option<(Vec<Song>, Vec<Shelf>)> {
        let key = Self::key(scope, keyword);
        let now = Instant::now();
        if let Some(entry) = self.entries.get(&key) {
            if entry.expires_at > now {
                return Some((entry.songs.clone(), entry.results.clone()));
            }
        }
        self.entries.remove(&key);
        None
    }

    pub(super) fn insert(
        &mut self,
        scope: &str,
        keyword: &str,
        songs: Vec<Song>,
        results: Vec<Shelf>,
    ) {
        if keyword.trim().is_empty() || (songs.is_empty() && results.is_empty()) {
            return;
        }
        let now = Instant::now();
        if self.entries.len() >= SEARCH_CACHE_MAX {
            self.entries.retain(|_, v| v.expires_at > now);
            if self.entries.len() >= SEARCH_CACHE_MAX {
                self.entries.clear();
            }
        }
        self.entries.insert(
            Self::key(scope, keyword),
            SearchSlice {
                expires_at: now + SEARCH_CACHE_TTL,
                songs,
                results,
            },
        );
    }

    /// 撤销指定来源及其参与过的聚合缓存切片，防止切换账号或停用插件后仍返回旧结果。
    pub(super) fn remove_source(&mut self, source: &str) {
        let target = source.trim().to_ascii_lowercase();
        if target.is_empty() {
            return;
        }
        self.entries.retain(|(scope, _), slice| {
            if scope == &target {
                return false;
            }
            if scope == "aggregate" {
                let hits = slice
                    .songs
                    .iter()
                    .any(|s| s.source.eq_ignore_ascii_case(&target))
                    || slice
                        .results
                        .iter()
                        .any(|r| r.source.eq_ignore_ascii_case(&target));
                return !hits;
            }
            true
        });
    }

    /// 音源优先级或平台 order 变更时仅失效聚合搜索缓存，保留各单平台缓存切片。
    pub(super) fn clear_aggregate(&mut self) {
        self.entries.retain(|(scope, _), _| scope != "aggregate");
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }
}

impl Online {
    /// 从已缓存的搜索切片中提取即时本地联想项（不触发额外网络请求）。
    pub(crate) fn suggest_from_cache(&self, query: &str) -> Vec<(String, String, &'static str)> {
        let low = query.trim().to_lowercase();
        if low.is_empty() {
            return Vec::new();
        }
        let now = Instant::now();
        let mut out = Vec::new();
        for ((_, kw), slice) in &self.search_cache.entries {
            if slice.expires_at <= now {
                continue;
            }
            if kw.contains(&low) {
                out.push((kw.clone(), String::new(), "缓存"));
            }
            for song in slice.songs.iter().take(12) {
                if song.title.to_lowercase().contains(&low) {
                    out.push((song.title.clone(), song.artist.clone(), "歌曲"));
                }
                if song.artist.to_lowercase().contains(&low) {
                    out.push((song.artist.clone(), String::new(), "歌手"));
                }
            }
            for shelf in slice.results.iter().take(8) {
                if shelf.name.to_lowercase().contains(&low) {
                    let tag = match shelf.kind.as_str() {
                        "artist" => "歌手",
                        "album" => "专辑",
                        _ => "歌单",
                    };
                    out.push((shelf.name.clone(), shelf.artist.clone(), tag));
                }
            }
            if out.len() >= 32 {
                break;
            }
        }
        out
    }

    pub fn clear_aggregate_search_cache(&mut self) {
        self.search_cache.clear_aggregate();
    }

    pub fn restore_results(&mut self, query: String, songs: Vec<Song>, shelves: Vec<Shelf>) {
        self.reset_search();
        self.keyword = query;
        self.songs = songs;
        self.results = shelves;
    }

    pub fn ensure_query(&mut self, query: &str, local: bool) {
        if local {
            if !self.keyword.is_empty() || !self.songs.is_empty() || !self.results.is_empty() {
                self.restore_results(String::new(), vec![], vec![]);
            }
        } else if self.keyword != query {
            self.search(query);
        }
    }
    pub fn search(&mut self, keyword: &str) {
        self.reset_search();
        let kw = keyword.trim().to_string();
        if self.keyword != kw {
            self.keyword = kw.clone();
            self.songs.clear();
            self.results.clear();
        }
        if kw.is_empty() || !self.plugins.iter().any(|p| self.available(&p.id)) {
            return;
        }
        let scope = if self.selected.is_empty() {
            "aggregate".to_string()
        } else {
            self.selected.clone()
        };
        if let Some((cached_songs, cached_results)) = self.search_cache.get(&scope, &kw) {
            self.songs = cached_songs;
            self.results = cached_results;
            self.status.clear();
            return;
        }
        let mut request = json!({
            "keyword": kw,
            "songLimit": 25,
            "artistLimit": 14,
            "albumLimit": 15,
            "offset": 0
        });
        let sources: Vec<String> = self
            .plugins
            .iter()
            .filter(|p| self.available(&p.id))
            .map(|p| p.id.clone())
            .collect();
        if !self.selected.is_empty() {
            request["sourceIds"] = json!([self.selected]);
        } else if !sources.is_empty() {
            request["sourceIds"] = json!(sources);
        }
        let expected_kw = kw.clone();
        let cache_scope = scope.clone();
        self.submit(Group::Search, move |task| {
            let mut first = true;
            let stream_res = task.http.stream(
                "/api/aggregate/search/stream",
                Some(request.clone()),
                |row| {
                    let source = string(&row["sourceId"]);
                    if !valid_id(&source)
                        || !["songs", "artists", "albums", "playlists"]
                            .iter()
                            .any(|k| row[*k].is_array())
                    {
                        return Ok(());
                    }
                    let tracks = songs(&row["songs"], &source);
                    let results = shelves(&row, &source, false);
                    if tracks.is_empty() && results.is_empty() {
                        return Ok(());
                    }
                    let initial = std::mem::take(&mut first);
                    let kw_tag = expected_kw.clone();
                    task.deliver(move |o| {
                        if !o.available(&source) || o.keyword != kw_tag {
                            return;
                        }
                        let (ranked_songs, ranked_results) =
                            o.rank_source_slice(&kw_tag, &tracks, &results);
                        o.search_cache
                            .insert(&source, &kw_tag, ranked_songs, ranked_results);
                        o.append_results(initial, tracks, results);
                    })
                },
            );
            if matches!(stream_res, Err("当前音乐源不支持此操作")) {
                fallback_search(task, &expected_kw, &sources)?;
            } else {
                stream_res?;
            }
            let kw_done = expected_kw.clone();
            task.deliver(move |o| {
                if o.keyword == kw_done {
                    o.search_cache.insert(
                        &cache_scope,
                        &kw_done,
                        o.songs.clone(),
                        o.results.clone(),
                    );
                }
            })
        });
    }
}

/// 当旧桥接不支持 NDJSON 流式搜索（404）时，回退至普通聚合搜索端点。
fn fallback_search(
    task: &super::engine::Task,
    keyword: &str,
    sources: &[String],
) -> super::Result<()> {
    let mut tracks = Vec::new();
    let mut results = Vec::new();
    for (kind, limit, bucket_key) in [
        ("songs", 25, "songs"),
        ("artists", 14, "artists"),
        ("albums", 15, "albums"),
    ] {
        let mut body = json!({"type": kind, "keyword": keyword, "limit": limit, "offset": 0});
        if sources.len() == 1 {
            body["sourceIds"] = json!([sources[0]]);
        }
        let Ok(root) = task.http.post("/api/aggregate/search", &body) else {
            continue;
        };
        for row in array(&root["results"]) {
            let source = string(&row["sourceId"]);
            if !valid_id(&source) || !sources.contains(&source) {
                continue;
            }
            let mut wrapped = json!({});
            wrapped[bucket_key] = row["items"].clone();
            if kind == "songs" {
                tracks.extend(songs(&wrapped["songs"], &source));
            } else {
                results.extend(shelves(&wrapped, &source, false));
            }
        }
    }
    let kw_tag = keyword.to_string();
    task.deliver(move |o| {
        if o.keyword == kw_tag {
            o.append_results(true, tracks, results);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(source: &str, id: &str) -> Song {
        Song {
            source: source.into(),
            id: id.into(),
            title: id.into(),
            ..Default::default()
        }
    }

    #[test]
    fn search_cache_isolates_and_invalidates_source_and_aggregate() {
        let mut cache = SearchCache::default();
        cache.insert("alpha", "Jazz", vec![track("alpha", "1")], vec![]);
        cache.insert("beta", "Jazz", vec![track("beta", "2")], vec![]);
        cache.insert(
            "aggregate",
            "Jazz",
            vec![track("alpha", "1"), track("beta", "2")],
            vec![],
        );
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get("ALPHA", "jazz").unwrap().0[0].id, "1");
        cache.remove_source("alpha");
        assert!(cache.get("alpha", "jazz").is_none());
        assert!(cache.get("aggregate", "jazz").is_none());
        assert_eq!(cache.get("beta", "jazz").unwrap().0[0].id, "2");
    }

    #[test]
    fn search_cache_ignores_empty_and_respects_capacity() {
        let mut cache = SearchCache::default();
        cache.insert("alpha", "empty", vec![], vec![]);
        assert_eq!(cache.len(), 0);
        for i in 0..70 {
            cache.insert("alpha", &format!("k{i}"), vec![track("alpha", "1")], vec![]);
        }
        assert!(cache.len() <= SEARCH_CACHE_MAX);
    }

    #[test]
    fn cached_search_restores_without_network() {
        let mut o = Online::default();
        o.plugins.push(super::super::Plugin {
            id: "alpha".into(),
            enabled: true,
            ..Default::default()
        });
        o.selected = "alpha".into();
        o.search_cache
            .insert("alpha", "echo", vec![track("alpha", "9")], vec![]);
        o.search("echo");
        assert_eq!(o.songs.len(), 1);
        assert_eq!(o.songs[0].id, "9");
        assert!(!o.busy());
    }

    #[test]
    fn switching_account_evicts_cached_search_slices_for_that_source() {
        let mut o = Online::default();
        o.plugins.push(super::super::Plugin {
            id: "alpha".into(),
            package: "alpha".into(),
            enabled: true,
            ..Default::default()
        });
        o.replace_accounts(&json!({"platforms":[{
            "source":{"id":"alpha","pluginId":"alpha"},
            "auth":{"loggedIn":true,"updatedAt":1,"profile":{"id":"u1","nickname":"旧"}}
        }]}));
        o.search_cache
            .insert("alpha", "song", vec![track("alpha", "old")], vec![]);
        o.search_cache
            .insert("aggregate", "song", vec![track("alpha", "old")], vec![]);
        o.search_cache
            .insert("beta", "song", vec![track("beta", "keep")], vec![]);
        o.replace_accounts(&json!({"platforms":[{
            "source":{"id":"alpha","pluginId":"alpha"},
            "auth":{"loggedIn":true,"updatedAt":2,"profile":{"id":"u2","nickname":"新"}}
        }]}));
        assert!(o.search_cache.get("alpha", "song").is_none());
        assert!(o.search_cache.get("aggregate", "song").is_none());
        assert_eq!(o.search_cache.get("beta", "song").unwrap().0[0].id, "keep");
    }

    #[test]
    fn clear_aggregate_only_evicts_aggregate_slices() {
        let mut cache = SearchCache::default();
        cache.insert("alpha", "jazz", vec![track("alpha", "1")], vec![]);
        cache.insert("beta", "jazz", vec![track("beta", "2")], vec![]);
        cache.insert(
            "aggregate",
            "jazz",
            vec![track("alpha", "1"), track("beta", "2")],
            vec![],
        );
        cache.clear_aggregate();
        assert!(cache.get("aggregate", "jazz").is_none());
        assert_eq!(cache.get("alpha", "jazz").unwrap().0[0].id, "1");
        assert_eq!(cache.get("beta", "jazz").unwrap().0[0].id, "2");
    }
}
