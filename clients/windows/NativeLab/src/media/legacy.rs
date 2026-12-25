// 仅读取用户明确选择的旧版资料目录，按本地路径合并曲库和收藏，不接触授权或插件数据。

use super::{
    library::{audio, local, ordered, regular, Request},
    profile::Session,
    queue::playlist_name,
    Media, PlayMode, Track,
};
use rusqlite::{params, Connection, OpenFlags, TransactionBehavior};
use serde::{de::DeserializeOwned, Deserialize};
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    io::{BufRead, BufReader},
    path::{Component, Path, PathBuf},
};

type Result<T> = std::result::Result<T, &'static str>;
const READ: &str = "旧版资料无法完整读取，请检查所选目录和文件格式";
const DEST: &str = "迁移未完成，请检查实验版资料目录和剩余空间";
const NOT_EMPTY: &str = "仅支持将旧版资料迁入空白实验曲库，现有资料已保留";
const LIMIT: u64 = 64 * 1024 * 1024;
const MAX_TRACKS: usize = 250_000;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Song {
    id: String,
    source_id: String,
    title: String,
    artist_text: String,
    album_name: String,
    local_path: Option<PathBuf>,
    duration_ms: u64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Manifest {
    #[serde(alias = "path")]
    path: PathBuf,
    #[serde(alias = "id")]
    id: Option<String>,
}

#[derive(Deserialize)]
struct Likes {
    #[serde(rename = "Songs", alias = "songs")]
    songs: Vec<Song>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct List {
    name: String,
    is_cloud: bool,
    source_id: String,
    songs: Vec<Song>,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Record {
    song: Song,
    played_at: u64,
    listened_ms: u64,
    completed: bool,
}

// 只反序列化音量与循环模式，直接跳过不属于本机媒体设置的其余字段。
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Settings {
    volume: Option<f32>,
    loop_mode: String,
}

impl Media {
    pub fn migrate_legacy(&mut self, dir: PathBuf) {
        if self.importing || self.migrating || self.restoring {
            self.status = "正在处理曲库，请稍后再迁移".into();
            return;
        }
        if !self.tracks.is_empty()
            || !self.favorites.is_empty()
            || !self.playlists.is_empty()
            || !self.history.is_empty()
            || !self.queue.is_empty()
            || self.unsaved
            || self.manual_queue
            || self.volume() != 0.85
            || self.mode != PlayMode::RepeatAll
        {
            self.status = NOT_EMPTY.into();
            return;
        }
        if self.block_save || self.profile.is_none() {
            self.status = DEST.into();
            return;
        }
        if !self
            .scan
            .as_ref()
            .is_some_and(|s| s.requests.try_send(Request::Migrate(dir)).is_ok())
        {
            self.status = DEST.into();
            return;
        }
        self.migrating = true;
        self.restoring = true;
        self.importing = true;
        self.status = "正在读取旧版本地资料…".into();
    }
}

fn reader(root: &Path, name: &str) -> Result<Option<BufReader<File>>> {
    let file = root.join(name);
    if !file.try_exists().map_err(|_| READ)? {
        return Ok(None);
    }
    if !regular(&file).is_some_and(|m| m.is_file() && m.len() <= LIMIT) {
        return Err(READ);
    }
    Ok(Some(BufReader::new(File::open(file).map_err(|_| READ)?)))
}

fn read<T: DeserializeOwned>(root: &Path, name: &str) -> Result<Option<T>> {
    reader(root, name)?
        .map(|f| serde_json::from_reader(f).map_err(|_| READ))
        .transpose()
}

#[derive(Default)]
struct Catalog {
    items: Vec<(String, String, Track)>,
    paths: HashMap<String, String>,
    ids: HashSet<String>,
}

fn valid_path(path: &Path) -> bool {
    if !local(path) || !audio(path) || path.components().any(|c| matches!(c, Component::ParentDir))
    {
        return false;
    }
    let Some(value) = path.to_str() else {
        return false;
    };
    let path = value.trim_start_matches(r"\\?\");
    path.len() > 3 && !path[2..].contains([':', '\0'])
}

impl Catalog {
    fn add(&mut self, id: String, mut track: Track) -> Option<String> {
        if !valid_path(&track.path) {
            return None;
        }
        let key = track.path.to_str()?.replace('/', "\\").to_uppercase();
        if let Some(found) = self.paths.get(&key) {
            return Some(found.clone());
        }
        let mut id = id;
        if !id.starts_with("win-")
            || id.len() > 128
            || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || self.ids.contains(&id)
        {
            let mut n = self.items.len();
            loop {
                id = format!("win-import-{n}");
                if !self.ids.contains(&id) {
                    break;
                }
                n += 1;
            }
        }
        if track.title.trim().is_empty() {
            track.title = track.path.file_stem()?.to_str()?.to_owned();
        }
        self.ids.insert(id.clone());
        self.paths.insert(key.clone(), id.clone());
        self.items.push((id.clone(), key, track));
        Some(id)
    }

    fn song(&mut self, s: Song) -> Option<String> {
        if !s.source_id.is_empty() && !s.source_id.eq_ignore_ascii_case("local") {
            return None;
        }
        let Some(path) = s.local_path else {
            return self.ids.contains(&s.id).then_some(s.id);
        };
        self.add(
            s.id,
            Track {
                path,
                title: s.title,
                artist: s.artist_text,
                album: s.album_name,
                duration: s.duration_ms as f64 / 1000.,
            },
        )
    }

    fn load(&mut self, root: &Path) -> Result<Session> {
        let db = root.join("library.sqlite3");
        if db.try_exists().map_err(|_| READ)? {
            if !regular(&db).is_some_and(|m| m.is_file()) {
                return Err(READ);
            }
            let indexed = ordered(&db, true, |(id, t)| {
                if self.items.len() >= MAX_TRACKS {
                    return Err(());
                }
                self.add(id, t);
                Ok(())
            });
            if indexed.is_err() {
                if !root.join("library.paths.jsonl").is_file() {
                    return Err(READ);
                }
                *self = Self::default();
            }
        }
        for file in ["library.paths.jsonl", "library.pending.jsonl"] {
            if let Some(r) = reader(root, file)? {
                for line in r.lines() {
                    let raw = line.map_err(|_| READ)?;
                    let Ok(entry) =
                        serde_json::from_str::<Manifest>(raw.trim_start_matches('\u{feff}'))
                    else {
                        continue;
                    };
                    if self.items.len() >= MAX_TRACKS {
                        return Err(READ);
                    }
                    self.song(Song {
                        id: entry.id.unwrap_or_default(),
                        local_path: Some(entry.path),
                        ..Default::default()
                    });
                }
            }
        }
        let liked = if let Some(l) = read::<Likes>(root, "liked-local.json")? {
            l.songs
        } else {
            read::<Vec<Song>>(root, "liked.json")?.unwrap_or_default()
        };
        let mut session = Session {
            favorites: liked.into_iter().filter_map(|s| self.song(s)).collect(),
            ..Default::default()
        };
        for list in read::<Vec<List>>(root, "playlists.json")?.unwrap_or_default() {
            if list.is_cloud
                || !(list.source_id.is_empty() || list.source_id.eq_ignore_ascii_case("local"))
            {
                continue;
            }
            if let Some(name) = playlist_name(&list.name) {
                let tracks = list
                    .songs
                    .into_iter()
                    .filter_map(|s| self.song(s))
                    .collect();
                session.playlists.push((name, tracks));
            }
        }
        for r in read::<Vec<Record>>(root, "history.json")?
            .unwrap_or_default()
            .into_iter()
            .take(1000)
        {
            if let Some(key) = self.song(r.song) {
                session.history.push(key.clone());
                session
                    .records
                    .push((key, r.played_at, r.listened_ms, r.completed));
            }
        }
        let settings = read::<Settings>(root, "settings.json")?.unwrap_or_default();
        session.volume = settings
            .volume
            .filter(|v| v.is_finite())
            .map(|v| v.clamp(0., 1.));
        session.mode = match settings.loop_mode.as_str() {
            "one" => PlayMode::RepeatOne,
            "shuffle" => PlayMode::Shuffle,
            "none" => PlayMode::Sequence,
            _ => PlayMode::RepeatAll,
        };
        if self.items.is_empty() || self.items.len() > MAX_TRACKS {
            return Err("所选目录没有可迁移的本机曲目");
        }
        Ok(session)
    }
}

pub(super) fn migrate(root: &Path, source: &Path) -> Result<()> {
    if !local(source)
        || !regular(source).is_some_and(|m| m.is_dir())
        || source.canonicalize().map_err(|_| READ)? == root.canonicalize().map_err(|_| DEST)?
    {
        return Err(READ);
    }
    if !Session::read(root).is_some_and(|s| s.blank()) {
        return Err(NOT_EMPTY);
    }
    let mut catalog = Catalog::default();
    let saved = catalog.load(source)?;
    let raw = serde_json::to_vec(&saved).map_err(|_| DEST)?;
    if raw.len() > 32 * 1024 * 1024 {
        return Err(DEST);
    }
    let mut db = Connection::open_with_flags(
        root.join("library.sqlite3"),
        OpenFlags::SQLITE_OPEN_READ_WRITE,
    )
    .map_err(|_| DEST)?;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| DEST)?;
    if tx
        .query_row("SELECT EXISTS(SELECT 1 FROM tracks)", [], |r| {
            r.get::<_, bool>(0)
        })
        .map_err(|_| DEST)?
    {
        return Err(NOT_EMPTY);
    }
    {
        // 先保留离线条目及 ID。负指纹让公共 refresh 首次只更新实际可访问的曲目。
        let mut insert=tx.prepare("INSERT INTO tracks(id,path_key,path,bytes,modified,lyrics,title,artist,album,duration_ms,search_text)
            VALUES(?1,?2,?3,-1,0,NULL,?4,?5,?6,?7,?8)").map_err(|_|DEST)?;
        for (id, key, t) in catalog.items {
            let search = format!("{}\n{}\n{}", t.title, t.artist, t.album).to_lowercase();
            insert
                .execute(params![
                    id,
                    key,
                    t.path.to_str().ok_or(READ)?,
                    t.title,
                    t.artist,
                    t.album,
                    (t.duration * 1000.).round() as i64,
                    search
                ])
                .map_err(|_| DEST)?;
        }
    }
    // 将收藏与历史快照同曲库一次提交。进程若在配置文件原子替换前退出，下次仍能继续恢复。
    tx.execute_batch("CREATE TABLE IF NOT EXISTS native_pending_session (id INTEGER PRIMARY KEY,payload BLOB NOT NULL)").map_err(|_|DEST)?;
    tx.execute("INSERT INTO native_pending_session VALUES(1,?1)", [raw])
        .map_err(|_| DEST)?;
    tx.commit().map_err(|_| DEST)
}

pub(super) fn finish_pending(root: &Path) -> Result<()> {
    let file = root.join("library.sqlite3");
    if !file.try_exists().map_err(|_| DEST)? {
        return Ok(());
    }
    let db =
        Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|_| DEST)?;
    if !db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='native_pending_session')",
            [],
            |r| r.get::<_, bool>(0),
        )
        .map_err(|_| DEST)?
    {
        return Ok(());
    }
    let raw = db
        .query_row(
            "SELECT payload FROM native_pending_session WHERE id=1",
            [],
            |r| r.get::<_, Vec<u8>>(0),
        )
        .map_err(|_| DEST)?;
    let state: Session = serde_json::from_slice(&raw).map_err(|_| DEST)?;
    state.write(root).map_err(|_| DEST)?;
    db.execute_batch("DROP TABLE native_pending_session")
        .map_err(|_| DEST)?;
    Ok(())
}
