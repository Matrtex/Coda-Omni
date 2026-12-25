// 隔离的在线音乐状态，只保存界面所需的数据，不持有账号凭据。
mod access;
mod artwork;
mod catalog;
mod challenge;
mod content;
mod discovery;
mod engine;
mod pages;
mod plugin_web_auth_window;
mod proxy;
mod qr;
mod results;
mod session;
mod snapshot;
mod transport;

use serde_json::Value;
use std::path::PathBuf;

type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone, Default)]
pub struct Plugin {
    pub id: String,
    pub name: String,
    pub version: String,
    pub installed: bool,
    pub enabled: bool,
    pub update: bool,
    pub logged_in: bool,
    pub can_login: bool,
    pub nickname: String,
    pub membership: String,
    pub avatar: String,
    pub description: String,
    pub icon: String,
    methods: Vec<crate::signin::Method>,
    package: String,
    entry: String,
    lx: bool,
    has_library: bool,
    owner: String,
    epoch: String,
}

impl Plugin {
    pub fn auth_hint(&self) -> String {
        self.methods
            .iter()
            .map(|m| m.label())
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

#[derive(Clone, Default)]
pub struct Song {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: String,
    pub source: String,
    pub id: String,
    pub duration: f64,
    album_id: String,
    data: Value,
}
#[derive(Clone, Default)]
pub struct Shelf {
    pub artist: String,
    pub name: String,
    pub id: String,
    pub source: String,
    pub cover: String,
    pub kind: String,
    account: bool,
}
impl Song {
    pub fn album_shelf(&self) -> Option<Shelf> {
        if self.album_id.trim().is_empty() || self.album.trim().is_empty() {
            return None;
        }
        Some(Shelf {
            id: self.album_id.clone(),
            source: self.source.clone(),
            name: self.album.clone(),
            artist: self.artist.clone(),
            cover: self.cover.clone(),
            kind: "album".into(),
            account: false,
        })
    }
}

pub struct Playback {
    pub url: String,
    pub song: Song,
    pub lrc: String,
}

#[derive(Default)]
pub struct Online {
    pub ready: bool,
    pub snapshot: Option<Vec<Song>>,
    pub proxy: proxy::ConfigState,
    pub has_more: bool,
    paging_paused: bool,
    pub qr: Option<(usize, PathBuf)>,
    qr_file: Option<std::fs::File>,
    paged: bool,
    cursor: Option<pages::Cursor>,
    pub status: String,
    pub plugins: Vec<Plugin>,
    pub catalog: Vec<Plugin>,
    pub accepted: bool,
    pub hub: String,
    pub selected: String,
    pub songs: Vec<Song>,
    pub recommend: Vec<Song>,
    pub shelves: Vec<Shelf>,
    pub discovery: Vec<Shelf>,
    discovery_pending: bool,
    pub hot_words: Vec<String>,
    pub results: Vec<Shelf>,
    pub comments: Vec<String>,
    pub qualities: Vec<String>,
    root: PathBuf,
    retry_catalog: bool,
    invalidated: Vec<String>,
    suspended: Vec<String>,
    last_restart: Option<std::time::Instant>,
    playing_source: String,
    runtime: engine::Runtime,
    images: artwork::Images,
    playback: Option<Playback>,
    lyrics: Option<String>,
    resolved: bool,
    keyword: String,
}

fn string(v: &Value) -> String {
    match v {
        Value::String(s) => s.trim().to_string(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

fn valid_id(id: &str) -> bool {
    !matches!(id, "" | "." | "..")
        && id.len() <= 256
        && !id.contains(['\\', '/'])
        && !id.chars().any(char::is_control)
}

fn array(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

#[cfg(test)]
mod tests;
