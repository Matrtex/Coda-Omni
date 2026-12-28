// 全端统一版本化歌单 JSON（v1）数据结构、严格版本与旧格式解码、冲突合并与编码引擎。

use super::{
    playlist_cover::{
        validate_cover_struct, validate_cover_value, PlaylistCoverImage,
        PLAYLIST_COVER_TOTAL_MAX_BYTES,
    },
    playlist_sanitize::{
        check_raw_limits, clean_text, quote_large_integer_id_fields, sanitize_data_map,
        sanitize_portable_cover_url,
    },
    queue::playlist_name,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashSet;

pub const PLAYLIST_EXCHANGE_SCHEMA: &str = "coda-omni.playlist-exchange";
pub const PLAYLIST_EXCHANGE_VERSION: u64 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeArtist {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeAlbum {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangeSong {
    pub id: String,
    pub source_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<ExchangeArtist>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artist_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<ExchangeAlbum>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Map<String, Value>>,
}

impl ExchangeSong {
    pub fn song_key(&self) -> String {
        if self.kind.as_deref().is_some_and(|k| k.eq_ignore_ascii_case("cloud")) {
            format!("{}:cloud:{}", self.source_id, self.id)
        } else {
            format!("{}:{}", self.source_id, self.id)
        }
    }

    pub fn display_artist(&self) -> String {
        if let Some(t) = self.artist_text.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return t.to_owned();
        }
        self.artists
            .iter()
            .map(|a| a.name.trim())
            .filter(|n| !n.is_empty())
            .collect::<Vec<_>>()
            .join(" / ")
    }

    pub fn display_album(&self) -> String {
        if let Some(n) = self.album_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            return n.to_owned();
        }
        self.album.as_ref().map(|a| a.name.trim().to_owned()).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExchangePlaylist {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover_image: Option<PlaylistCoverImage>,
    pub created_at: u64,
    pub updated_at: u64,
    pub songs: Vec<ExchangeSong>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExchangeEnvelope<'a> {
    schema: &'static str,
    schema_version: u64,
    kind: &'static str,
    exported_at: u64,
    playlists: &'a [ExchangePlaylist],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlaylistImportSummary {
    pub added_playlists: usize,
    pub merged_playlists: usize,
    pub added_songs: usize,
}

fn normalize_map(map: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for (k, v) in map {
        let mut chars = k.chars();
        if let Some(first) = chars.next() {
            let camel: String = first.to_lowercase().chain(chars).collect();
            out.entry(camel).or_insert_with(|| v.clone());
        }
    }
    out
}

fn read_identity(obj: &Map<String, Value>, key: &str, max_len: usize) -> Result<String, String> {
    let val = obj.get(key).ok_or_else(|| format!("缺少标识字段: {key}"))?;
    let text = match val {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) if n.is_i64() || n.is_u64() => n.to_string(),
        _ => return Err(format!("非法标识字段类型: {key}")),
    };
    if text.is_empty()
        || text.eq_ignore_ascii_case("null")
        || text.len() > max_len
        || text.chars().any(char::is_control)
    {
        return Err(format!("非法标识字段值: {key}"));
    }
    Ok(text)
}

pub(super) fn dedupe_songs(songs: Vec<ExchangeSong>) -> Vec<ExchangeSong> {
    let mut seen = HashSet::new();
    songs.into_iter().filter(|s| seen.insert(s.song_key())).collect()
}

fn opt_clean(obj: &Map<String, Value>, key: &str, max_chars: usize) -> Option<String> {
    obj.get(key)
        .and_then(Value::as_str)
        .map(|s| clean_text(s, max_chars))
        .filter(|s| !s.is_empty())
}

fn parse_artists(obj: &Map<String, Value>) -> (Vec<ExchangeArtist>, Option<String>) {
    let mut artists = Vec::new();
    match obj.get("artists") {
        Some(Value::Array(items)) => {
            for item in items {
                match item {
                    Value::String(n) if !clean_text(n, 256).is_empty() => {
                        artists.push(ExchangeArtist { id: None, name: clean_text(n, 256) });
                    }
                    Value::Object(m) => {
                        let am = normalize_map(m);
                        if let Some(name) = opt_clean(&am, "name", 256) {
                            artists.push(ExchangeArtist { id: opt_clean(&am, "id", 256), name });
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(Value::String(n)) if !clean_text(n, 256).is_empty() => {
            artists.push(ExchangeArtist { id: None, name: clean_text(n, 256) });
        }
        _ => {}
    }
    let text_raw = opt_clean(obj, "artistText", 512).or_else(|| opt_clean(obj, "artist", 512));
    if artists.is_empty() {
        if let Some(ref text) = text_raw {
            let aid = opt_clean(obj, "artistId", 256);
            let parts: Vec<String> = text.split('/').map(|p| p.trim().to_owned()).filter(|p| !p.is_empty()).collect();
            if parts.len() == 1 {
                artists.push(ExchangeArtist { id: aid, name: parts[0].clone() });
            } else {
                artists.extend(parts.into_iter().map(|name| ExchangeArtist { id: None, name }));
            }
        }
    }
    let artist_text = text_raw.or_else(|| {
        let joined: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
        (!joined.is_empty()).then(|| joined.join(" / "))
    });
    (artists, artist_text)
}

fn parse_album(obj: &Map<String, Value>) -> (Option<ExchangeAlbum>, Option<String>) {
    let mut album_id = opt_clean(obj, "albumId", 256);
    let mut album_name = opt_clean(obj, "albumName", 512);
    match obj.get("album") {
        Some(Value::String(s)) if album_name.is_none() => {
            let n = clean_text(s, 512);
            if !n.is_empty() {
                album_name = Some(n);
            }
        }
        Some(Value::Object(m)) => {
            let am = normalize_map(m);
            if album_name.is_none() {
                album_name = opt_clean(&am, "name", 512).or_else(|| opt_clean(&am, "title", 512));
            }
            if album_id.is_none() {
                album_id = opt_clean(&am, "id", 256);
            }
        }
        _ => {}
    }
    let album = album_name.as_ref().map(|name| ExchangeAlbum { id: album_id, name: name.clone() });
    (album, album_name)
}

fn parse_song(raw: &Value) -> Result<ExchangeSong, String> {
    let Value::Object(map) = raw else { return Err("曲目条目必须为对象".into()) };
    let obj = normalize_map(map);
    let source_id = read_identity(&obj, "sourceId", 128)?;
    let id = read_identity(&obj, "id", 512)?;
    let title = opt_clean(&obj, "title", 512).ok_or_else(|| "曲目缺少有效标题".to_owned())?;
    let (artists, artist_text) = parse_artists(&obj);
    let (album, album_name) = parse_album(&obj);
    let duration_ms = obj.get("durationMs").and_then(|v| {
        v.as_u64()
            .filter(|&d| d > 0)
            .or_else(|| v.as_f64().filter(|d| d.is_finite() && *d > 0.).map(|d| d.round() as u64))
    });
    let cover_url = obj.get("coverUrl").and_then(Value::as_str).and_then(sanitize_portable_cover_url);
    let kind = match obj.get("kind") {
        None | Some(Value::Null) => {
            Some(if source_id.eq_ignore_ascii_case("local") { "local" } else { "song" }.to_owned())
        }
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "cloud" => Some("cloud".to_owned()),
            "local" => Some("local".to_owned()),
            "song" => Some("song".to_owned()),
            _ => return Err(format!("不支持的曲目类型 kind: {s}")),
        },
        Some(_) => return Err("曲目 kind 必须为字符串".into()),
    };
    Ok(ExchangeSong {
        id,
        source_id,
        title,
        artists,
        artist_text,
        album,
        album_name,
        duration_ms,
        cover_url,
        kind,
        data: sanitize_data_map(obj.get("data")),
    })
}

fn parse_playlist_array(rows: &[Value], fallback_now: u64) -> Result<Vec<ExchangePlaylist>, String> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let Value::Object(first_map) = &rows[0] else { return Err("列表元素必须为对象".into()) };
    let first_norm = normalize_map(first_map);
    if !first_norm.contains_key("songs") && !first_norm.contains_key("tracks") {
        let songs: Result<Vec<_>, _> = rows.iter().map(parse_song).collect();
        return Ok(vec![ExchangePlaylist {
            id: format!("pl-import-{fallback_now}"),
            title: "导入的歌曲".into(),
            description: None,
            cover_url: None,
            cover_image: None,
            created_at: fallback_now,
            updated_at: fallback_now,
            songs: dedupe_songs(songs?),
        }]);
    }
    let mut parsed = Vec::new();
    let mut total_cover_bytes = 0usize;
    for (idx, item) in rows.iter().enumerate() {
        let Value::Object(map) = item else { return Err("歌单条目必须为对象".into()) };
        let obj = normalize_map(map);
        if obj.get("isCloud").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        let raw_title = obj
            .get("title")
            .or_else(|| obj.get("name"))
            .and_then(Value::as_str)
            .ok_or_else(|| "歌单缺少有效标题".to_owned())?;
        let title = playlist_name(raw_title).ok_or_else(|| "歌单标题为空或包含非法字符".to_owned())?;
        let raw_songs = obj
            .get("songs")
            .or_else(|| obj.get("tracks"))
            .and_then(Value::as_array)
            .ok_or_else(|| format!("歌单「{title}」缺少有效的 songs 数组"))?;
        let songs: Result<Vec<_>, _> = raw_songs.iter().map(parse_song).collect();
        let id = if obj.get("id").is_some_and(|v| !v.is_null()) {
            read_identity(&obj, "id", 256)?
        } else {
            format!("pl-import-{fallback_now}-{idx}")
        };
        let created_at = obj.get("createdAt").and_then(Value::as_u64).unwrap_or(fallback_now);
        let updated_at = obj.get("updatedAt").and_then(Value::as_u64).unwrap_or(created_at);
        let cover_image = match obj.get("coverImage") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let (cov, n) = validate_cover_value(v)?;
                total_cover_bytes = total_cover_bytes.saturating_add(n);
                if total_cover_bytes > PLAYLIST_COVER_TOTAL_MAX_BYTES {
                    return Err("歌单内嵌封面总大小超出 4 MiB 限制".into());
                }
                Some(cov)
            }
        };
        parsed.push(ExchangePlaylist {
            id,
            title,
            description: opt_clean(&obj, "description", 2000),
            cover_url: obj.get("coverUrl").and_then(Value::as_str).and_then(sanitize_portable_cover_url),
            cover_image,
            created_at,
            updated_at,
            songs: dedupe_songs(songs?),
        });
    }
    Ok(merge_exchange_playlists(&[], &parsed, fallback_now).0)
}

pub fn decode_exchange_json(raw: &str, now: u64) -> Result<Vec<ExchangePlaylist>, String> {
    let stripped = check_raw_limits(raw)?;
    let quoted = quote_large_integer_id_fields(stripped);
    let root: Value = serde_json::from_str(&quoted).map_err(|_| "JSON 语法解析失败".to_owned())?;
    match root {
        Value::Array(items) => parse_playlist_array(&items, now),
        Value::Object(map) => {
            let obj = normalize_map(&map);
            let has_versioned_marker = obj.contains_key("schema")
                || obj.contains_key("schemaVersion")
                || obj.contains_key("formatVersion")
                || obj.contains_key("protocolVersion");
            if has_versioned_marker {
                if obj.contains_key("formatVersion") || obj.contains_key("protocolVersion") {
                    return Err("不支持的歌单协议版本标记".into());
                }
                if obj.get("schema").and_then(Value::as_str) != Some(PLAYLIST_EXCHANGE_SCHEMA) {
                    return Err("不支持的歌单协议 schema".into());
                }
                if obj.get("schemaVersion").and_then(Value::as_u64) != Some(PLAYLIST_EXCHANGE_VERSION) {
                    return Err("不支持的歌单协议版本".into());
                }
                let kind = obj
                    .get("kind")
                    .and_then(Value::as_str)
                    .filter(|k| matches!(*k, "playlist" | "playlists"))
                    .ok_or_else(|| "统一歌单 JSON 缺少或包含非法根 kind".to_owned())?;
                if obj.get("exportedAt").and_then(Value::as_u64).is_none() {
                    return Err("统一歌单 JSON 缺少或包含非法 exportedAt".into());
                }
                let lists = obj
                    .get("playlists")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "统一歌单 JSON 缺少有效的 playlists 数组".to_owned())?;
                if kind == "playlist" && lists.len() != 1 {
                    return Err("单歌单导出文件必须仅包含 1 个歌单".into());
                }
                return parse_playlist_array(lists, now);
            }
            if let Some(ver) = obj.get("version") {
                if ver.as_u64() != Some(1) {
                    return Err("不支持的快照版本".into());
                }
                let lists = obj
                    .get("playlists")
                    .and_then(Value::as_array)
                    .ok_or_else(|| "快照缺少有效的 playlists 数组".to_owned())?;
                return parse_playlist_array(lists, now);
            }
            if let Some(Value::Array(lists)) = obj.get("localPlaylists") {
                return parse_playlist_array(lists, now);
            }
            if let Some(Value::Array(lists)) = obj.get("playlists") {
                return parse_playlist_array(lists, now);
            }
            if let Some(Value::Array(songs)) = obj.get("songs") {
                if !obj.contains_key("title") && !obj.contains_key("name") {
                    return parse_playlist_array(songs, now);
                }
            }
            parse_playlist_array(&[Value::Object(map)], now)
        }
        _ => Err("需要歌单或歌曲 JSON 对象/数组".into()),
    }
}

pub fn merge_exchange_playlists(
    existing: &[ExchangePlaylist],
    incoming: &[ExchangePlaylist],
    now: u64,
) -> (Vec<ExchangePlaylist>, PlaylistImportSummary) {
    let mut result = existing.to_vec();
    let mut summary = PlaylistImportSummary::default();
    for item in incoming {
        let clean_songs = dedupe_songs(item.songs.clone());
        let matched = result
            .iter()
            .position(|p| !item.id.is_empty() && p.id == item.id)
            .or_else(|| result.iter().position(|p| p.title.trim().eq_ignore_ascii_case(item.title.trim())));
        let Some(idx) = matched else {
            summary.added_playlists += 1;
            summary.added_songs += clean_songs.len();
            let mut next = item.clone();
            next.songs = clean_songs;
            result.push(next);
            continue;
        };
        let old = &mut result[idx];
        let mut seen: HashSet<String> = old.songs.iter().map(ExchangeSong::song_key).collect();
        let before = old.songs.len();
        for song in clean_songs {
            if seen.insert(song.song_key()) {
                old.songs.push(song);
            }
        }
        let delta = old.songs.len() - before;
        let mut meta_changed = false;
        if old.description.as_deref().unwrap_or("").trim().is_empty() && item.description.is_some() {
            old.description = item.description.clone();
            meta_changed = true;
        }
        if old.cover_url.as_deref().unwrap_or("").trim().is_empty() && item.cover_url.is_some() {
            old.cover_url = item.cover_url.clone();
            meta_changed = true;
        }
        if old.cover_image.is_none() && item.cover_image.is_some() {
            old.cover_image = item.cover_image.clone();
            meta_changed = true;
        }
        if delta > 0 || meta_changed {
            old.updated_at = old.updated_at.max(now);
            summary.merged_playlists += 1;
            summary.added_songs += delta;
        }
    }
    (result, summary)
}

fn validate_export_covers(playlists: &[ExchangePlaylist]) -> Result<(), String> {
    let mut total = 0usize;
    for pl in playlists {
        if let Some(cov) = pl.cover_image.as_ref() {
            let n = validate_cover_struct(cov)?;
            total = total.saturating_add(n);
            if total > PLAYLIST_COVER_TOTAL_MAX_BYTES {
                return Err("歌单内嵌封面总大小超出 4 MiB 限制".into());
            }
        }
    }
    Ok(())
}

pub fn encode_single_exchange_json(playlist: &ExchangePlaylist, now: u64) -> Result<String, String> {
    let slice = [playlist.clone()];
    validate_export_covers(&slice)?;
    let env = ExchangeEnvelope {
        schema: PLAYLIST_EXCHANGE_SCHEMA,
        schema_version: PLAYLIST_EXCHANGE_VERSION,
        kind: "playlist",
        exported_at: now,
        playlists: &slice,
    };
    serde_json::to_string_pretty(&env).map_err(|_| "序列化单歌单 JSON 失败".to_owned())
}

pub fn encode_all_exchange_json(playlists: &[ExchangePlaylist], now: u64) -> Result<String, String> {
    validate_export_covers(playlists)?;
    let env = ExchangeEnvelope {
        schema: PLAYLIST_EXCHANGE_SCHEMA,
        schema_version: PLAYLIST_EXCHANGE_VERSION,
        kind: "playlists",
        exported_at: now,
        playlists,
    };
    serde_json::to_string_pretty(&env).map_err(|_| "序列化全部歌单 JSON 失败".to_owned())
}
