// 将文件枚举、内存 SQLite 元数据解析和同名 LRC 读取限制在后台线程。

use super::Track;
use coda_library::{coda_library_free, coda_library_v1};
use serde_json::{json, Value};
use std::ffi::{CStr, CString};
use std::fs;
use std::io::Read;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Weak};
use std::thread;

const BATCH_SIZE: usize = 64;
const MAX_LRC: u64 = 1024 * 1024;
const REPARSE_POINT: u32 = 0x400;

pub(super) struct Scan {
    pub requests: SyncSender<Vec<PathBuf>>,
    pub result: Receiver<Option<Vec<Track>>>,
    _active: Arc<()>,
}

impl Scan {
    pub fn start() -> Option<Self> {
        // 限制预读队列，接收端退出后停止遍历，避免应用关闭时阻塞界面。
        let (requests, jobs) = sync_channel(1);
        let (tx, result) = sync_channel(4);
        let active = Arc::new(());
        let running = Arc::downgrade(&active);
        thread::Builder::new()
            .name("coda-lab-index".into())
            .spawn(move || {
                for paths in jobs {
                    scan(paths, &tx, &running);
                    if tx.send(None).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            requests,
            result,
            _active: active,
        })
    }
}

fn regular(path: &Path) -> Option<fs::Metadata> {
    let metadata = path.symlink_metadata().ok()?;
    (metadata.file_attributes() & REPARSE_POINT == 0).then_some(metadata)
}

fn local(path: &Path) -> bool {
    path.is_absolute()
        && matches!(path.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
}

fn audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "mp3" | "flac" | "m4a" | "wav" | "aac" | "ogg"
            )
        })
}

fn scan(paths: Vec<PathBuf>, tx: &SyncSender<Option<Vec<Track>>>, running: &Weak<()>) {
    let mut folders = Vec::new();
    let mut files = Vec::with_capacity(BATCH_SIZE);
    let mut limit = 1;
    let mut visit = |path: PathBuf, dirs: &mut Vec<PathBuf>| {
        if running.strong_count() == 0 {
            return false;
        }
        if let Some(meta) = regular(&path) {
            if meta.is_dir() {
                dirs.push(path);
            } else if meta.is_file() && audio(&path) && path.to_str().is_some() {
                files.push(path);
            }
        }
        if files.len() == limit {
            // 首曲先上屏，后续按批次摊销原生接口与 SQLite 建表开销。
            let tracks = import_batch(&files);
            files.clear();
            limit = BATCH_SIZE;
            return tx.send(Some(tracks)).is_ok();
        }
        true
    };
    for path in paths {
        let Ok(path) = std::path::absolute(path) else {
            continue;
        };
        if local(&path) && !visit(path, &mut folders) {
            return;
        }
    }
    while let Some(dir) = folders.pop() {
        if running.strong_count() == 0 {
            return;
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if !visit(entry.path(), &mut folders) {
                    return;
                }
            }
        }
    }
    if !files.is_empty() {
        let _ = tx.send(Some(import_batch(&files)));
    }
}

fn import_batch(files: &[PathBuf]) -> Vec<Track> {
    // 复用曲库现有的公开接口。每批独立内存库，永不打开正式客户端的数据库。
    let files = files
        .iter()
        .map(|path| json!({"path":path}))
        .collect::<Vec<_>>();
    let request = json!({"db":":memory:", "op":"import", "files":files});
    let Ok(bytes) = CString::new(request.to_string()) else {
        return Vec::new();
    };
    // 请求在调用期间存活，返回值按曲库约定在反序列化后释放一次。
    let ptr = unsafe { coda_library_v1(bytes.as_ptr()) };
    if ptr.is_null() {
        return Vec::new();
    }
    let data = serde_json::from_slice::<Value>(unsafe { CStr::from_ptr(ptr) }.to_bytes());
    unsafe { coda_library_free(ptr) };
    let Ok(batch) = data else {
        return Vec::new();
    };
    batch["tracks"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|row| {
            Some(Track {
                path: PathBuf::from(row["localPath"].as_str()?),
                title: row["title"].as_str()?.to_owned(),
                artist: row["artistText"].as_str()?.to_owned(),
                album: row["albumName"].as_str()?.to_owned(),
                duration: row["durationMs"].as_u64()? as f64 / 1000.0,
            })
        })
        .collect()
}

type Timeline = (Vec<(f64, String)>, Vec<f64>);

pub(super) struct LyricsTask {
    pub requests: SyncSender<PathBuf>,
    pub result: Receiver<Timeline>,
}

impl LyricsTask {
    pub fn start() -> Option<Self> {
        let (requests, jobs) = sync_channel::<PathBuf>(1);
        let (tx, result) = sync_channel(1);
        thread::Builder::new()
            .name("coda-lab-lyrics".into())
            .spawn(move || {
                for path in jobs {
                    if tx.send(read_lrc(&path).unwrap_or_default()).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { requests, result })
    }
}

fn read_lrc(path: &Path) -> Option<Timeline> {
    let meta = regular(path)?;
    if !meta.is_file() || meta.len() > MAX_LRC {
        return None;
    }
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_LRC + 1)
        .read_to_string(&mut text)
        .ok()?;
    if text.len() as u64 > MAX_LRC {
        return None;
    }
    // 多标签行会按时间戳展开，限制极端文件的文本放大倍数。
    Some(
        coda_native::lyrics::parse_lrc(text.trim_start_matches('\u{feff}'))
            .into_iter()
            .take(8192)
            .map(|line| {
                (
                    (
                        line.start_ms as f64 / 1000.0,
                        line.text.chars().take(512).collect(),
                    ),
                    line.end_ms as f64 / 1000.0,
                )
            })
            .unzip(),
    )
}
