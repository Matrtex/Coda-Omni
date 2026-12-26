// 搜索工作区独立的热词和专辑发现请求，后台补齐墙面，不覆盖用户检索或播放列表。
use super::{
    array, content::shelves, engine::Group, string, transport::escape, valid_id, Online, Shelf,
};
use serde_json::{json, Value};

const SEEDS: &[&str] = &[
    "爵士",
    "独立摇滚",
    "古典",
    "R&B",
    "灵魂乐",
    "民谣",
    "电子",
    "粤语",
    "蓝调",
    "原声",
    "都市流行",
    "后摇",
    "嘻哈",
    "氛围音乐",
    "英伦摇滚",
    "放克",
    "器乐",
    "摇滚专辑",
];

fn keyword(hot: &[String], cursor: usize) -> String {
    let mut choices: Vec<&str> = hot.iter().map(String::as_str).collect();
    for &word in SEEDS {
        if !choices.iter().any(|w| w.eq_ignore_ascii_case(word)) {
            choices.push(word);
        }
    }
    choices[cursor % choices.len()].to_owned()
}

fn parse(data: &mut Value, included: &[String]) -> Vec<Shelf> {
    let mut albums = Vec::new();
    let Some(rows) = data["results"].as_array_mut() else {
        return albums;
    };
    for row in rows {
        let source = string(&row["sourceId"]);
        if !valid_id(&source) || !included.contains(&source) || !row["items"].is_array() {
            continue;
        }
        let mut group = json!({});
        group["albums"] = row["items"].take();
        albums.extend(
            shelves(&group, &source, false)
                .into_iter()
                .filter(crate::wall::valid_album)
                .take(15),
        );
    }
    albums
}

impl Online {
    /// 空搜索框获焦时按需加载当前范围的热搜词，避免未滚动专辑墙时缺少热词。
    pub fn load_hot_words(&mut self) -> bool {
        if !self.ready
            || !self.hot_words.is_empty()
            || self
                .hot_requested
                .is_some_and(|at| at.elapsed().as_secs() < 30)
        {
            return false;
        }
        let scope = if self.selected.is_empty() {
            "aggregate"
        } else {
            &self.selected
        };
        if !self.plugins.iter().any(|p| self.available(&p.id)) {
            return false;
        }
        let url = format!("/api/search/hot?sourceId={}", escape(scope));
        let expected = self.selected.clone();
        let sent = self.submit(Group::Discovery, move |task| {
            if let Ok(root) = task.http.get(&url) {
                let mut words = Vec::<String>::new();
                for kw in array(&root["keywords"])
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .take(48)
                {
                    if !kw.is_empty()
                        && kw.len() <= 256
                        && !words.iter().any(|w| w.eq_ignore_ascii_case(kw))
                    {
                        words.push(kw.to_owned());
                    }
                }
                task.deliver(move |o| {
                    if o.selected == expected {
                        o.hot_words = words;
                    }
                })?;
            }
            Ok(())
        });
        if sent {
            self.hot_requested = Some(std::time::Instant::now());
        }
        sent
    }

    // 在新发现页复用按来源隔离的流式搜索。只在切换主题时洗牌，不在逐帧重绘时重新打乱。
    pub fn explore(&mut self, shuffle: bool) {
        use std::hash::BuildHasher;
        if !self.ready || !self.plugins.iter().any(|p| self.available(&p.id)) {
            return;
        }
        if self.hot_words.is_empty() {
            self.load_hot_words();
            if !shuffle && self.explore_topic.is_empty() {
                return;
            }
        }
        if shuffle || self.explore_topic.is_empty() {
            let random = std::collections::hash_map::RandomState::new();
            self.explore_seed = random.hash_one(&self.explore_topic);
            let mut choices: Vec<_> = self
                .hot_words
                .iter()
                .filter(|s| !s.eq_ignore_ascii_case(&self.explore_topic))
                .map(String::as_str)
                .collect();
            if choices.is_empty() {
                choices.extend(SEEDS.iter().copied().filter(|s| *s != self.explore_topic));
            }
            self.explore_topic = choices[self.explore_seed as usize % choices.len()].to_owned();
        }
        if self.keyword != self.explore_topic {
            self.search(&self.explore_topic.clone());
        }
    }

    pub fn discover_albums(&mut self, cursor: usize) -> bool {
        if self.discovery_pending || !self.ready {
            return false;
        }
        let sources: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| self.available(&p.id))
            .map(|p| p.id.clone())
            .collect();
        if sources.is_empty() {
            return false;
        }
        if cursor == 0 && self.hot_words.is_empty() {
            self.load_hot_words();
        }
        let mut request = json!({"type":"albums","keyword":keyword(&self.hot_words,cursor),"limit":15,"offset":0});
        if !self.selected.is_empty() {
            request["sourceIds"] = json!([self.selected]);
        }
        self.discovery_pending = self.submit(Group::Discovery, move |task| {
            // 弱网失败保留原有内容，下一次进入新区域或点击换一批可重试。
            let mut albums = task
                .http
                .post("/api/aggregate/search", &request)
                .map(|mut value| parse(&mut value, &sources))
                .unwrap_or_default();
            // 各来源交错入池，避免前两个来源占据整批。
            albums.sort_by_cached_key(|s| {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut h = DefaultHasher::new();
                (cursor, &s.source, &s.id).hash(&mut h);
                h.finish()
            });
            task.deliver(move |o| {
                o.discovery_pending = false;
                let mut n = 0;
                for item in albums {
                    if !o.available(&item.source)
                        || o.discovery
                            .iter()
                            .any(|a| a.id == item.id && a.source == item.source)
                    {
                        continue;
                    }
                    o.discovery.push(item);
                    n += 1;
                    if n >= 24 {
                        break;
                    }
                }
                // 与专辑墙上限一致，避免探索到第 161 张后每次翻页都淘汰首屏。
                let excess = o.discovery.len().saturating_sub(240);
                o.discovery.drain(0..excess);
            })
        });
        self.discovery_pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn album_only_search_checks_sources_and_cover() {
        let mut data = json!({"results":[
            {"sourceId":"inactive","items":[{"name":"专辑","id":"A","artistName":"艺术家","coverUrl":"https://example.test/a.png"}]},
            {"sourceId":"demo","items":[{"name":"专辑","id":"B","artistName":"艺术家","coverUrl":"https://example.test/b.png"},{"name":"合集","id":"C","artistName":"艺术家","coverUrl":"https://example.test/c.png"}]}
        ]});
        let result = parse(&mut data, &["demo".into()]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].id, "B");
        assert_eq!(keyword(&["爵士".into()], 1), "独立摇滚");
        let mut state = Online::default();
        assert!(!state.discover_albums(0));
        assert!(state.songs.is_empty());
    }
}
