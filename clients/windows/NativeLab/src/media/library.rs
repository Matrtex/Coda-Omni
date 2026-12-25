// 在有界后台队列中分页恢复 SQLite 曲库、增量核对文件并导入新目录。

use super::profile::Session;
use super::Track;
use coda_library::{coda_library_free, coda_library_v1};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::{json, Value};
use std::ffi::{CStr, CString};
use std::fs;
use std::os::windows::fs::MetadataExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::{Arc, Weak};
use std::thread;

const BATCH_SIZE: usize = 256;
const REPARSE_POINT: u32 = 0x400;
type Tx = SyncSender<Event>;

pub(super) struct Scan {
    pub requests: SyncSender<Request>,
    pub result: Receiver<Event>,
    _active: Arc<()>,
}

pub(super) enum Request {
    Resume(Option<PathBuf>),
    Migrate(PathBuf),
    Import(Vec<PathBuf>),
}

pub(super) enum Event {
    Session(
        Option<Box<Session>>,
        Vec<super::legacy_likes::RecoverableLike>,
    ),
    Rows(Vec<(String, Track)>),
    Recheck(Vec<String>),
    Cached,
    UpgradeFailed(&'static str),
    MigrationRejected(&'static str),
    Done,
    Failed,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    id: String,
    local_path: PathBuf,
    title: String,
    artist_text: String,
    album_name: String,
    duration_ms: u64,
}

#[derive(Deserialize)]
struct Batch {
    tracks: Vec<Row>,
    cursor: Option<i64>,
    unchanged: usize,
}

impl Scan {
    pub fn start(dir: Option<PathBuf>) -> Option<Self> {
        let (requests, jobs) = sync_channel(1);
        let (tx, result) = sync_channel(4);
        let active = Arc::new(());
        let running = Arc::downgrade(&active);
        thread::Builder::new()
            .name("coda-lab-index".into())
            .spawn(move || {
                let db = dir
                    .as_ref()
                    .map_or_else(|| PathBuf::from(":memory:"), |p| p.join("library.sqlite3"));
                for request in jobs {
                    let work = match request {
                        Request::Import(paths) => scan(paths, &db, &tx, &running),
                        other => {
                            let Some(root) = dir.as_deref() else {
                                break;
                            };
                            let legacy = match &other {
                                Request::Resume(source) => source.clone(),
                                _ => None,
                            };
                            if let Some(source) = legacy.as_deref() {
                                if let Err(reason) = super::legacy::upgrade(root, source) {
                                    if tx.send(Event::UpgradeFailed(reason)).is_err() {
                                        break;
                                    }
                                    continue;
                                }
                            }
                            if let Request::Migrate(source) = other {
                                if let Err(reason) = super::legacy::migrate(root, &source) {
                                    if tx.send(Event::MigrationRejected(reason)).is_err() {
                                        break;
                                    }
                                    continue;
                                }
                            }
                            resume(root, &db, legacy.as_deref(), &tx, &running)
                        }
                    };
                    let event = if work.is_ok() {
                        Event::Done
                    } else {
                        Event::Failed
                    };
                    if tx.send(event).is_err() {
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

pub(super) fn regular(path: &Path) -> Option<fs::Metadata> {
    let metadata = path.symlink_metadata().ok()?;
    (metadata.file_attributes() & REPARSE_POINT == 0).then_some(metadata)
}

pub(super) fn local(path: &Path) -> bool {
    path.is_absolute()
        && matches!(path.components().next(), Some(Component::Prefix(prefix))
            if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
}

pub(super) fn audio(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "mp3" | "flac" | "m4a" | "wav" | "aac" | "ogg" | "wma"
            )
        })
}

fn scan(paths: Vec<PathBuf>, db: &Path, tx: &Tx, running: &Weak<()>) -> Result<(), ()> {
    let mut folders = Vec::new();
    let mut files = Vec::with_capacity(BATCH_SIZE);
    let mut limit = 1;
    let mut visit = |path: PathBuf, dirs: &mut Vec<PathBuf>| {
        if running.strong_count() == 0 {
            return Err(());
        }
        if let Some(meta) = regular(&path) {
            if meta.is_dir() {
                dirs.push(path);
            } else if meta.is_file() && audio(&path) && path.to_str().is_some() {
                files.push(path);
            }
        }
        if files.len() == limit {
            // 首曲先上屏，后续批量复用同一数据库的指纹与搜索索引。
            import_batch(&files, db, tx)?;
            files.clear();
            limit = BATCH_SIZE;
        }
        Ok(())
    };
    for path in paths {
        let Ok(path) = std::path::absolute(path) else {
            continue;
        };
        if local(&path) {
            visit(path, &mut folders)?;
        }
    }
    while let Some(dir) = folders.pop() {
        if running.strong_count() == 0 {
            return Err(());
        }
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                visit(entry.path(), &mut folders)?;
            }
        }
    }
    if !files.is_empty() {
        import_batch(&files, db, tx)?;
    }
    Ok(())
}

fn import_batch(files: &[PathBuf], db: &Path, tx: &Tx) -> Result<(), ()> {
    let inputs = files
        .iter()
        .map(|path| json!({"path":path}))
        .collect::<Vec<_>>();
    let (_, unchanged) = execute(json!({"db":db,"op":"import","files":inputs}), tx)?;
    if unchanged > 0 {
        let paths = files
            .iter()
            .map(|p| p.to_string_lossy().replace('/', "\\").to_uppercase())
            .collect();
        tx.send(Event::Recheck(paths)).map_err(|_| ())?;
    }
    Ok(())
}

pub(super) fn initialize(db: &Path) -> Result<(), ()> {
    let (tx, _rx) = sync_channel(1);
    execute(json!({"db":db,"op":"page","limit":1}), &tx).map(|_| ())
}

fn resume(
    root: &Path,
    db: &Path,
    legacy: Option<&Path>,
    tx: &Tx,
    running: &Weak<()>,
) -> Result<(), ()> {
    super::legacy::finish_pending(root).map_err(|_| ())?;
    let session = Session::read(root);
    let recoverable = match (session.as_deref(), legacy) {
        (Some(saved), Some(source)) => {
            super::legacy_likes::scan(root, source, &saved.restored_like_sources)
        }
        _ => Vec::new(),
    };
    tx.send(Event::Session(session, recoverable))
        .map_err(|_| ())?;
    cached(db, tx, running)?;
    tx.send(Event::Cached).map_err(|_| ())?;
    pages(db, "refresh", tx, running)
}

fn cached(db: &Path, tx: &Tx, running: &Weak<()>) -> Result<(), ()> {
    if !db.try_exists().map_err(|_| ())? {
        return Ok(());
    }
    let mut batch = Vec::with_capacity(BATCH_SIZE);
    ordered(db, false, |row| {
        if running.strong_count() == 0 {
            return Err(());
        }
        batch.push(row);
        if batch.len() == BATCH_SIZE {
            tx.send(Event::Rows(std::mem::replace(
                &mut batch,
                Vec::with_capacity(BATCH_SIZE),
            )))
            .map_err(|_| ())?;
        }
        Ok(())
    })?;
    if !batch.is_empty() {
        tx.send(Event::Rows(batch)).map_err(|_| ())?;
    }
    Ok(())
}

// 核心 page 是按最近入库倒序的首页查询。资料库视图应始终按入库序号正向分页，
// 在一个只读事务中逐批回传，不能仅倒转各批或等读完整库后再整体翻转。
pub(super) fn ordered(
    db: &Path,
    legacy: bool,
    mut accept: impl FnMut((String, Track)) -> Result<(), ()>,
) -> Result<(), ()> {
    let mut flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let name = if legacy {
        // 旧库强制不可变，避免 SQLite 在用户选中的目录创建日志或共享内存文件。
        flags |= OpenFlags::SQLITE_OPEN_URI;
        let raw = db
            .to_str()
            .ok_or(())?
            .trim_start_matches(r"\\?\")
            .replace('\\', "/")
            .replace('%', "%25")
            .replace('#', "%23")
            .replace('?', "%3F");
        PathBuf::from(format!("file:///{raw}?immutable=1"))
    } else {
        db.to_path_buf()
    };
    let db = Connection::open_with_flags(name, flags).map_err(|_| ())?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .map_err(|_| ())?;
    let version = db
        .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
        .map_err(|_| ())?;
    if version != 1 {
        return Err(());
    }
    let mut query = db
        .prepare("SELECT id, path, title, artist, album, duration_ms FROM tracks ORDER BY seq ASC")
        .map_err(|_| ())?;
    let rows = query
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                Track {
                    path: PathBuf::from(r.get::<_, String>(1)?),
                    title: r.get(2)?,
                    artist: r.get(3)?,
                    album: r.get(4)?,
                    duration: r.get::<_, i64>(5)?.max(0) as f64 / 1000.,
                },
            ))
        })
        .map_err(|_| ())?;
    for row in rows {
        let (id, track) = row.map_err(|_| ())?;
        if !id.is_empty() && local(&track.path) && audio(&track.path) {
            accept((id, track))?;
        }
    }
    Ok(())
}

fn pages(db: &Path, op: &str, tx: &Tx, running: &Weak<()>) -> Result<(), ()> {
    let mut cursor = None;
    while running.strong_count() > 0 {
        let (next, _) = execute(json!({"db":db, "op":op, "cursor":cursor}), tx)?;
        if next.is_none() {
            break;
        }
        if next >= cursor && cursor.is_some() {
            return Err(());
        }
        cursor = next;
    }
    Ok(())
}

fn execute(request: Value, tx: &Tx) -> Result<(Option<i64>, usize), ()> {
    let bytes = CString::new(request.to_string()).map_err(|_| ())?;
    // 仅经曲库公开接口访问，保持 C 字符串至反序列化结束并释放一次。
    let ptr = unsafe { coda_library_v1(bytes.as_ptr()) };
    if ptr.is_null() {
        return Err(());
    }
    let data = serde_json::from_slice::<Batch>(unsafe { CStr::from_ptr(ptr) }.to_bytes());
    unsafe { coda_library_free(ptr) };
    let batch = data.map_err(|_| ())?;
    let records: Vec<_> = batch
        .tracks
        .into_iter()
        .filter(|row| local(&row.local_path) && audio(&row.local_path) && !row.id.is_empty())
        .map(|row| {
            (
                row.id,
                Track {
                    path: row.local_path,
                    title: row.title,
                    artist: row.artist_text,
                    album: row.album_name,
                    duration: row.duration_ms as f64 / 1000.,
                },
            )
        })
        .collect();
    if !records.is_empty() {
        tx.send(Event::Rows(records)).map_err(|_| ())?;
    }
    Ok((batch.cursor, batch.unchanged))
}
