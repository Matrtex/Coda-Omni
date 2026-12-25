// 同一封面 URL 合并为一次请求，并用后台一次性内存索引驱动有界磁盘缓存（UI 线程零 NTFS 系统调用）。
use super::{engine::Group, transport::escape, Online};
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    fs::{self, File, OpenOptions},
    hash::{Hash, Hasher},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    thread,
    time::{Duration, Instant, SystemTime},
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
const MAX_DISK_CACHE_FILES: usize = 256;
const MAX_DISK_CACHE_FILE_BYTES: u64 = 8 << 20;
const CACHE_EXTENSIONS: [&str; 5] = ["jpg", "png", "webp", "gif", "bmp"];

static PRUNING: AtomicBool = AtomicBool::new(false);

struct PruneGuard;

impl PruneGuard {
    fn try_acquire() -> Option<Self> {
        PRUNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()
            .map(|_| Self)
    }
}

impl Drop for PruneGuard {
    fn drop(&mut self) {
        PRUNING.store(false, Ordering::Release);
    }
}

fn scan_disk_cache_dir(dir: &Path) -> HashMap<String, (PathBuf, usize)> {
    let mut index = HashMap::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return index;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        if !CACHE_EXTENSIONS
            .iter()
            .any(|allowed| ext.eq_ignore_ascii_case(allowed))
        {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() && meta.len() > 0 && meta.len() <= MAX_DISK_CACHE_FILE_BYTES {
            index.insert(stem.to_owned(), (path, meta.len() as usize));
        }
    }
    index
}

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
        matches!(
            self.images.items.get(url).map(|e| &e.state),
            Some(State::Failed(_))
        )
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
            let (state, indexed) = match task
                .http
                .download_with_timeout("GET", &request, &[], 8 << 20, IMAGE_DOWNLOAD_TIMEOUT_MS)
                .ok()
            {
                Some(data) => {
                    if let Some((path, bytes)) = store_cached(&cache_dir, &cache_stem, &data, serial)
                    {
                        (
                            State::Ready {
                                path: path.clone(),
                                size: bytes,
                                _handle: None,
                            },
                            Some((cache_stem, path, bytes)),
                        )
                    } else {
                        (
                            store(&temp_dir, &data, serial)
                                .unwrap_or_else(|| State::Failed(Instant::now())),
                            None,
                        )
                    }
                }
                None => (State::Failed(Instant::now()), None),
            };
            task.deliver(move |o| {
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

fn detect_extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("gif")
    } else if data.starts_with(b"BM") {
        Some("bmp")
    } else {
        None
    }
}

fn cache_stem_for_sized(url: &str, size: CoverSize) -> String {
    let base = cache_stem_for(url);
    match size.size_param() {
        Some(s) => format!("{base}-s{s}"),
        None => base,
    }
}

fn cache_stem_for(url: &str) -> String {
    let normalized = super::normalize_image_url(url);
    let mut h1 = DefaultHasher::new();
    0x636f_6461_5f61u64.hash(&mut h1);
    normalized.hash(&mut h1);
    let mut h2 = DefaultHasher::new();
    0x6f6d_6e69_5f62u64.hash(&mut h2);
    normalized.len().hash(&mut h2);
    normalized.hash(&mut h2);
    format!("c-{:016x}{:016x}", h1.finish(), h2.finish())
}

fn prune_disk_cache(dir: &Path) {
    let Some(_guard) = PruneGuard::try_acquire() else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let stamp = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            Some((stamp, e.path()))
        })
        .collect();
    if files.len() <= MAX_DISK_CACHE_FILES {
        return;
    }
    files.sort_unstable_by_key(|(t, _)| *t);
    let excess = files.len() - MAX_DISK_CACHE_FILES;
    for (_, path) in files.into_iter().take(excess) {
        let _ = fs::remove_file(path);
    }
}

fn store_cached(dir: &Path, stem: &str, data: &[u8], serial: u64) -> Option<(PathBuf, usize)> {
    if data.is_empty() || data.len() as u64 > MAX_DISK_CACHE_FILE_BYTES {
        return None;
    }
    let extension = detect_extension(data)?;
    fs::create_dir_all(dir).ok()?;
    let target = dir.join(format!("{stem}.{extension}"));
    let tmp = dir.join(format!(
        "{stem}-{}-{serial:016x}.tmp",
        std::process::id()
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&tmp)
        .ok()?;
    if file.write_all(data).is_err() {
        drop(file);
        let _ = fs::remove_file(&tmp);
        return None;
    }
    drop(file);
    if fs::rename(&tmp, &target).is_err() {
        let _ = fs::remove_file(&tmp);
        if !target.is_file() {
            return None;
        }
    }
    if serial.is_multiple_of(32) {
        prune_disk_cache(dir);
    }
    Some((target, data.len()))
}

fn store(dir: &Path, data: &[u8], serial: u64) -> Option<State> {
    let extension = detect_extension(data)?;
    fs::create_dir_all(dir).ok()?;
    let path = dir.join(format!("{}-{serial:016x}.{extension}", std::process::id()));
    let mut handle = OpenOptions::new()
        .create_new(true)
        .write(true)
        .custom_flags(0x04000000)
        .open(&path)
        .ok()?;
    handle.write_all(data).ok()?;
    Some(State::Ready {
        path,
        size: data.len(),
        _handle: Some(handle),
    })
}

#[cfg(test)]
#[path = "artwork_tests.rs"]
mod tests;
