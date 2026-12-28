// 从旧版目录恢复收藏、歌单和历史，不读取插件数据或播放地址。

use super::{
    library::{audio, local, ordered, regular, Request},
    profile::{Session, StoredStream},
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
const DEST: &str = "迁移未完成，请检查新资料目录和剩余空间";
const NOT_EMPTY: &str = "仅支持将旧版资料迁入空白曲库，现有资料已保留";
const LIMIT: u64 = 64 * 1024 * 1024;
pub(super) const MAX_TRACKS: usize = 250_000;

fn opt_string<'de, D>(d: D) -> std::result::Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<String>::deserialize(d)?.unwrap_or_default())
}

fn opt_i64<'de, D>(d: D) -> std::result::Result<i64, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Ok(Option::<i64>::deserialize(d)?.unwrap_or_default())
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Song {
    #[serde(deserialize_with = "opt_string")]
    pub(super) id: String,
    #[serde(deserialize_with = "opt_string")]
    pub(super) source_id: String,
    #[serde(deserialize_with = "opt_string")]
    pub(super) title: String,
    #[serde(deserialize_with = "opt_string")]
    pub(super) artist_text: String,
    #[serde(deserialize_with = "opt_string")]
    pub(super) album_name: String,
    pub(super) local_path: Option<PathBuf>,
    #[serde(deserialize_with = "opt_i64")]
    pub(super) duration_ms: i64,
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
    #[serde(default, rename = "RestoredSources", alias = "restoredSources")]
    restored_sources: Option<Vec<String>>,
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

pub(super) fn reader(root: &Path, name: &str) -> Result<Option<BufReader<File>>> {
    let file = root.join(name);
    if !file.try_exists().map_err(|_| READ)? {
        return Ok(None);
    }
    if !regular(&file).is_some_and(|m| m.is_file() && m.len() <= LIMIT) {
        return Err(READ);
    }
    let mut r = BufReader::new(File::open(file).map_err(|_| READ)?);
    if r.fill_buf()
        .map_err(|_| READ)?
        .starts_with(&[0xef, 0xbb, 0xbf])
    {
        r.consume(3);
    }
    Ok(Some(r))
}

fn read<T: DeserializeOwned>(root: &Path, name: &str) -> Result<Option<T>> {
    reader(root, name)?
        .map(|f| serde_json::from_reader(f).map_err(|_| READ))
        .transpose()
}

pub(super) fn read_restored_sources(root: &Path) -> Result<Vec<String>> {
    Ok(read::<Likes>(root, "liked-local.json")?
        .and_then(|l| l.restored_sources)
        .map(super::legacy_likes::normalize_sources)
        .unwrap_or_default())
}

#[derive(Default)]
struct Catalog {
    items: Vec<(String, String, Track)>,
    paths: HashMap<String, String>,
    ids: HashSet<String>,
    online: bool,
    streams: HashMap<(String, String), StoredStream>,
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
            if !self.online
                || s.local_path
                    .as_ref()
                    .is_some_and(|p| !p.as_os_str().is_empty())
            {
                return None;
            }
            let next = self.streams.len();
            if next >= MAX_TRACKS || !StoredStream::identity(&s.source_id, &s.id) {
                return None;
            }
            let entry = self
                .streams
                .entry((s.source_id.clone(), s.id.clone()))
                .or_insert_with(|| StoredStream {
                    tag: format!("remote-{next}"),
                    source: s.source_id,
                    id: s.id,
                    title: StoredStream::text(&s.title),
                    artist: StoredStream::text(&s.artist_text),
                    album: StoredStream::text(&s.album_name),
                    duration: s.duration_ms.max(0) as f64 / 1000.,
                    cover: String::new(),
                    kind: String::new(),
                    data: None,
                });
            return Some(entry.tag.clone());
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
                duration: s.duration_ms.max(0) as f64 / 1000.,
            },
        )
    }

    fn load(&mut self, root: &Path) -> Result<Session> {
        let db = root.join("library.sqlite3");
        if db.try_exists().map_err(|_| READ)? {
            if !regular(&db).is_some_and(|m| m.is_file()) {
                return Err(READ);
            }
            // 旧进程退出前拒绝写入竞争，WAL 只在隔离副本中恢复，不让 SQLite 触碰旧目录。
            let snapshot = super::legacy_snapshot::Snapshot::open(&db).map_err(|_| READ)?;
            let indexed = ordered(&snapshot.path, snapshot.immutable(), |(id, t)| {
                if self.items.len() >= MAX_TRACKS {
                    return Err(());
                }
                self.add(id, t);
                Ok(())
            });
            if indexed.is_err() {
                if !snapshot.immutable() || !root.join("library.paths.jsonl").is_file() {
                    return Err(READ);
                }
                *self = Self {
                    online: self.online,
                    ..Default::default()
                };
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
        let (liked, restored_like_sources) = if let Some(l) =
            read::<Likes>(root, "liked-local.json")?
        {
            let restored = if self.online {
                super::legacy_likes::normalize_sources(l.restored_sources.unwrap_or_default())
            } else {
                Vec::new()
            };
            (l.songs, restored)
        } else {
            // 早期混排文件无法区分用户主动收藏和旧账号的云端缓存。
            (
                read::<Vec<super::legacy_likes::MaybeSong>>(root, "liked.json")?
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|entry| match entry {
                        super::legacy_likes::MaybeSong::Song(s) => Some(s),
                        super::legacy_likes::MaybeSong::Ignore(_) => None,
                    })
                    .filter(|s| s.source_id.is_empty() || s.source_id.eq_ignore_ascii_case("local"))
                    .collect(),
                Vec::new(),
            )
        };
        let mut session = Session {
            favorites: liked.into_iter().filter_map(|s| self.song(s)).collect(),
            restored_like_sources,
            ..Default::default()
        };
        let mut names = HashSet::new();
        for list in read::<Vec<List>>(root, "playlists.json")?.unwrap_or_default() {
            if list.is_cloud
                || !(list.source_id.is_empty() || list.source_id.eq_ignore_ascii_case("local"))
            {
                continue;
            }
            if let Some(base) = playlist_name(&list.name) {
                let mut name = base.clone();
                let mut n = 1;
                while !names.insert(name.clone()) {
                    n += 1;
                    let suffix = format!(" ({n})");
                    name = base.chars().take(100 - suffix.len()).collect::<String>() + &suffix;
                }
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
        session.streams = self.streams.drain().map(|(_, s)| s).collect();
        if (self.items.is_empty() && !self.online) || self.items.len() > MAX_TRACKS {
            return Err("所选目录没有可迁移的本机曲目");
        }
        Ok(session)
    }
}

pub(super) fn upgrade(root: &Path, source: &Path) -> Result<()> {
    finish_pending(root)?;
    if root.join("session.json").try_exists().map_err(|_| DEST)? {
        return Ok(());
    }
    let files = [
        "library.sqlite3",
        "library.paths.jsonl",
        "library.pending.jsonl",
        "liked-local.json",
        "liked.json",
        "playlists.json",
        "history.json",
        "settings.json",
    ];
    if !files.iter().any(|name| source.join(name).is_file()) {
        return Ok(());
    }
    // 只在新目录建库。使用核心的分页入口创建同一套索引及 FTS 触发器。
    super::library::initialize(&root.join("library.sqlite3")).map_err(|_| DEST)?;
    transfer(root, source, true)
}

pub(super) fn migrate(root: &Path, source: &Path) -> Result<()> {
    transfer(root, source, false)
}

fn transfer(root: &Path, source: &Path, online: bool) -> Result<()> {
    if !local(source)
        || !regular(source).is_some_and(|m| m.is_dir())
        || source.canonicalize().map_err(|_| READ)? == root.canonicalize().map_err(|_| DEST)?
    {
        return Err(READ);
    }
    if !Session::read(root).is_some_and(|s| s.blank()) {
        return Err(NOT_EMPTY);
    }
    let mut catalog = Catalog {
        online,
        ..Default::default()
    };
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
