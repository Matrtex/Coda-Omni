// 已播放完整在线音轨的磁盘 LRU 缓存：纯后台原子写入与淘汰，零 UI 线程磁盘 I/O，损坏自动自愈回退在线流。
#[path = "audio_cache_io.rs"]
mod io_util;

use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{self, SyncSender},
        Arc, Mutex,
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

pub const CACHE_CAPS_MB: [u32; 4] = [256, 512, 1024, 2048];
pub const DEFAULT_CACHE_MAX_MB: u32 = 512;

pub fn normalize_cap_mb(mb: u32) -> u32 {
    if CACHE_CAPS_MB.contains(&mb) {
        mb
    } else {
        DEFAULT_CACHE_MAX_MB
    }
}

/// 按 `sha256(source:track_id:quality)` 生成 64 位小写十六进制缓存键。
pub fn cache_key(source: &str, track_id: &str, quality: &str) -> String {
    let mut h = Sha256::new();
    h.update(source.as_bytes());
    h.update(b":");
    h.update(track_id.as_bytes());
    h.update(b":");
    h.update(quality.as_bytes());
    let digest = h.finalize();
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    hex
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

#[derive(Clone, Debug)]
pub(crate) struct CacheEntry {
    pub(crate) filename: String,
    pub(crate) size: u64,
    pub(crate) accessed_ms: u64,
}

#[derive(Debug)]
pub(crate) struct CacheIndex {
    pub(crate) entries: HashMap<String, CacheEntry>,
    pub(crate) last_quality: HashMap<(String, String), String>,
    pub(crate) actual_quality: HashMap<String, String>,
    pub(crate) total_bytes: u64,
    pub(crate) enabled: bool,
    pub(crate) max_bytes: u64,
}

impl CacheIndex {
    pub(crate) fn new(enabled: bool, max_mb: u32) -> Self {
        Self {
            entries: HashMap::new(),
            last_quality: HashMap::new(),
            actual_quality: HashMap::new(),
            total_bytes: 0,
            enabled,
            max_bytes: u64::from(normalize_cap_mb(max_mb)) * 1024 * 1024,
        }
    }

    pub(crate) fn insert_committed(
        &mut self,
        key: String,
        filename: String,
        size: u64,
        accessed_ms: u64,
    ) -> Vec<String> {
        if let Some(old) = self.entries.remove(&key) {
            self.total_bytes = self.total_bytes.saturating_sub(old.size);
        }
        self.total_bytes = self.total_bytes.saturating_add(size);
        self.entries.insert(
            key,
            CacheEntry {
                filename,
                size,
                accessed_ms,
            },
        );
        self.evict_to_cap()
    }

    pub(crate) fn touch(&mut self, key: &str, accessed_ms: u64) -> Option<String> {
        let entry = self.entries.get_mut(key)?;
        entry.accessed_ms = accessed_ms;
        Some(entry.filename.clone())
    }

    pub(crate) fn evict(&mut self, key: &str) -> Option<String> {
        self.actual_quality.remove(key);
        let old = self.entries.remove(key)?;
        self.total_bytes = self.total_bytes.saturating_sub(old.size);
        Some(old.filename)
    }

    pub(crate) fn evict_to_cap(&mut self) -> Vec<String> {
        let mut removed = Vec::new();
        while self.total_bytes > self.max_bytes && !self.entries.is_empty() {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(k, v)| (v.accessed_ms, k.as_str()))
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            if let Some(file) = self.evict(&oldest_key) {
                removed.push(file);
            }
        }
        removed
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }
}

enum CacheCmd {
    Download {
        key: String,
        source: String,
        track_id: String,
        quality: String,
        url: String,
        cancel: Arc<AtomicBool>,
    },
    Touch(PathBuf),
    SaveActualMeta(HashMap<String, String>),
    Delete(PathBuf),
    EnforceCap,
    Clear,
}

#[derive(Clone)]
pub struct AudioCache {
    dir: PathBuf,
    index: Arc<Mutex<CacheIndex>>,
    total_bytes: Arc<AtomicU64>,
    entry_count: Arc<AtomicUsize>,
    tx: SyncSender<CacheCmd>,
    active_cancel: Arc<Mutex<Option<Arc<AtomicBool>>>>,
}

impl AudioCache {
    pub fn start(dir: PathBuf, enabled: bool, max_mb: u32) -> Self {
        let index = Arc::new(Mutex::new(CacheIndex::new(enabled, max_mb)));
        let total_bytes = Arc::new(AtomicU64::new(0));
        let entry_count = Arc::new(AtomicUsize::new(0));
        let (tx, rx) = mpsc::sync_channel::<CacheCmd>(64);

        let bg_dir = dir.clone();
        let bg_index = index.clone();
        let bg_bytes = total_bytes.clone();
        let bg_count = entry_count.clone();
        let _ = thread::Builder::new()
            .name("coda-audio-cache".into())
            .spawn(move || {
                scan_existing(&bg_dir, &bg_index, &bg_bytes, &bg_count);
                for cmd in rx {
                    handle_cmd(&bg_dir, &bg_index, &bg_bytes, &bg_count, cmd);
                }
            });

        Self {
            dir,
            index,
            total_bytes,
            entry_count,
            tx,
            active_cancel: Arc::new(Mutex::new(None)),
        }
    }

    pub fn stats(&self) -> (u64, usize) {
        (
            self.total_bytes.load(Ordering::Relaxed),
            self.entry_count.load(Ordering::Relaxed),
        )
    }

    pub fn configure(&self, enabled: bool, max_mb: u32) {
        if let Ok(mut idx) = self.index.lock() {
            idx.enabled = enabled;
            idx.max_bytes = u64::from(normalize_cap_mb(max_mb)) * 1024 * 1024;
        }
        if !enabled {
            self.cancel_download();
        }
        let _ = self.tx.try_send(CacheCmd::EnforceCap);
    }

    pub fn clear(&self) {
        self.cancel_download();
        if let Ok(mut idx) = self.index.lock() {
            idx.clear();
            idx.last_quality.clear();
            idx.actual_quality.clear();
        }
        self.total_bytes.store(0, Ordering::Relaxed);
        self.entry_count.store(0, Ordering::Relaxed);
        let _ = self.tx.try_send(CacheCmd::Clear);
    }

    pub fn cancel_download(&self) {
        if let Ok(mut guard) = self.active_cancel.lock() {
            if let Some(flag) = guard.take() {
                flag.store(true, Ordering::Release);
            }
        }
    }

    pub fn record_quality(&self, source: &str, track_id: &str, quality: &str) {
        if source.is_empty() || track_id.is_empty() || quality.is_empty() {
            return;
        }
        if let Ok(mut idx) = self.index.lock() {
            idx.last_quality
                .insert((source.to_owned(), track_id.to_owned()), quality.to_owned());
        }
    }

    pub fn record_actual_quality(
        &self,
        source: &str,
        track_id: &str,
        quality: &str,
        actual_quality: &str,
    ) {
        if source.is_empty() || track_id.is_empty() || quality.is_empty() {
            return;
        }
        let key = cache_key(source, track_id, quality);
        if let Ok(mut idx) = self.index.lock() {
            let trimmed = actual_quality.trim();
            if trimmed.is_empty() {
                idx.actual_quality.remove(&key);
            } else {
                idx.actual_quality.insert(key, trimmed.to_owned());
            }
            let _ = self.tx.try_send(CacheCmd::SaveActualMeta(idx.actual_quality.clone()));
        }
    }

    pub fn lookup_actual_quality(&self, key: &str) -> String {
        self.index
            .lock()
            .ok()
            .and_then(|idx| idx.actual_quality.get(key).cloned())
            .unwrap_or_default()
    }

    /// 纯内存查表（零 UI 线程磁盘 I/O）：命中后返回 `(cache_key, quality, local_path)` 并异步刷新 LRU 时间戳。
    pub fn lookup(
        &self,
        source: &str,
        track_id: &str,
        preferred_quality: &str,
    ) -> Option<(String, String, PathBuf)> {
        let mut idx = self.index.lock().ok()?;
        if !idx.enabled || source.is_empty() || track_id.is_empty() {
            return None;
        }
        let quality = if !preferred_quality.trim().is_empty() {
            preferred_quality.trim().to_owned()
        } else {
            idx.last_quality
                .get(&(source.to_owned(), track_id.to_owned()))?
                .clone()
        };
        let key = cache_key(source, track_id, &quality);
        let filename = idx.touch(&key, now_epoch_ms())?;
        let path = self.dir.join(filename);
        let _ = self.tx.try_send(CacheCmd::Touch(path.clone()));
        Some((key, quality, path))
    }

    /// 自愈淘汰：本地缓存文件缺失或解码失败时立即移除索引并异步清理磁盘文件。
    pub fn evict(&self, key: &str) {
        let removed = if let Ok(mut idx) = self.index.lock() {
            let file = idx.evict(key);
            self.total_bytes.store(idx.total_bytes, Ordering::Relaxed);
            self.entry_count.store(idx.entries.len(), Ordering::Relaxed);
            file
        } else {
            None
        };
        if let Some(filename) = removed {
            let _ = self.tx.try_send(CacheCmd::Delete(self.dir.join(filename)));
        }
    }

    /// 在后台下载并原子提交完整非试听音轨；试听/预览片段严格跳过不缓存。
    pub fn schedule_download(
        &self,
        source: &str,
        track_id: &str,
        quality: &str,
        is_preview: bool,
        ticket_url: &str,
    ) {
        if is_preview
            || source.is_empty()
            || track_id.is_empty()
            || quality.is_empty()
            || !super::stream::valid_ticket(ticket_url)
        {
            return;
        }
        let key = cache_key(source, track_id, quality);
        let should_run = self
            .index
            .lock()
            .ok()
            .is_some_and(|idx| idx.enabled && !idx.entries.contains_key(&key));
        if !should_run {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        if let Ok(mut guard) = self.active_cancel.lock() {
            if let Some(prev) = guard.replace(cancel.clone()) {
                prev.store(true, Ordering::Release);
            }
        }
        let _ = self.tx.try_send(CacheCmd::Download {
            key,
            source: source.to_owned(),
            track_id: track_id.to_owned(),
            quality: quality.to_owned(),
            url: ticket_url.to_owned(),
            cancel,
        });
    }
}

fn sync_atomics(idx: &CacheIndex, total: &AtomicU64, count: &AtomicUsize) {
    total.store(idx.total_bytes, Ordering::Relaxed);
    count.store(idx.entries.len(), Ordering::Relaxed);
    crate::window_loop::notify_async_ready();
}

fn is_valid_key_hex(stem: &str) -> bool {
    stem.len() == 64 && stem.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn scan_existing(
    dir: &Path,
    index: &Arc<Mutex<CacheIndex>>,
    total_bytes: &Arc<AtomicU64>,
    entry_count: &Arc<AtomicUsize>,
) {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };
    let mut found = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.ends_with(".part") {
            let _ = fs::remove_file(&path);
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 {
            let _ = fs::remove_file(&path);
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if !is_valid_key_hex(stem) {
            continue;
        }
        let accessed_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        found.push((stem.to_owned(), name.to_owned(), meta.len(), accessed_ms));
    }
    let meta_path = dir.join("actual_quality.json");
    let persisted_actual: HashMap<String, String> = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();
    let evicted = if let Ok(mut idx) = index.lock() {
        for (key, filename, size, accessed_ms) in found {
            idx.total_bytes = idx.total_bytes.saturating_add(size);
            idx.entries.insert(
                key,
                CacheEntry {
                    filename,
                    size,
                    accessed_ms,
                },
            );
        }
        for (key, actual) in persisted_actual {
            if idx.entries.contains_key(&key) && !actual.trim().is_empty() {
                idx.actual_quality.insert(key, actual.trim().to_owned());
            }
        }
        let removed = idx.evict_to_cap();
        sync_atomics(&idx, total_bytes, entry_count);
        removed
    } else {
        Vec::new()
    };
    for file in evicted {
        let _ = fs::remove_file(dir.join(file));
    }
}

fn handle_cmd(
    dir: &Path,
    index: &Arc<Mutex<CacheIndex>>,
    total_bytes: &Arc<AtomicU64>,
    entry_count: &Arc<AtomicUsize>,
    cmd: CacheCmd,
) {
    match cmd {
        CacheCmd::Touch(path) => {
            if let Ok(file) = fs::OpenOptions::new().write(true).open(&path) {
                let _ = file.set_modified(SystemTime::now());
            }
        }
        CacheCmd::SaveActualMeta(meta) => {
            let path = dir.join("actual_quality.json");
            if meta.is_empty() {
                let _ = fs::remove_file(&path);
            } else if let Ok(json) = serde_json::to_vec(&meta) {
                let tmp = dir.join("actual_quality.json.part");
                if fs::write(&tmp, &json).is_ok() {
                    let _ = fs::rename(&tmp, &path);
                }
            }
        }
        CacheCmd::Delete(path) => {
            let _ = fs::remove_file(path);
        }
        CacheCmd::EnforceCap => {
            let evicted = if let Ok(mut idx) = index.lock() {
                let removed = idx.evict_to_cap();
                sync_atomics(&idx, total_bytes, entry_count);
                removed
            } else {
                Vec::new()
            };
            for file in evicted {
                let _ = fs::remove_file(dir.join(file));
            }
        }
        CacheCmd::Clear => {
            if let Ok(entries) = fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let _ = fs::remove_file(entry.path());
                }
            }
            crate::window_loop::notify_async_ready();
        }
        CacheCmd::Download {
            key,
            source,
            track_id,
            quality,
            url,
            cancel,
        } => {
            if cancel.load(Ordering::Acquire) {
                return;
            }
            if let Some((filename, size)) = io_util::download_ticket_atomic(dir, &key, &url, &cancel) {
                let evicted = if let Ok(mut idx) = index.lock() {
                    if !idx.enabled {
                        vec![filename]
                    } else {
                        idx.last_quality.insert((source, track_id), quality);
                        let removed = idx.insert_committed(key, filename, size, now_epoch_ms());
                        sync_atomics(&idx, total_bytes, entry_count);
                        removed
                    }
                } else {
                    Vec::new()
                };
                for file in evicted {
                    let _ = fs::remove_file(dir.join(file));
                }
            }
        }
    }
}

pub fn format_cache_bytes(bytes: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * MB;
    if bytes as f64 >= GB {
        format!("{:.2} GB", bytes as f64 / GB)
    } else if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        "0 MB".into()
    }
}

#[cfg(test)]
#[path = "audio_cache_tests.rs"]
mod tests;
