// Apple Music（官方 AMP API + iTunes Search）合规内置适配器：提供 600px 官方高清封面、实时热榜与官方试听流。

use super::apple_music;
use serde_json::{json, Value};
use std::time::Duration;

fn upgrade_artwork(raw: &str) -> String {
    raw.replace("100x100bb", "600x600bb")
        .replace("100x100-", "600x600-")
}

fn parse_itunes_item(item: &Value) -> Option<Value> {
    let id = item
        .get("trackId")
        .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))?;
    let title = item.get("trackName").and_then(|v| v.as_str())?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let artist_id = item
        .get("artistId")
        .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
        .unwrap_or_default();
    let artist = item
        .get("artistName")
        .and_then(|v| v.as_str())
        .unwrap_or("Apple Music")
        .to_string();
    let album_id = item
        .get("collectionId")
        .and_then(|v| v.as_i64().map(|n| n.to_string()).or_else(|| v.as_str().map(|s| s.to_string())))
        .unwrap_or_default();
    let album = item
        .get("collectionName")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let dur = item.get("trackTimeMillis").and_then(|v| v.as_i64()).unwrap_or(0);
    let art = item
        .get("artworkUrl100")
        .and_then(|v| v.as_str())
        .map(upgrade_artwork)
        .unwrap_or_default();
    let preview = item
        .get("previewUrl")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    Some(json!({
        "id": id,
        "sourceId": "itunes",
        "sourceName": "Apple Music",
        "title": title,
        "artistId": artist_id,
        "artists": [artist],
        "album": { "id": album_id, "name": album },
        "albumId": album_id,
        "albumName": album,
        "durationMs": dur,
        "coverUrl": art,
        "data": { "previewUrl": preview },
    }))
}

pub async fn recommend(client: &reqwest::Client, cookie: Option<&str>) -> Vec<Value> {
    let amp_songs = apple_music::recommend_charts_songs(client, cookie).await;
    if !amp_songs.is_empty() {
        return amp_songs;
    }
    let mut out = Vec::new();
    // 优先使用 Apple iTunes 官方热门华语与流行精选，确保带官方 M4A 试听流与 600px 高清封面
    let url = "https://itunes.apple.com/search?term=%E5%91%A8%E6%9D%B0%E4%BC%A6+%E6%9E%97%E4%BF%8A%E6%9D%B0+%E9%82%93%E7%B4%AB%E6%A3%8B&country=HK&lang=zh_cn&media=music&entity=song&limit=16";
    if let Ok(resp) = client
        .get(url)
        .timeout(Duration::from_secs(9))
        .send()
        .await
    {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data.get("results").and_then(|v| v.as_array()) {
                for row in arr {
                    if let Some(song) = parse_itunes_item(row) {
                        out.push(song);
                    }
                }
            }
        }
    }

    if !out.is_empty() {
        return out;
    }

    if let Ok(resp) = client
        .get("https://rss.applemarketingtools.com/api/v2/cn/music/most-played/16/songs.json")
        .timeout(Duration::from_secs(9))
        .send()
        .await
    {
        if let Ok(data) = resp.json::<Value>().await {
            if let Some(arr) = data
                .get("feed")
                .and_then(|f| f.get("results"))
                .and_then(|v| v.as_array())
            {
                for row in arr {
                    let Some(id) = row.get("id").and_then(|v| v.as_str()) else {
                        continue;
                    };
                    let title = row.get("name").and_then(|v| v.as_str()).unwrap_or("");
                    let artist = row.get("artistName").and_then(|v| v.as_str()).unwrap_or("Apple Music");
                    let art = row
                        .get("artworkUrl100")
                        .and_then(|v| v.as_str())
                        .map(upgrade_artwork)
                        .unwrap_or_default();
                    out.push(json!({
                        "id": id,
                        "sourceId": "itunes",
                        "sourceName": "Apple Music",
                        "title": title,
                        "artists": [artist],
                        "album": { "name": "Apple Music 热榜" },
                        "albumName": "Apple Music 热榜",
                        "durationMs": 30000,
                        "coverUrl": art,
                    }));
                }
            }
        }
    }
    out
}

pub async fn search(client: &reqwest::Client, keyword: &str, limit: u64) -> Result<Vec<Value>, String> {
    let url = format!(
        "https://itunes.apple.com/search?term={}&country=HK&lang=zh_cn&media=music&entity=song&limit={}",
        urlencoding::encode(keyword),
        limit.clamp(1, 25)
    );
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .map_err(|e| format!("Apple 音乐发现搜索失败: {e}"))?;
    let data: Value = resp
        .json()
        .await
        .map_err(|e| format!("Apple 搜索解析失败: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = data.get("results").and_then(|v| v.as_array()) {
        for row in arr {
            if let Some(song) = parse_itunes_item(row) {
                out.push(song);
            }
        }
    }
    Ok(out)
}

pub async fn resolve_audio(client: &reqwest::Client, song: &Value) -> Option<Value> {
    if let Some(preview) = song
        .get("data")
        .and_then(|d| d.get("previewUrl"))
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("http"))
    {
        return Some(json!({
            "url": preview,
            "quality": "higher",
            "bitrate": 256000.0,
            "isTrial": true,
            "resolvedBy": "Apple Music",
        }));
    }

    let id = song.get("id").and_then(|v| v.as_str())?;
    let resp = client
        .get(format!("https://itunes.apple.com/lookup?id={id}&country=HK"))
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let preview = data
        .get("results")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|r| r.get("previewUrl"))
        .and_then(|v| v.as_str())
        .filter(|s| s.starts_with("http"))?;
    Some(json!({
        "url": preview,
        "quality": "higher",
        "bitrate": 256000.0,
        "isTrial": true,
        "resolvedBy": "Apple Music",
    }))
}

pub async fn search_albums(client: &reqwest::Client, keyword: &str, limit: u64) -> Result<Vec<Value>, String> {
    let url = format!(
        "https://itunes.apple.com/search?term={}&country=HK&lang=zh_cn&media=music&entity=album&limit={}",
        urlencoding::encode(keyword),
        limit.clamp(1, 20)
    );
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .map_err(|e| format!("Apple 专辑搜索失败: {e}"))?;
    let data: Value = resp.json().await.map_err(|e| format!("Apple 专辑解析失败: {e}"))?;
    let mut out = Vec::new();
    if let Some(arr) = data.get("results").and_then(|v| v.as_array()) {
        for row in arr {
            let Some(id) = row.get("collectionId").and_then(|v| v.as_i64().map(|n| n.to_string())) else {
                continue;
            };
            let title = row.get("collectionName").and_then(|v| v.as_str()).unwrap_or("").trim();
            if title.is_empty() {
                continue;
            }
            let artist_id = row.get("artistId").and_then(|v| v.as_i64().map(|n| n.to_string())).unwrap_or_default();
            let artist = row.get("artistName").and_then(|v| v.as_str()).unwrap_or("Apple Music");
            let cover = row.get("artworkUrl100").and_then(|v| v.as_str()).map(upgrade_artwork).unwrap_or_default();
            let release = row.get("releaseDate").and_then(|v| v.as_str()).unwrap_or("").chars().take(10).collect::<String>();
            out.push(json!({
                "id": id,
                "sourceId": "itunes",
                "sourceName": "Apple Music",
                "title": title,
                "name": title,
                "artistId": artist_id,
                "artistName": artist,
                "artists": [artist],
                "coverUrl": cover,
                "publishDate": release,
                "trackCount": row.get("trackCount").and_then(|v| v.as_i64()).unwrap_or(0),
            }));
        }
    }
    Ok(out)
}

pub async fn get_album_detail(client: &reqwest::Client, album_id: &str) -> Option<Value> {
    if album_id.trim().is_empty() || !album_id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let resp = client
        .get(format!("https://itunes.apple.com/lookup?id={album_id}&entity=song&country=HK&lang=zh_cn"))
        .timeout(Duration::from_secs(9))
        .send()
        .await
        .ok()?;
    let data: Value = resp.json().await.ok()?;
    let results = data.get("results").and_then(|v| v.as_array())?;
    let col = results.first()?;
    let title = col.get("collectionName").and_then(|v| v.as_str())?.trim().to_string();
    let artist_id = col.get("artistId").and_then(|v| v.as_i64().map(|n| n.to_string())).unwrap_or_default();
    let artist = col.get("artistName").and_then(|v| v.as_str()).unwrap_or("Apple Music").to_string();
    let cover = col.get("artworkUrl100").and_then(|v| v.as_str()).map(upgrade_artwork).unwrap_or_default();
    let release: String = col.get("releaseDate").and_then(|v| v.as_str()).unwrap_or("").chars().take(10).collect();
    let company = col.get("copyright").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let songs: Vec<Value> = results
        .iter()
        .skip(1)
        .filter(|r| r.get("wrapperType").and_then(|v| v.as_str()) == Some("track"))
        .filter_map(parse_itunes_item)
        .collect();
    Some(json!({
        "id": album_id,
        "sourceId": "itunes",
        "sourceName": "Apple Music",
        "title": title,
        "name": title,
        "coverUrl": cover,
        "artistId": artist_id,
        "artistName": artist,
        "artists": [artist],
        "publishDate": release,
        "company": company,
        "description": "",
        "trackCount": songs.len(),
        "album": { "id": album_id, "title": title, "coverUrl": cover, "description": "" },
        "songs": songs,
        "tracks": songs,
    }))
}
