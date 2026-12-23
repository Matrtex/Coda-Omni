// 采集音频变更指纹，跳过封面读取并为无标签或不支持的格式提供文件名回退。

use lofty::config::ParseOptions;
use lofty::prelude::{Accessor, AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use std::path::Path;
use std::time::UNIX_EPOCH;

pub struct Fingerprint {
    pub key: String,
    pub bytes: i64,
    pub modified: i64,
    pub lyrics: Option<String>,
}

impl Fingerprint {
    pub fn read(path: &Path) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        if !matches!(
            extension.as_str(),
            "mp3" | "flac" | "m4a" | "wav" | "aac" | "ogg" | "wma"
        ) {
            return None;
        }
        let info = path.metadata().ok()?;
        if !info.is_file() || !path.is_absolute() {
            return None;
        }
        let modified = info.modified().ok()?.duration_since(UNIX_EPOCH);
        let nanos = match modified {
            Ok(age) => i64::try_from(age.as_nanos()).ok()?,
            Err(before) => -i64::try_from(before.duration().as_nanos()).ok()?,
        };
        let lrc = path.with_extension("lrc");
        let key = path.to_str()?;
        Some(Self {
            key: if cfg!(windows) {
                key.replace('/', "\\").to_uppercase()
            } else {
                key.to_owned()
            },
            bytes: info.len().try_into().ok()?,
            modified: nanos,
            lyrics: lrc.is_file().then(|| lrc.to_string_lossy().into_owned()),
        })
    }
}

pub struct Tags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: i64,
}

fn clean(value: &str) -> Option<String> {
    let text = value.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    (!text.is_empty()).then(|| text.chars().take(512).collect())
}

impl Tags {
    pub fn read(path: &Path) -> Option<Self> {
        let probe = Probe::open(path).ok()?;
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let (artist, title) = stem.split_once(" - ").unwrap_or(("本地音乐", &stem));
        let mut tags = Self {
            title: clean(title).unwrap_or_else(|| stem.to_string()),
            artist: clean(artist).unwrap_or_else(|| "本地音乐".into()),
            album: "本地离线曲库".into(),
            duration_ms: 0,
        };

        let options = ParseOptions::new().read_cover_art(false);
        if let Ok(file) = probe.options(options).read() {
            tags.duration_ms = file
                .properties()
                .duration()
                .as_millis()
                .min(i64::MAX as u128) as i64;
            if let Some(tag) = file.primary_tag().or_else(|| file.first_tag()) {
                if let Some(title) = tag.title().and_then(|value| clean(&value)) {
                    tags.title = title;
                }
                if let Some(artist) = tag.artist().and_then(|value| clean(&value)) {
                    tags.artist = artist;
                }
                if let Some(album) = tag.album().and_then(|value| clean(&value)) {
                    tags.album = album;
                }
            }
        }
        Some(tags)
    }

    pub fn search_text(&self) -> String {
        format!("{}\n{}\n{}", self.title, self.artist, self.album).to_lowercase()
    }
}
