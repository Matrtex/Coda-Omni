// 使用 SQLite 事务按路径增量更新曲库，按游标恢复缓存并以 FTS5 检索连续子串。

use crate::metadata::{Fingerprint, Tags};
use crate::Input;
use rusqlite::{params, Connection, OptionalExtension, Result, Row};
use serde::Serialize;
use std::path::Path;
use std::time::Duration;

const PAGE_SIZE: i64 = 256;
const SEARCH_LIMIT: i64 = 200;
const COLUMNS: &str = "seq, id, path, lyrics, title, artist, album, duration_ms";
const SCHEMA: &str = "
    PRAGMA journal_mode=WAL;
    BEGIN IMMEDIATE;
    CREATE TABLE IF NOT EXISTS tracks (
        seq INTEGER PRIMARY KEY,
        id TEXT NOT NULL,
        path_key TEXT NOT NULL UNIQUE,
        path TEXT NOT NULL,
        bytes INTEGER NOT NULL,
        modified INTEGER NOT NULL,
        lyrics TEXT,
        title TEXT NOT NULL,
        artist TEXT NOT NULL,
        album TEXT NOT NULL,
        duration_ms INTEGER NOT NULL,
        search_text TEXT NOT NULL
    );
    CREATE VIRTUAL TABLE IF NOT EXISTS track_fts USING fts5(
        search_text, content='tracks', content_rowid='seq', tokenize='trigram'
    );
    CREATE TRIGGER IF NOT EXISTS tracks_insert AFTER INSERT ON tracks BEGIN
        INSERT INTO track_fts(rowid, search_text) VALUES(new.seq, new.search_text);
    END;
    CREATE TRIGGER IF NOT EXISTS tracks_update AFTER UPDATE OF search_text ON tracks
    WHEN old.search_text != new.search_text BEGIN
        INSERT INTO track_fts(track_fts, rowid, search_text) VALUES('delete', old.seq, old.search_text);
        INSERT INTO track_fts(rowid, search_text) VALUES(new.seq, new.search_text);
    END;
    PRAGMA user_version=1;
    COMMIT;";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Track {
    #[serde(skip)]
    seq: i64,
    id: String,
    local_path: String,
    local_lrc_path: Option<String>,
    title: String,
    artist_text: String,
    album_name: String,
    duration_ms: i64,
}

impl Track {
    fn read(row: &Row<'_>) -> Result<Self> {
        Ok(Self {
            seq: row.get(0)?,
            id: row.get(1)?,
            local_path: row.get(2)?,
            local_lrc_path: row.get(3)?,
            title: row.get(4)?,
            artist_text: row.get(5)?,
            album_name: row.get(6)?,
            duration_ms: row.get(7)?,
        })
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    tracks: Vec<Track>,
    new_items: Vec<usize>,
    cursor: Option<i64>,
    unchanged: usize,
    skipped: usize,
}

pub struct Library(Connection);

impl Library {
    pub fn open(path: &str) -> Result<Self> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_secs(3))?;
        match db.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))? {
            0 => db.execute_batch(SCHEMA)?,
            1 => {}
            _ => return Err(rusqlite::Error::InvalidQuery),
        }
        db.execute_batch("PRAGMA synchronous=NORMAL;")?;
        Ok(Self(db))
    }

    pub fn import(&mut self, files: Vec<Input>) -> Result<Batch> {
        let mut batch = Batch::default();
        let tx = self.0.transaction()?;
        {
            let mut lookup =
                tx.prepare("SELECT bytes, modified, lyrics FROM tracks WHERE path_key=?")?;
            let mut update_lyrics = tx.prepare(&format!(
                "UPDATE tracks SET lyrics=? WHERE path_key=? RETURNING {COLUMNS}"
            ))?;
            let mut upsert = tx.prepare(&format!(
                "INSERT INTO tracks (id, path_key, path, bytes, modified, lyrics, title, artist, album,
                                     duration_ms, search_text)
                 VALUES(coalesce(?, 'win-' || lower(hex(randomblob(16)))), ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                 ON CONFLICT(path_key) DO UPDATE SET
                    path=excluded.path, bytes=excluded.bytes, modified=excluded.modified, lyrics=excluded.lyrics,
                    title=excluded.title, artist=excluded.artist, album=excluded.album,
                    duration_ms=excluded.duration_ms, search_text=excluded.search_text
                 RETURNING {COLUMNS}"
            ))?;
            for input in files {
                let path = Path::new(&input.path);
                let Some(info) = Fingerprint::read(path) else {
                    // 移动硬盘可能只是暂时离线，保留上次可用的记录。
                    batch.skipped += 1;
                    continue;
                };
                let cached: Option<(i64, i64, Option<String>)> = lookup
                    .query_row([&info.key], |row| {
                        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                    })
                    .optional()?;
                let is_new = cached.is_none();
                if let Some((bytes, modified, lyrics)) = cached {
                    if bytes == info.bytes && modified == info.modified {
                        if lyrics.is_some() == info.lyrics.is_some() {
                            batch.unchanged += 1;
                        } else {
                            batch.tracks.push(
                                update_lyrics
                                    .query_row(params![info.lyrics, info.key], Track::read)?,
                            );
                        }
                        continue;
                    }
                }

                let Some(tags) = Tags::read(path) else {
                    batch.skipped += 1;
                    continue;
                };
                let track = upsert.query_row(
                    params![
                        input.id.filter(|id| !id.is_empty()),
                        info.key,
                        input.path,
                        info.bytes,
                        info.modified,
                        info.lyrics,
                        tags.title,
                        tags.artist,
                        tags.album,
                        tags.duration_ms,
                        tags.search_text(),
                    ],
                    Track::read,
                )?;
                if is_new {
                    batch.new_items.push(batch.tracks.len());
                }
                batch.tracks.push(track);
            }
        }
        tx.commit()?;
        Ok(batch)
    }

    pub fn page(&self, cursor: Option<i64>) -> Result<Batch> {
        let mut statement = self.0.prepare(&format!(
            "SELECT {COLUMNS} FROM tracks WHERE seq < ? ORDER BY seq DESC LIMIT ?"
        ))?;
        let tracks = statement
            .query_map([cursor.unwrap_or(i64::MAX), PAGE_SIZE], Track::read)?
            .collect::<Result<Vec<_>>>()?;
        let cursor = if tracks.len() == PAGE_SIZE as usize {
            tracks.last().map(|track| track.seq)
        } else {
            None
        };
        Ok(Batch {
            tracks,
            cursor,
            ..Default::default()
        })
    }

    pub fn refresh(&mut self, cursor: Option<i64>) -> Result<Batch> {
        let (files, next) = {
            let mut statement = self
                .0
                .prepare("SELECT seq, path FROM tracks WHERE seq < ? ORDER BY seq DESC LIMIT ?")?;
            let mut rows = statement.query([cursor.unwrap_or(i64::MAX), PAGE_SIZE])?;
            let mut files = Vec::new();
            let mut next = None;
            while let Some(row) = rows.next()? {
                next = Some(row.get(0)?);
                files.push(Input {
                    path: row.get(1)?,
                    id: None,
                });
            }
            if files.len() < PAGE_SIZE as usize {
                next = None;
            }
            (files, next)
        };
        let mut batch = self.import(files)?;
        batch.cursor = next;
        Ok(batch)
    }

    pub fn search(&self, query: &str) -> Result<Batch> {
        let query = query.trim().to_lowercase();
        if query.is_empty() || query.contains('\0') {
            return Ok(Batch::default());
        }
        // 三元组无法匹配一至两个字符的词。短词使用字面子串，长词转义为单个 FTS 短语。
        let (predicate, needle) = if query.chars().take(3).count() < 3 {
            ("instr(search_text, ?1) > 0", query)
        } else {
            (
                "seq IN (SELECT rowid FROM track_fts WHERE track_fts MATCH ?1 ORDER BY rowid DESC LIMIT ?2)",
                format!("\"{}\"", query.replace('"', "\"\"")),
            )
        };
        let mut statement = self.0.prepare(&format!(
            "SELECT {COLUMNS} FROM tracks WHERE {predicate} ORDER BY seq DESC LIMIT ?2"
        ))?;
        let tracks = statement
            .query_map(params![needle, SEARCH_LIMIT], Track::read)?
            .collect::<Result<Vec<_>>>()?;
        Ok(Batch {
            tracks,
            ..Default::default()
        })
    }
}
