// 同一封面 URL 合并为一次请求，并用后台一次性内存索引驱动有界磁盘缓存（UI 线程零 NTFS 系统调用）。
#[path = "artwork_cache.rs"]
mod disk;

use super::{engine::Group, transport::escape, Online};
use disk::{cache_stem_for_sized, scan_disk_cache_dir, store, store_cached};
#[cfg(test)]
use disk::{cache_stem_for, prune_disk_cache_with_limits, PruneGuard, MAX_DISK_CACHE_FILES};
use std::{
    collections::HashMap,
    fs::File,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

/// 封面请求尺寸档位：小缩略图走轻量 CDN 档加速列表/侧栏/头像加载，大图保持原始高清。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoverSize {
    /// 列表行、侧栏歌单、评论/账号头像（<= 80 DIP，请求 160px 缩略图）
    Thumb160,
    /// 首页/搜索卡片、专辑墙磁贴（81..=184 DIP，请求 300px 缩略图）
    Card300,
    /// 舞台主封面、Cover Flow 与歌手/专辑/歌单详情 Hero（保持原图高清）
    Full,
}

impl CoverSize {
    pub fn for_extent(side_dip: f32) -> Self {
        if side_dip <= 80.0 {
            Self::Thumb160
        } else if side_dip <= 184.0 {
            Self::Card300
        } else {
            Self::Full
        }
    }

    pub const fn size_param(self) -> Option<u32> {
        match self {
            Self::Thumb160 => Some(160),
            Self::Card300 => Some(300),
            Self::Full => None,
        }
    }

    pub const fn is_full(self) -> bool {
        matches!(self, Self::Full)
    }

    /// 优先复用已就绪的更大尺寸缓存，杜绝小图覆盖大图，同时避免重复下载。
    const fn reuse_candidates(self) -> &'static [Self] {
        match self {
            Self::Thumb160 => &[Self::Full, Self::Card300, Self::Thumb160],
            Self::Card300 => &[Self::Full, Self::Card300],
            Self::Full => &[Self::Full],
        }
    }
}

#[derive(Default)]
pub(super) struct Images {
    items: HashMap<String, Entry>,
    disk_index: HashMap<String, (PathBuf, usize)>,
    disk_index_root: PathBuf,
    disk_index_rx: Option<Receiver<HashMap<String, (PathBuf, usize)>>>,
    disk_index_loaded: bool,
    serial: u64,
    revision: u64,
    bytes: usize,
    frame_budget: Option<usize>,
    deferred: bool,
}
struct Entry {
    state: State,
    last: Instant,
}
enum State {
    Downloading {
        priority: bool,
    },
    Failed(Instant),
    Ready {
        path: PathBuf,
        size: usize,
        _handle: Option<File>,
    },
}

const IMAGE_DOWNLOAD_TIMEOUT_MS: i32 = 12_000;
const IMAGE_RETRY_COOLDOWN: Duration = Duration::from_secs(12);
const PRIORITY_RETRY_COOLDOWN: Duration = Duration::from_secs(3);

impl Online {
    /// 在后台线程一次性扫描 artwork-cache/ 构建内存索引，彻底消除 UI 线程逐帧 symlink_metadata 风暴。
    pub(super) fn start_disk_cache_index(&mut self) {
        if self.root.as_os_str().is_empty() {
            return;
        }
        let cache_dir = self.root.join("artwork-cache");
        if self.images.disk_index_root == cache_dir
            && (self.images.disk_index_loaded || self.images.disk_index_rx.is_some())
        {
            return;
        }
        self.images.disk_index_root = cache_dir.clone();
        self.images.disk_index_loaded = false;
        let (tx, rx) = mpsc::sync_channel(1);
        self.images.disk_index_rx = Some(rx);
        let _ = thread::Builder::new()
            .name("artwork-index".into())
            .spawn(move || {
                let map = scan_disk_cache_dir(&cache_dir);
                let _ = tx.send(map);
                crate::window_loop::notify_async_ready();
            });
    }

    /// 消费后台磁盘缓存索引构建结果；就绪时推进封面版本号触发 UI 首帧秒显本地缓存。
    pub(super) fn poll_disk_index(&mut self) -> bool {
        let Some(rx) = self.images.disk_index_rx.as_ref() else {
            return false;
        };
        match rx.try_recv() {
            Ok(mut scanned) => {
                self.images.disk_index_rx = None;
                self.images.disk_index_loaded = true;
                // 保留索引构建期间新写入的条目，再合并历史磁盘索引。
                for (stem, entry) in self.images.disk_index.drain() {
                    scanned.insert(stem, entry);
                }
                let non_empty = !scanned.is_empty();
                self.images.disk_index = scanned;
                if non_empty {
                    self.images.revision = self.images.revision.wrapping_add(1);
                }
                non_empty
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.images.disk_index_rx = None;
                self.images.disk_index_loaded = true;
                false
            }
            Err(mpsc::TryRecvError::Empty) => false,
        }
    }

    pub fn cover(&mut self, url: &str) -> Option<PathBuf> {
        self.fetch_cover(url, CoverSize::Full, false)
    }

    pub fn cover_priority(&mut self, url: &str) -> Option<PathBuf> {
        self.fetch_cover(url, CoverSize::Full, true)
    }

    pub fn cover_sized(&mut self, url: &str, size: CoverSize) -> Option<PathBuf> {
        self.fetch_cover(url, size, false)
    }

    pub fn cover_sized_priority(&mut self, url: &str, size: CoverSize) -> Option<PathBuf> {
        self.fetch_cover(url, size, true)
    }

    pub fn cover_failed(&self, url: &str) -> bool {
        if self.cover_ready(url) {
            return false;
        }
        let mut saw_failed = false;
        for &size in CoverSize::Thumb160.reuse_candidates() {
            let key = item_key_for(url, size);
            match self.images.items.get(&key).map(|e| &e.state) {
                Some(State::Downloading { .. }) => return false,
                Some(State::Failed(_)) => saw_failed = true,
                _ => {}
            }
        }
        saw_failed
    }

    pub fn cover_cooling_down(&self, url: &str, size: CoverSize, priority: bool) -> bool {
        for &cand in size.reuse_candidates() {
            let key = item_key_for(url, cand);
            if matches!(
                self.images.items.get(&key).map(|e| &e.state),
                Some(State::Ready { .. })
            ) {
                return false;
            }
        }
        let cooldown = if priority {
            PRIORITY_RETRY_COOLDOWN
        } else {
            IMAGE_RETRY_COOLDOWN
        };
        let key = item_key_for(url, size);
        matches!(
            self.images.items.get(&key).map(|e| &e.state),
            Some(State::Failed(at)) if at.elapsed() < cooldown
        )
    }

    /// 若内存或磁盘索引中已有任意尺寸（优先大图）已就绪缓存，直接返回路径供即时预览并等待高清升级。
    pub fn cover_preview_ready(&mut self, url: &str) -> Option<PathBuf> {
        if url.is_empty() || url.len() > 8192 {
            return None;
        }
        for &cand in CoverSize::Thumb160.reuse_candidates() {
            let key = item_key_for(url, cand);
            if let Some(entry) = self.images.items.get_mut(&key) {
                if let State::Ready { path, .. } = &entry.state {
                    entry.last = Instant::now();
                    return Some(path.clone());
                }
            }
        }
        if !self.root.as_os_str().is_empty() {
            for &cand in CoverSize::Thumb160.reuse_candidates() {
                let stem = cache_stem_for_sized(url, cand);
                if let Some((path, bytes)) = self.images.disk_index.get(&stem).cloned() {
                    let cand_key = item_key_for(url, cand);
                    self.images.update(
                        cand_key,
                        State::Ready {
                            path: path.clone(),
                            size: bytes,
                            _handle: None,
                        },
                    );
                    return Some(path);
                }
            }
        }
        None
    }

    #[cfg(test)]
    pub(crate) fn inject_cover_failed_for_test(&mut self, url: &str, size: CoverSize, age: Duration) {
        let key = item_key_for(url, size);
        let at = Instant::now().checked_sub(age).unwrap_or_else(Instant::now);
        self.images.update(key, State::Failed(at));
    }

    /// 当 WIC 解码遭遇磁盘缓存文件缺失（NotFound）时自愈：剔除陈旧内存索引与就绪项并触发重下。
    pub fn invalidate_missing_cache_path(&mut self, missing_path: &Path) -> bool {
        let in_cache_dir = !self.images.disk_index_root.as_os_str().is_empty()
            && missing_path.starts_with(&self.images.disk_index_root);
        let stem = missing_path
            .file_stem()
            .and_then(|s| s.to_str())
            .map(str::to_owned);
        let removed_index = stem
            .as_deref()
            .and_then(|s| self.images.disk_index.remove(s))
            .is_some();
        let removed_item = self.images.evict_ready_path(missing_path, stem.as_deref());
        if in_cache_dir || removed_index || removed_item {
            self.images.revision = self.images.revision.wrapping_add(1);
            return true;
        }
        false
    }

    pub fn cover_ready(&self, url: &str) -> bool {
        CoverSize::Thumb160.reuse_candidates().iter().any(|&size| {
            let key = item_key_for(url, size);
            matches!(
                self.images.items.get(&key).map(|e| &e.state),
                Some(State::Ready { .. })
            )
        })
    }

    /// 侧栏缓存命中判定：当待画封面已落盘就绪，或此前被延迟/取消且现在已可发起下载时，失效侧栏缓存触发重绘。
    pub fn cover_needs_redraw_for_sidebar(&self, url: &str) -> bool {
        if self.cover_ready(url) {
            return true;
        }
        if !self.ready || route_sized(url, CoverSize::Thumb160).is_none() {
            return false;
        }
        let downloading = CoverSize::Thumb160.reuse_candidates().iter().any(|&size| {
            let key = item_key_for(url, size);
            matches!(
                self.images.items.get(&key).map(|e| &e.state),
                Some(State::Downloading { .. })
            )
        });
        !downloading && !self.cover_cooling_down(url, CoverSize::Thumb160, true)
    }

    pub fn cancel_images(&mut self) {
        self.cancel(Group::Image);
        self.images.clear_downloading();
    }

    /// 设置冷启动期间每帧普通远程封面的最大新发请求数；超出预算的封面留待后续帧切片拉取。
    pub fn begin_cover_budget(&mut self, limit: Option<usize>) {
        self.images.frame_budget = limit;
        self.images.deferred = false;
    }

    pub fn has_deferred_covers(&self) -> bool {
        self.images.deferred
    }

    fn fetch_cover(&mut self, url: &str, size: CoverSize, priority: bool) -> Option<PathBuf> {
        if url.is_empty() || url.len() > 8192 {
            return None;
        }
        let retry_cooldown = if priority {
            PRIORITY_RETRY_COOLDOWN
        } else {
            IMAGE_RETRY_COOLDOWN
        };
        let key = item_key_for(url, size);
        // 1. 若更大或相同尺寸已在内存中就绪，直接复用，避免重复网络请求。
        for &cand in size.reuse_candidates() {
            let cand_key = item_key_for(url, cand);
            if let Some(entry) = self.images.items.get_mut(&cand_key) {
                if let State::Ready { path, .. } = &entry.state {
                    entry.last = Instant::now();
                    return Some(path.clone());
                }
            }
        }
        if let Some(entry) = self.images.items.get_mut(&key) {
            entry.last = Instant::now();
            match &entry.state {
                State::Ready { path, .. } => return Some(path.clone()),
                State::Downloading { priority: p } if !priority || *p => return None,
                State::Downloading { .. } => (),
                State::Failed(at) if at.elapsed() < retry_cooldown => return None,
                State::Failed(_) => (),
            }
        }
        // 2. 仅查询内存索引（UI 线程零文件系统调用）；优先复用更大尺寸的磁盘缓存，绝不用小图顶替大图。
        let cache_stem = cache_stem_for_sized(url, size);
        if !self.root.as_os_str().is_empty() {
            if !self.images.disk_index_loaded && self.images.disk_index_rx.is_none() {
                self.start_disk_cache_index();
            }
            for &cand in size.reuse_candidates() {
                let stem = cache_stem_for_sized(url, cand);
                if let Some((path, bytes)) = self.images.disk_index.get(&stem).cloned() {
                    let cand_key = item_key_for(url, cand);
                    self.images.update(
                        cand_key,
                        State::Ready {
                            path: path.clone(),
                            size: bytes,
                            _handle: None,
                        },
                    );
                    return Some(path);
                }
            }
        }
        if !self.ready {
            return None;
        }
        if !priority {
            if let Some(rem) = self.images.frame_budget.as_mut() {
                if *rem == 0 {
                    self.images.deferred = true;
                    return None;
                }
                *rem -= 1;
            }
        }
        let request = route_sized(url, size)?;
        let cache_dir = self.root.join("artwork-cache");
        let temp_dir = self.root.join("artwork");
        self.images.serial = self.images.serial.wrapping_add(1);
        let serial = self.images.serial;
        let group = if priority {
            Group::PriorityImage
        } else {
            Group::Image
        };
        let deliver_key = key.clone();
        if self.submit(group, move |task| {
            let (state, indexed, pruned) = match task
                .http
                .download_with_timeout("GET", &request, &[], 8 << 20, IMAGE_DOWNLOAD_TIMEOUT_MS)
                .ok()
            {
                Some(data) => {
                    if let Some((path, bytes, pruned)) =
                        store_cached(&cache_dir, &cache_stem, &data, serial)
                    {
                        (
                            State::Ready {
                                path: path.clone(),
                                size: bytes,
                                _handle: None,
                            },
                            Some((cache_stem, path, bytes)),
                            pruned,
                        )
                    } else {
                        (
                            store(&temp_dir, &data, serial)
                                .unwrap_or_else(|| State::Failed(Instant::now())),
                            None,
                            Vec::new(),
                        )
                    }
                }
                None => (State::Failed(Instant::now()), None, Vec::new()),
            };
            task.deliver(move |o| {
                if !pruned.is_empty() {
                    o.images.evict_pruned_stems(&pruned);
                }
                if let Some((stem, path, bytes)) = indexed {
                    o.images.disk_index.insert(stem, (path, bytes));
                }
                o.images.update(deliver_key, state);
            })
        }) {
            self.images.update(key, State::Downloading { priority });
        }
        None
    }
}

impl Images {
    pub(super) fn revision(&self) -> u64 {
        self.revision
    }

    pub(super) fn clear_downloading(&mut self) {
        self.items
            .retain(|_, e| !matches!(e.state, State::Downloading { priority: false }));
    }

    pub(super) fn evict_pruned_stems(&mut self, stems: &[String]) {
        for stem in stems {
            let removed_path = self.disk_index.remove(stem).map(|(p, _)| p);
            let mut freed = 0usize;
            self.items.retain(|_, e| {
                let drop_it = match &e.state {
                    State::Ready { path, size, .. } => {
                        let matched = removed_path.as_ref().is_some_and(|p| p == path)
                            || path.file_stem().and_then(|s| s.to_str()) == Some(stem.as_str());
                        if matched {
                            freed += *size;
                        }
                        matched
                    }
                    _ => false,
                };
                !drop_it
            });
            self.bytes = self.bytes.saturating_sub(freed);
        }
    }

    fn evict_ready_path(&mut self, target: &Path, stem: Option<&str>) -> bool {
        let mut freed = 0usize;
        let mut removed = false;
        self.items.retain(|_, e| {
            let drop_it = match &e.state {
                State::Ready { path, size, .. } => {
                    let matched = path == target
                        || stem.is_some_and(|s| path.file_stem().and_then(|x| x.to_str()) == Some(s));
                    if matched {
                        freed += *size;
                        removed = true;
                    }
                    matched
                }
                _ => false,
            };
            !drop_it
        });
        self.bytes = self.bytes.saturating_sub(freed);
        removed
    }

    fn update(&mut self, key: String, state: State) {
        if matches!(state, State::Failed(_))
            && matches!(
                self.items.get(&key),
                Some(Entry {
                    state: State::Ready { .. },
                    ..
                })
            )
        {
            return;
        }
        let completed = !matches!(state, State::Downloading { .. });
        if let State::Ready { size, .. } = &state {
            self.bytes += size;
        }
        if let Some(Entry {
            state: State::Ready { size, .. },
            ..
        }) = self.items.insert(
            key,
            Entry {
                state,
                last: Instant::now(),
            },
        ) {
            self.bytes = self.bytes.saturating_sub(size);
        }
        if completed {
            self.revision = self.revision.wrapping_add(1);
        }
        while self.items.len() > 256 || self.bytes > 64 << 20 {
            let Some(key) = self
                .items
                .iter()
                .filter(|(_, e)| !matches!(e.state, State::Downloading { .. }))
                .min_by_key(|(_, e)| e.last)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(Entry {
                state: State::Ready { size, .. },
                ..
            }) = self.items.remove(&key)
            {
                self.bytes = self.bytes.saturating_sub(size);
            }
        }
    }
}

fn item_key_for(url: &str, size: CoverSize) -> String {
    match size.size_param() {
        Some(s) => format!("{url}\0s{s}"),
        None => url.to_string(),
    }
}

#[cfg(test)]
fn route(url: &str) -> Option<String> {
    route_sized(url, CoverSize::Full)
}

fn route_sized(url: &str, size: CoverSize) -> Option<String> {
    if url.contains(['\\', '#']) || url.chars().any(char::is_control) {
        return None;
    }
    if let Some(package) = url
        .strip_prefix("/api/plugins/")
        .and_then(|s| s.strip_suffix("/icon"))
    {
        return (super::valid_id(package) && !package.contains(['?', '#', '%']))
            .then(|| format!("/api/plugins/{}/icon", escape(package)));
    }
    let normalized = super::normalize_image_url(url);
    let url = normalized.as_str();
    if url.starts_with("/api/proxy/image?url=") {
        if let Some(s) = size.size_param() {
            if !url.contains("&size=") {
                return Some(format!("{url}&size={s}"));
            }
            return Some(url.to_string());
        }
        // 高清原图/Hero 请求移除旧缩略图 &size= 参数，让桥接层返回原始高清图。
        if let Some((base, rest)) = url.split_once("&size=") {
            let tail = rest
                .find('&')
                .map(|idx| &rest[idx..])
                .unwrap_or_default();
            return Some(format!("{base}{tail}"));
        }
        Some(url.to_string())
    } else if url.starts_with("https://") || url.starts_with("http://") {
        if let Some(s) = size.size_param() {
            Some(format!("/api/proxy/image?url={}&size={s}", escape(url)))
        } else {
            Some(format!("/api/proxy/image?url={}", escape(url)))
        }
    } else {
        None
    }
}

#[cfg(test)]
#[path = "artwork_tests.rs"]
mod tests;
