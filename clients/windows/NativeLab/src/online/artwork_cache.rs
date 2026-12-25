// 远程封面持久化磁盘缓存读写、哈希命名、后台目录索引扫描与文件数/体积双上限淘汰。
use super::{CoverSize, State};
use std::{
    collections::{hash_map::DefaultHasher, HashMap},
    fs::{self, OpenOptions},
    hash::{Hash, Hasher},
    io::Write,
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

pub(super) const MAX_DISK_CACHE_FILES: usize = 1024;
pub(super) const MAX_DISK_CACHE_TOTAL_BYTES: u64 = 64 << 20;
const MAX_DISK_CACHE_FILE_BYTES: u64 = 8 << 20;
const CACHE_EXTENSIONS: [&str; 5] = ["jpg", "png", "webp", "gif", "bmp"];

static PRUNING: AtomicBool = AtomicBool::new(false);

pub(super) struct PruneGuard;

impl PruneGuard {
    pub(super) fn try_acquire() -> Option<Self> {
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

pub(super) fn scan_disk_cache_dir(dir: &Path) -> HashMap<String, (PathBuf, usize)> {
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

pub(super) fn cache_stem_for_sized(url: &str, size: CoverSize) -> String {
    let base = cache_stem_for(url);
    match size.size_param() {
        Some(s) => format!("{base}-s{s}"),
        None => base,
    }
}

pub(super) fn cache_stem_for(url: &str) -> String {
    let normalized = crate::online::normalize_image_url(url);
    let mut h1 = DefaultHasher::new();
    0x636f_6461_5f61u64.hash(&mut h1);
    normalized.hash(&mut h1);
    let mut h2 = DefaultHasher::new();
    0x6f6d_6e69_5f62u64.hash(&mut h2);
    normalized.len().hash(&mut h2);
    normalized.hash(&mut h2);
    format!("c-{:016x}{:016x}", h1.finish(), h2.finish())
}

pub(super) fn prune_disk_cache(dir: &Path) -> Vec<String> {
    prune_disk_cache_with_limits(dir, MAX_DISK_CACHE_FILES, MAX_DISK_CACHE_TOTAL_BYTES)
}

pub(super) fn prune_disk_cache_with_limits(
    dir: &Path,
    max_files: usize,
    max_bytes: u64,
) -> Vec<String> {
    let Some(_guard) = PruneGuard::try_acquire() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut total_bytes = 0u64;
    let mut files: Vec<(SystemTime, u64, PathBuf)> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("tmp"))
            {
                return None;
            }
            let meta = e.metadata().ok()?;
            if !meta.is_file() {
                return None;
            }
            let len = meta.len();
            total_bytes = total_bytes.saturating_add(len);
            let stamp = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            Some((stamp, len, path))
        })
        .collect();
    if files.len() <= max_files && total_bytes <= max_bytes {
        return Vec::new();
    }
    files.sort_unstable_by_key(|(t, _, _)| *t);
    let mut remaining = files.len();
    let mut removed = Vec::new();
    for (_, len, path) in files {
        if remaining <= max_files && total_bytes <= max_bytes {
            break;
        }
        let gone = match fs::remove_file(&path) {
            Ok(()) => true,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(_) => false,
        };
        if gone {
            remaining = remaining.saturating_sub(1);
            total_bytes = total_bytes.saturating_sub(len);
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                removed.push(stem.to_owned());
            }
        }
    }
    removed
}

pub(super) fn store_cached(
    dir: &Path,
    stem: &str,
    data: &[u8],
    serial: u64,
) -> Option<(PathBuf, usize, Vec<String>)> {
    if data.is_empty() || data.len() as u64 > MAX_DISK_CACHE_FILE_BYTES {
        return None;
    }
    let extension = detect_extension(data)?;
    fs::create_dir_all(dir).ok()?;
    let target = dir.join(format!("{stem}.{extension}"));
    let tmp = dir.join(format!("{stem}-{}-{serial:016x}.tmp", std::process::id()));
    let mut file = OpenOptions::new().create_new(true).write(true).open(&tmp).ok()?;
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
    let pruned = if serial.is_multiple_of(32) {
        prune_disk_cache(dir)
    } else {
        Vec::new()
    };
    Some((target, data.len(), pruned))
}

pub(super) fn store(dir: &Path, data: &[u8], serial: u64) -> Option<State> {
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
