// 进入喜欢页按需读取跨平台排序分页，支持旧桥接自动回退、切号隔离与增量队列续载。
use super::{
    array,
    content::songs,
    engine::{Group, Task},
    pages,
    transport::escape,
    Online, Result, Shelf, Song,
};
use crate::media::FavoriteSort;
use std::collections::{HashSet, VecDeque};

#[derive(Clone)]
struct UnifiedCursor {
    sources: Vec<(String, String, String)>,
    sort: FavoriteSort,
    offset: usize,
}

#[derive(Default)]
pub struct Likes {
    pub message: String,
    pub pending: usize,
    pages: VecDeque<Vec<Song>>,
    failed: usize,
    totals: std::collections::HashMap<String, (usize, usize)>,
    cloud_summary_total: Option<usize>,
    persisted_total: Option<usize>,
    accounts_settled: bool,
    pub extend_queue: bool,
    pub sort: FavoriteSort,
    pub server_sorted: bool,
    seen: HashSet<(String, String)>,
    complete: bool,
    previous: Option<usize>,
    next: Vec<(String, String, String, usize)>,
    unified_next: Option<UnifiedCursor>,
}

#[allow(clippy::too_many_arguments)]
fn read_single_source(
    task: &Task,
    shelf: &Shelf,
    owner: &str,
    epoch: &str,
    paged: bool,
    mut offset: usize,
    all: bool,
    sort: FavoriteSort,
) -> Result<()> {
    for _ in 0..5000 {
        if !task.active() {
            return Err("同步已取消");
        }
        let source = &shelf.source;
        let batch = if paged {
            let suffix = if offset == 0 { "&refresh=true" } else { "" };
            let url = format!(
                "/api/sources/{}/liked-songs?offset={offset}&limit=50&sort={}{suffix}",
                escape(source),
                sort.query_param()
            );
            match task.http.get(&url) {
                Ok(row) => {
                    if row["sourceId"] != *source
                        || !row["items"].is_array()
                        || !super::string(&row["error"]).is_empty()
                    {
                        return Err("喜欢列表格式无效");
                    }
                    let found = songs(&row["items"], source);
                    let next = pages::next(&row, offset)?;
                    if found.is_empty() && row["items"].as_array().is_some_and(|v| !v.is_empty()) {
                        return Err("喜欢列表格式无效");
                    }
                    let total = row["total"]
                        .as_u64()
                        .or_else(|| row["meta"]["trackCount"].as_u64())
                        .and_then(|n| usize::try_from(n).ok());
                    (found, next, total)
                }
                Err("当前音乐源不支持此操作") if offset == 0 => {
                    (pages::fetch_legacy_likes(&task.http, source)?.0, None, None)
                }
                Err(e) => return Err(e),
            }
        } else {
            (pages::fetch_legacy_likes(&task.http, source)?.0, None, None)
        };
        let (rows, next, total) = batch;
        for chunk in rows.chunks(200) {
            let source = source.clone();
            let (owner, epoch) = (owner.to_owned(), epoch.to_owned());
            let chunk = chunk.to_vec();
            task.deliver(move |o| o.accept_likes(&source, &owner, &epoch, chunk, total))?;
        }
        match next {
            Some(n) if !all => {
                let next = (source.clone(), owner.to_owned(), epoch.to_owned(), n);
                return task.deliver(move |o| {
                    if o.session_matches(&next.0, &next.1, &next.2) {
                        o.likes.next.push(next);
                    }
                });
            }
            Some(n) => offset = n,
            None => return Ok(()),
        }
    }
    Err("已达到本次分页上限")
}

fn parse_unified_items(items: &serde_json::Value, allowed: &[String]) -> Vec<Song> {
    let mut out = Vec::new();
    for item in array(items) {
        let src = super::string(&item["sourceId"]);
        if src.is_empty() || !allowed.iter().any(|s| s == &src) {
            continue;
        }
        let mut parsed = songs(&serde_json::Value::Array(vec![item.clone()]), &src);
        out.append(&mut parsed);
    }
    out
}

fn read_unified(
    task: &Task,
    sources: &[(String, String, String)],
    mut offset: usize,
    all: bool,
    refresh_first: bool,
    sort: FavoriteSort,
) -> Result<bool> {
    let source_ids: Vec<String> = sources.iter().map(|(id, _, _)| id.clone()).collect();
    let encoded_sources = source_ids
        .iter()
        .map(|s| escape(s))
        .collect::<Vec<_>>()
        .join(",");
    for round in 0..5000 {
        if !task.active() {
            return Err("同步已取消");
        }
        let refresh = if round == 0 && refresh_first {
            "&refresh=true"
        } else {
            ""
        };
        let path = format!(
            "/api/favorites/liked-songs?offset={offset}&limit=50&sort={}&sources={encoded_sources}{refresh}",
            sort.query_param()
        );
        let row = match task.http.get(&path) {
            Ok(v) => v,
            Err("当前音乐源不支持此操作") if offset == 0 => return Ok(false),
            Err(e) => return Err(e),
        };
        if !row["items"].is_array() || row["sorted"] != true {
            return Ok(false);
        }
        let rows = parse_unified_items(&row["items"], &source_ids);
        let next = pages::next(&row, offset)?;
        let total = row["total"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(offset.saturating_add(rows.len()));
        let failed_count = row["failedSources"].as_array().map_or(0, Vec::len);
        let sessions = sources.to_vec();
        let page_offset = offset;
        task.deliver(move |o| {
            o.accept_unified_likes(&sessions, sort, rows, page_offset, total, failed_count);
        })?;
        match next {
            Some(n) if !all => {
                let cursor = UnifiedCursor {
                    sources: sources.to_vec(),
                    sort,
                    offset: n,
                };
                task.deliver(move |o| {
                    if o.likes.sort == sort && o.all_sessions_match(&cursor.sources) {
                        o.likes.unified_next = Some(cursor);
                    }
                })?;
                return Ok(true);
            }
            Some(n) => offset = n,
            None => return Ok(true),
        }
    }
    Err("已达到本次分页上限")
}

impl Online {
    fn all_sessions_match(&self, sources: &[(String, String, String)]) -> bool {
        sources
            .iter()
            .all(|(id, owner, epoch)| self.session_matches(id, owner, epoch))
    }

    fn accept_unified_likes(
        &mut self,
        sources: &[(String, String, String)],
        sort: FavoriteSort,
        rows: Vec<Song>,
        offset: usize,
        total: usize,
        failed_sources: usize,
    ) {
        if self.likes.sort != sort || !self.all_sessions_match(sources) {
            return;
        }
        self.likes.server_sorted = true;
        self.likes.failed = self.likes.failed.max(failed_sources);
        self.likes.cloud_summary_total = Some(total);
        self.likes.persisted_total = None;
        self.queue_unique_likes(rows, offset);
    }

    fn queue_unique_likes(&mut self, mut rows: Vec<Song>, base_rank: usize) -> usize {
        // 分页游标只用于续读和排序。重叠页、旧桥接重复行不能增加云端收藏数。
        rows.retain(|s| self.likes.seen.insert((s.source.clone(), s.id.clone())));
        for (idx, song) in rows.iter_mut().enumerate() {
            song.liked_rank.get_or_insert(base_rank.saturating_add(idx));
        }
        let added = rows.len();
        self.likes.message = format!("已读取 {} 首", self.likes.seen.len());
        self.likes.pages.push_back(rows);
        added
    }

    fn accept_likes(
        &mut self,
        id: &str,
        owner: &str,
        epoch: &str,
        mut rows: Vec<Song>,
        total: Option<usize>,
    ) {
        if !self.session_matches(id, owner, epoch)
            || !self
                .plugins
                .iter()
                .any(|p| p.id == id && p.logged_in && p.has_library)
        {
            return;
        }
        rows.retain(|s| s.source == id && !s.id.is_empty());
        let base_rank = self.likes.totals.get(id).map_or(0, |stats| stats.1);
        let added = self.queue_unique_likes(rows, base_rank);
        let stats = self.likes.totals.entry(id.to_owned()).or_default();
        stats.0 = stats.0.max(total.unwrap_or_default());
        stats.1 += added;
    }

    pub fn seed_persisted_likes_total(&mut self, total: Option<usize>) {
        if !self.likes.accounts_settled
            && self.likes.cloud_summary_total.is_none()
            && self.likes.totals.is_empty()
        {
            self.likes.persisted_total = total;
        }
    }

    pub fn live_cloud_likes_total(&self) -> Option<usize> {
        if !self.likes.totals.is_empty() {
            return Some(self.likes.totals.values().fold(0usize, |n, &(total, seen)| {
                n.saturating_add(total.max(seen))
            }));
        }
        self.likes.cloud_summary_total.map(|n| n.max(self.likes.seen.len()))
    }

    pub fn cloud_likes_settled_empty(&self) -> bool {
        self.likes.accounts_settled && !self.can_sync_likes()
    }

    pub(crate) fn adjust_likes_summary(&mut self, liked: bool) {
        if let Some(total) = self.likes.cloud_summary_total.as_mut() {
            *total = if liked { total.saturating_add(1) } else { total.saturating_sub(1) };
            self.content_rev = self.content_rev.wrapping_add(1);
        }
    }

    pub(super) fn accept_likes_summary(&mut self, sources: &[(String, String, String)], total: usize) {
        if self.all_sessions_match(sources)
            && !self.likes.server_sorted
            && !self.likes.complete
            && self.likes.totals.is_empty()
        {
            self.likes.cloud_summary_total = Some(total);
            self.likes.persisted_total = None;
            self.content_rev = self.content_rev.wrapping_add(1);
        }
    }

    /// 桥接与账号摘要就绪后发起轻量级（limit=1）跨平台喜欢总数探测，确保冷启动侧栏即刻显示准确总数。
    pub(super) fn probe_likes_total(&mut self) {
        self.likes.accounts_settled = true;
        let sources: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| p.enabled && p.logged_in && p.has_library && !p.lx)
            .map(|p| (p.id.clone(), p.owner.clone(), p.epoch.clone()))
            .collect();
        if sources.is_empty() {
            if self.likes.cloud_summary_total.take().is_some()
                || self.likes.persisted_total.take().is_some()
            {
                self.content_rev = self.content_rev.wrapping_add(1);
            }
            return;
        }
        if self.likes.server_sorted
            || self.likes.complete
            || !self.likes.totals.is_empty()
            || self.likes.pending > 0
            || !self.paged
        {
            return;
        }
        let encoded = sources.iter().map(|(id, _, _)| escape(id)).collect::<Vec<_>>().join(",");
        self.submit(Group::Library, move |task| {
            let path = format!("/api/favorites/liked-songs?offset=0&limit=1&sort=addedDesc&sources={encoded}");
            let total = match task.http.get(&path) {
                Ok(row) if row["items"].is_array() => row["total"].as_u64().and_then(|n| usize::try_from(n).ok()),
                Err("当前音乐源不支持此操作") => {
                    let (mut sum, mut any) = (0usize, false);
                    for (id, _, _) in &sources {
                        let url = format!("/api/sources/{}/liked-songs?offset=0&limit=1", escape(id));
                        if let Ok(row) = task.http.get(&url) {
                            if let Some(n) = row["total"].as_u64().or_else(|| row["meta"]["trackCount"].as_u64()).and_then(|v| usize::try_from(v).ok()) {
                                sum = sum.saturating_add(n);
                                any = true;
                            }
                        }
                    }
                    any.then_some(sum)
                }
                _ => None,
            };
            if let Some(total) = total {
                task.deliver(move |o| o.accept_likes_summary(&sources, total))?;
            }
            Ok(())
        });
    }

    pub fn likes_count_for(&self, loaded: usize, local_only: usize) -> usize {
        if self.likes.complete && self.likes.pages.is_empty() {
            return loaded;
        }
        // 已恢复的在线收藏也可能在尚未读取的云端页内。只有本机文件必然与云端不重叠。
        let cloud = self
            .likes
            .previous
            .or_else(|| self.live_cloud_likes_total())
            .or(self.likes.persisted_total)
            .unwrap_or_default();
        loaded.max(cloud.saturating_add(local_only))
    }

    pub fn likes_count(&self, loaded: usize) -> usize { self.likes_count_for(loaded, 0) }

    #[cfg(test)]
    pub(crate) fn fixture_likes(&mut self) {
        self.plugins[0].has_library = true;
        self.likes
            .totals
            .insert(self.plugins[0].id.clone(), (1288, 50));
        self.likes.message = "已读取 50 首".into();
    }

    pub fn can_sync_likes(&self) -> bool {
        self.plugins
            .iter()
            .any(|p| p.enabled && p.logged_in && p.has_library && !p.lx)
    }

    pub fn complete_favorites_queue(&mut self) {
        if self.likes.extend_queue && self.likes.pending == 0 && self.likes.pages.is_empty() {
            if !self.has_more_likes() {
                self.likes.extend_queue = false;
            } else {
                self.more_likes();
            }
        }
    }

    pub fn has_pending_likes_pages(&self) -> bool {
        !self.likes.pages.is_empty()
    }

    pub fn take_likes(&mut self) -> Option<Vec<Song>> {
        let page = self.likes.pages.pop_front();
        if self.likes.pending == 0 && self.likes.pages.is_empty() {
            self.likes.previous = None;
        }
        page
    }

    fn source_finished(&mut self, failed: bool) {
        self.likes.pending = self.likes.pending.saturating_sub(1);
        self.likes.failed += usize::from(failed);
        if self.likes.pending == 0 {
            let count = self.likes.seen.len();
            self.likes.message = if self.has_more_likes() {
                format!("已读取 {count} 首")
            } else if self.likes.failed == 0 {
                // 同步完整后只持久化去重后的云端数量，界面以所有页入库后的实际并集为准。
                self.likes.complete = true;
                self.likes.cloud_summary_total = Some(count);
                self.likes.totals.clear();
                self.likes.seen = HashSet::new();
                format!("已同步 {count} 首")
            } else {
                format!("{} 个声源未完成，可重新同步", self.likes.failed)
            };
        }
    }

    pub fn load_first_likes(&mut self) {
        self.load_first_likes_sorted(self.likes.sort);
    }

    pub fn load_first_likes_sorted(&mut self, sort: FavoriteSort) {
        if self.can_sync_likes() {
            self.begin_likes(false, false, sort);
        }
    }

    pub fn reload_likes_for_sort(&mut self, sort: FavoriteSort) {
        self.cancel(Group::Likes);
        self.likes.pending = 0;
        self.likes.pages.clear();
        self.likes.next.clear();
        self.likes.unified_next = None;
        self.likes.extend_queue = false;
        self.likes.sort = sort;
        if self.can_sync_likes() {
            self.begin_likes(false, false, sort);
        }
    }

    pub fn has_more_likes(&self) -> bool {
        self.likes.unified_next.is_some() || !self.likes.next.is_empty()
    }

    pub fn likes_failed(&self) -> bool {
        self.likes.failed > 0 && self.likes.pending == 0
    }

    pub fn more_likes(&mut self) {
        if self.likes.pending > 0 || !self.likes.pages.is_empty() {
            return;
        }
        if let Some(cursor) = self.likes.unified_next.take() {
            self.likes.pending = 1;
            if !self.submit(Group::Likes, move |task| {
                let res = read_unified(
                    task,
                    &cursor.sources,
                    cursor.offset,
                    false,
                    false,
                    cursor.sort,
                );
                let failed = !matches!(res, Ok(true));
                task.deliver(move |o| o.source_finished(failed))
            }) {
                self.source_finished(true);
            }
            return;
        }
        if self.likes.next.is_empty() {
            return;
        }
        let pages = std::mem::take(&mut self.likes.next);
        self.likes.pending = pages.len();
        self.request_likes(pages, false, self.likes.sort);
    }

    pub fn sync_likes(&mut self) {
        self.sync_likes_sorted(self.likes.sort);
    }

    pub fn sync_likes_sorted(&mut self, sort: FavoriteSort) {
        self.begin_likes(true, true, sort);
    }

    fn begin_likes(&mut self, all: bool, refresh_first: bool, sort: FavoriteSort) {
        if self.likes.pending > 0 || !self.likes.pages.is_empty() {
            return;
        }
        let sources: Vec<_> = self
            .plugins
            .iter()
            .filter(|p| p.enabled && p.logged_in && p.has_library && !p.lx)
            .map(|p| (p.id.clone(), p.owner.clone(), p.epoch.clone()))
            .collect();
        let previous = self
            .live_cloud_likes_total()
            .or(self.likes.persisted_total)
            .filter(|&n| n > 0);
        let settled = self.likes.accounts_settled;
        self.likes = Likes {
            previous,
            accounts_settled: settled,
            sort,
            ..Default::default()
        };
        if sources.is_empty() {
            self.likes.message = "请先登录支持资料库的声源".into();
            return;
        }
        self.likes.message = "正在同步喜欢…".into();
        if self.paged {
            self.likes.pending = 1;
            let paged = self.paged;
            let fallback_sources = sources.clone();
            if !self.submit(Group::Likes, move |task| {
                match read_unified(task, &sources, 0, all, refresh_first, sort) {
                    Ok(true) => task.deliver(|o| o.source_finished(false)),
                    Ok(false) => {
                        // 旧版 Bridge 未实现聚合排序接口时，平滑回退到逐源分页拉取。
                        let mut failed = false;
                        for (source, owner, epoch) in fallback_sources {
                            let shelf = Shelf {
                                source,
                                kind: "liked".into(),
                                account: true,
                                ..Default::default()
                            };
                            if read_single_source(task, &shelf, &owner, &epoch, paged, 0, all, sort)
                                .is_err()
                            {
                                failed = true;
                            }
                        }
                        task.deliver(move |o| o.source_finished(failed))
                    }
                    Err(_) => task.deliver(|o| o.source_finished(true)),
                }
            }) {
                self.source_finished(true);
            }
        } else {
            let legacy = sources
                .into_iter()
                .map(|(id, owner, epoch)| (id, owner, epoch, 0))
                .collect::<Vec<_>>();
            self.likes.pending = legacy.len();
            self.request_likes(legacy, all, sort);
        }
    }

    fn request_likes(
        &mut self,
        sources: Vec<(String, String, String, usize)>,
        all: bool,
        sort: FavoriteSort,
    ) {
        let paged = self.paged;
        for (source, owner, epoch, offset) in sources {
            if !self.submit(Group::Likes, move |task| {
                let shelf = Shelf {
                    source,
                    kind: "liked".into(),
                    account: true,
                    ..Default::default()
                };
                let failed =
                    read_single_source(task, &shelf, &owner, &epoch, paged, offset, all, sort)
                        .is_err();
                task.deliver(move |o| o.source_finished(failed))
            }) {
                self.source_finished(true);
            }
        }
    }
}

#[cfg(test)]
#[path = "likes_tests.rs"]
mod tests;
